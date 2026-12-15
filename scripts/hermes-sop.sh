#!/bin/sh
# Run hermes test-all smoke (2 and 4 cores) or sop (2, 4, then exclusive 8).
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
suite=smoke
resume=0
preflight_only=0
while [ "$#" -gt 0 ]; do
    case "$1" in
        --suite) suite="$2"; shift 2 ;;
        --resume) resume=1; shift ;;
        --preflight-only) preflight_only=1; shift ;;
        *) echo "usage: hermes-sop.sh --suite smoke|sop [--resume] | hermes-sop.sh --preflight-only" >&2; exit 2 ;;
    esac
done

# POSIX stage and kernel8.img must match HEAD before any QEMU start.
# Read-only: rebuild is the caller's job (make posix-build && make build).
preflight_fail() {
    echo "hermes-sop preflight FAIL: $*" >&2
    echo "hermes-sop preflight fix: make posix-build && make build" >&2
    exit 3
}

posix_stage_preflight() {
    if [ -n "${SMROS_POSIX_STAGE:-}" ]; then
        echo "hermes-sop preflight note: SMROS_POSIX_STAGE is set; embedded stage may not be host_shared/posixtest" >&2
    fi
    manifest="$root/host_shared/posixtest/manifest.tsv"
    kernel="$root/kernel8.img"
    head_full="$(git -C "$root" rev-parse HEAD 2>/dev/null || true)"
    head_short="$(git -C "$root" rev-parse --short HEAD 2>/dev/null || true)"
    [ -n "$head_full" ] || preflight_fail "cannot resolve git HEAD in $root"
    [ -f "$manifest" ] || preflight_fail "missing $manifest"
    stage_sha="$(awk -F '\t' '$1 == "meta" && $2 == "smros_commit" { print $3; exit }' "$manifest" | tr -d '\r')"
    [ -n "$stage_sha" ] || preflight_fail "no meta smros_commit row in $manifest"
    if [ "$stage_sha" != "$head_full" ]; then
        preflight_fail "posix-stage-stale stage=$(printf '%.7s' "$stage_sha") head=$(printf '%.7s' "$head_full") manifest=$manifest"
    fi
    [ -f "$kernel" ] || preflight_fail "missing $kernel"
    embedded="$(grep -a -o "meta$(printf '\t')smros_commit$(printf '\t')[0-9a-f]\{40\}" "$kernel" 2>/dev/null \
        | sed "s/^meta$(printf '\t')smros_commit$(printf '\t')//" | sort -u || true)"
    if [ -n "$embedded" ]; then
        if [ "$embedded" != "$head_full" ]; then
            preflight_fail "kernel-embedded-stage-stale embedded=$(printf '%s\n' "$embedded" | cut -c1-7 | paste -sd, -) head=$(printf '%.7s' "$head_full") kernel=$kernel"
        fi
        kernel_check=embedded-manifest
    else
        # Plain manifest row not found (compressed or split). mtime plus describe only.
        if [ ! "$manifest" -nt "$kernel" ]; then
            newer=yes
        else
            newer=no
        fi
        if [ "$newer" = yes ] && grep -a -q -F "$head_short" "$kernel"; then
            kernel_check=fallback-mtime-describe
        else
            preflight_fail "kernel-stale-or-unverifiable kernel_not_older_than_manifest=$newer head_short=$head_short"
        fi
    fi
    echo "hermes-sop preflight OK stage=$(printf '%.7s' "$stage_sha") head=$(printf '%.7s' "$head_full") kernel_check=$kernel_check"
}

if [ "$preflight_only" = 1 ]; then
    posix_stage_preflight
    exit 0
fi

case "$suite" in
    smoke) cores="2 4"; every=1; vmc=on ;;
    sop) cores="2 4 8"; every=50; vmc=on ;;
    *) echo "unknown suite $suite" >&2; exit 2 ;;
esac
posix_stage_preflight
if [ "$suite" = sop ]; then
    "$root/scripts/boot-smp8-50.sh"
fi
rc=0
for n in $cores; do
    if [ "$suite" = smoke ]; then
        iterations=10
    else
        iterations=10000
    fi
    this_vmc=$vmc
    if [ "$suite" = sop ] && [ "$n" = 8 ]; then
        "$root/scripts/hermes-hostcheck.sh" 8 || exit 1
        this_vmc=off
    fi
    echo "hermes-sop suite=$suite profile=smp$n iterations=$iterations hostjobs_every=$every vmc=$this_vmc"
    resume_arg=""
    if [ "$resume" = 1 ]; then
        resume_arg=--resume
    fi
    avail="$(df -Pk "$root/target" | awk 'NR==2 {print $4}')"
    echo "hermes-sop disk budget available_kb=$avail image=128M serial_estimate=30M"
    if ! SMROS_HERMES_SUITE="$suite" SMROS_HERMES_ALLOW_CPU0_ONLY=1 \
        SMROS_HERMES_VMC="$this_vmc" SMROS_HERMES_HOSTJOBS="$every" \
        SMROS_HERMES_POLICY="$([ "$suite" = sop ] && echo rotate || echo rr)" \
        SMROS_HERMES_PLACE=cpu0 \
        FXFS_DISK="$root/target/hermes-sop/smp$n/fxfs.img" \
        SMROS_ST_LOG="$root/target/hermes-sop/smp$n/serial.log" \
        "$root/scripts/run-hermes-campaign.sh" \
        --profile "smp$n" --iterations "$iterations" --seed "$(date +%s)" $resume_arg; then
        rc=1
    fi
done
if [ "$suite" = sop ]; then
    echo "hermes-sop coverage"
    # The last profile is the exclusive 8-core run. Do not boot another QEMU
    # just to print coverage; ST comes from that run directory.
    run="$root/target/hermes-sop/smp8"
    formal=""
    if [ -f "$root/target/hermes-tests/verus.log" ]; then
        formal="$root/target/hermes-tests/verus.log"
    elif [ -f "$root/verification/logs/verus-final-summary.txt" ]; then
        formal="$root/verification/logs/verus-final-summary.txt"
    fi
    if [ -n "$formal" ]; then
        make -C "$root" sop-coverage SOP_RUN_DIR="$run" FORMAL_LOG="$formal" || rc=1
    else
        make -C "$root" sop-coverage SOP_RUN_DIR="$run" || rc=1
    fi
fi
exit "$rc"

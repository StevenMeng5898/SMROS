#!/bin/sh
# Run hermes test-all smoke (2 and 4 cores) or sop (2, 4, then exclusive 8).
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
suite=smoke
resume=0
while [ "$#" -gt 0 ]; do
    case "$1" in
        --suite) suite="$2"; shift 2 ;;
        --resume) resume=1; shift ;;
        *) echo "usage: hermes-sop.sh --suite smoke|sop [--resume]" >&2; exit 2 ;;
    esac
done
case "$suite" in
    smoke) cores="2 4"; every=1; vmc=on ;;
    sop) cores="2 4 8"; every=50; vmc=on ;;
    *) echo "unknown suite $suite" >&2; exit 2 ;;
esac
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
    mkdir -p "$root/target/coverage/st"
    make -C "$root" st SMROS_HERMES_ISOLATED=1 \
        FXFS_DISK="$root/target/coverage/st/fxfs.img" \
        SMROS_ST_LOG="$root/target/coverage/st/serial.log" || rc=1
    python3 "$root/scripts/hermes-sop-coverage.py" || rc=1
fi
exit "$rc"

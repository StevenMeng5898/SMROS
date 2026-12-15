#!/usr/bin/env bash
# Boot one SMROS guest and run hermes test-all.
# The serial header is written only by scripts/smros-vm-launcher.py.
# Usage:
#   scripts/run-hermes-campaign.sh [--profile smpN] [--iterations N] [--seed S]
#                                  [--total-timeout SECONDS]
# A result line stops this QEMU immediately. PASS and FAIL both run the
# summarizer. FAIL marks post-guest stages not-run instead of launching them.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck disable=SC1091
. "$ROOT/scripts/hermes-result-line.sh"
# Environment defaults first. --check-log values below must win over them;
# otherwise PROFILE falls back to empty and finish_log skips the summarizer.
KERNEL="${KERNEL_IMAGE:-$ROOT/kernel8.img}"
DISK="${FXFS_DISK:-$ROOT/target/hermes-campaign-fxfs.img}"
LOG="${SMROS_ST_LOG:-$ROOT/target/hermes-campaign-serial.log}"
ITERATIONS="${SMROS_HERMES_ITERATIONS:-100}"
SEED="${SMROS_HERMES_SEED:-$(date +%s)}"
PROFILE="${SMROS_HERMES_PROFILE:-}"
TOTAL_TIMEOUT=""
QEMU="${QEMU_SYSTEM:-qemu-system-aarch64}"
if [ "${1:-}" = "--check-log" ]; then
    PROFILE="${2:-smp4}"
    ITERATIONS="${3:-10}"
    SEED="${4:-check}"
    CHECK_LOG="${5:?log}"
    # Optional 6th argument: the suite the log must declare (smoke|sop).
    CHECK_SUITE="${6:-}"
    SMROS_HERMES_CHECK_ONLY=1
fi

if [ -n "${SMROS_HERMES_CHECK_ONLY:-}" ]; then
    set --
fi
while [ "$#" -gt 0 ]; do
    case "$1" in
        --profile) PROFILE="$2"; shift 2 ;;
        --iterations) ITERATIONS="$2"; shift 2 ;;
        --seed) SEED="$2"; shift 2 ;;
        --total-timeout) TOTAL_TIMEOUT="$2"; shift 2 ;;
        --resume) SMROS_HERMES_RESUME=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

note() {
    printf '[%s] %s\n' "$(TZ=Asia/Tokyo date +%Y-%m-%dT%H:%M:%S%z)" "$*"
}

load_profile() {
    local file="$ROOT/scripts/hermes-profiles/${PROFILE}.env"
    if [ ! -f "$file" ]; then
        echo "unknown profile: $PROFILE" >&2
        exit 2
    fi
    # shellcheck disable=SC1090
    set -a
    source "$file"
    set +a
    SMP="$EXPECT_ONLINE"
}

campaign_timeout() {
    if [ -n "$TOTAL_TIMEOUT" ]; then
        echo "$TOTAL_TIMEOUT"
        return
    fi
    if [ -n "${SMROS_ST_TIMEOUT:-}" ]; then
        echo "$SMROS_ST_TIMEOUT"
        return
    fi
    if [ -n "$PROFILE" ]; then
        echo $((BOOT_TIMEOUT + POSIX_PHASE_BUDGET + ITERATIONS * T_ITER_BUDGET + HOST_STAGES_BUDGET + 600))
        return
    fi
    echo 14400
}

finish_log() {
    local log="$1"
    local rc=0
    local result
    result="$(hermes_result_line "$log" || true)"
    if [ -z "$result" ]; then
        note "campaign produced no result line"
        rc=1
    else
        note "$result"
        if ! hermes_result_is_pass "$result"; then
            note "campaign result is not PASS"
            rc=1
        fi
    fi
    if [ -z "$PROFILE" ]; then
        if [ -n "${SMROS_HERMES_CHECK_ONLY:-}" ]; then
            note "check-log needs a profile; refusing to skip the summarizer"
            return 1
        fi
        note "no --profile: summarizer profile checks were NOT run"
        return "$rc"
    fi
    local summary_args=(
        --profile "$PROFILE"
        --iterations "$ITERATIONS"
        --seed "$SEED"
    )
    # The summarizer cross-checks the guest suite banner against this.
    local declared_suite="${SMROS_HERMES_SUITE:-smoke}"
    if [ -n "${SMROS_HERMES_CHECK_ONLY:-}" ]; then
        declared_suite="${CHECK_SUITE:-}"
    fi
    if [ -n "$declared_suite" ]; then
        summary_args+=(--suite "$declared_suite")
    fi
    if [ -n "${SMROS_HERMES_ALLOW_CPU0_ONLY:-}" ]; then
        summary_args+=(--allow-cpu0-only)
    fi
    local post_guest="$ROOT/target/hermes-sop/${PROFILE}/post-guest.log"
    if [ -f "$post_guest" ]; then
        summary_args+=(--post-guest "$post_guest")
    fi
    if ! python3 "$ROOT/scripts/summarize-hermes-campaign.py" "${summary_args[@]}" "$log"; then
        rc=1
    fi
    return "$rc"
}

post_guest_stages() {
    local dir="$ROOT/target/hermes-sop/${PROFILE:-none}"
    local log="$dir/post-guest.log"
    mkdir -p "$dir"
    : >"$log"
    local stage cmd rc=0
    for stage in el0 skt st; do
        note "post-guest $stage"
        case "$stage" in
            el0)
                cmd=(python3 "$ROOT/tests/security/aarch64/run_el0_cases.py" --timeout 180)
                ;;
            skt|st)
                cmd=(make -C "$ROOT" "$stage" SMROS_HERMES_ISOLATED=1 \
                    FXFS_DISK="$dir/${stage}-fxfs.img" \
                    SMROS_ST_LOG="$dir/${stage}-serial.log")
                ;;
        esac
        if "${cmd[@]}" >>"$log" 2>&1; then
            printf 'Post-guest stage %s PASS\n' "$stage" | tee -a "$log"
        else
            printf 'Post-guest stage %s FAIL\n' "$stage" | tee -a "$log"
            rc=1
        fi
    done
    return "$rc"
}

sop_coverage_after_post_guest() {
    local suite="${SMROS_HERMES_SUITE:-}"
    local dir="$ROOT/target/hermes-sop/${PROFILE:-none}"
    local log="$dir/post-guest.log"
    if [ -z "$suite" ] && [ -n "${LOG:-}" ] && [ -f "$LOG" ]; then
        suite="$(sed -n 's/^Hermes test-all suite=\(smoke\|sop\).*/\1/p' "$LOG" | head -n 1)"
    fi
    if [ "$suite" != sop ]; then
        return 0
    fi
    mkdir -p "$dir"
    local formal=""
    if [ -f "$ROOT/target/hermes-tests/verus.log" ]; then
        formal="$ROOT/target/hermes-tests/verus.log"
    elif [ -f "$ROOT/verification/logs/verus-final-summary.txt" ]; then
        formal="$ROOT/verification/logs/verus-final-summary.txt"
    fi
    note "sop-coverage"
    local cmd=(python3 "$ROOT/scripts/sop-coverage.py" --request-launcher --run-dir "$dir")
    if [ -n "$formal" ]; then
        cmd+=(--formal-log "$formal")
    fi
    # Capture rc before any later command. `if cmd; then return; fi` then
    # `local rc=$?` always sees 0. `set -e` would also abort a bare `cmd; rc=$?`.
    local rc=0
    "${cmd[@]}" >>"$log" 2>&1 || rc=$?
    if [ "$rc" -eq 0 ]; then
        return 0
    fi
    local head
    head="$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || echo missing)"
    printf 'SOP-COVERAGE ut=missing it=missing st=missing formal=missing status=FAIL reason=rc%s head=%s run=%s\n' \
        "$rc" "$head" "$(basename "$dir")" >>"$log"
    return 1
}

mark_post_guest_not_run() {
    local dir="$ROOT/target/hermes-sop/${PROFILE:-none}"
    local log="$dir/post-guest.log"
    mkdir -p "$dir"
    : >"$log"
    local stage
    for stage in el0 skt st; do
        printf 'Post-guest stage %s not-run\n' "$stage" | tee -a "$log"
    done
}

stop_own_qemu() {
    local qmp="$lock_dir/qmp.sock"
    if [ -z "$qemu_pid" ] || ! kill -0 "$qemu_pid" >/dev/null 2>&1; then
        qemu_pid=""
        return 0
    fi
    python3 - "$qmp" <<'PY' || note "qmp quit failed"
import socket
import sys

path = sys.argv[1]
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(2)
sock.connect(path)
try:
    sock.recv(4096)
except OSError:
    pass
sock.sendall(b'{"execute":"qmp_capabilities"}\n')
try:
    sock.recv(4096)
except OSError:
    pass
sock.sendall(b'{"execute":"quit"}\n')
try:
    sock.recv(4096)
except OSError:
    pass
sock.close()
PY
    local spins=0
    while [ "$spins" -lt 10 ] && kill -0 "$qemu_pid" >/dev/null 2>&1; do
        sleep 0.2
        spins=$((spins + 1))
    done
    if kill -0 "$qemu_pid" >/dev/null 2>&1; then
        kill "$qemu_pid" >/dev/null 2>&1 || true
        sleep 1
        kill -9 "$qemu_pid" >/dev/null 2>&1 || true
    fi
    wait "$qemu_pid" >/dev/null 2>&1 || true
    qemu_pid=""
}

conclude_campaign() {
    local rc=0
    local result
    stop_own_qemu
    result="$(hermes_result_line "$LOG" || true)"
    if hermes_result_is_pass "$result"; then
        if grep -Fq "deferred-to-host" "$LOG"; then
            post_guest_stages || rc=1
        fi
        sop_coverage_after_post_guest || rc=1
    else
        mark_post_guest_not_run
        rc=1
    fi
    finish_log "$LOG" || rc=1
    exit "$rc"
}

if [ -n "${SMROS_HERMES_CHECK_ONLY:-}" ]; then
    finish_log "$CHECK_LOG"
    exit $?
fi

SMP_LIST="${SMROS_HERMES_SMP_LIST:-${QEMU_SMP:-4}}"
if [ -z "$PROFILE" ] && [ -z "${SMROS_HERMES_SMP_ONCE:-}" ]; then
    set -- $SMP_LIST
    if [ "$#" -gt 1 ]; then
        rc=0
        for n in "$@"; do
            SMROS_HERMES_SMP_ONCE=1 QEMU_SMP="$n" \
                SMROS_ST_LOG="$ROOT/target/hermes-campaign-serial-smp${n}.log" \
                "$0" --iterations "$ITERATIONS" --seed "$SEED" || rc=1
        done
        exit "$rc"
    fi
fi
if [ -n "$PROFILE" ]; then
    load_profile
else
    SMP="${QEMU_SMP:-4}"
fi
TIMEOUT="$(campaign_timeout)"

mkdir -p "$(dirname "$DISK")" "$(dirname "$LOG")"
if [ -n "${SMROS_HERMES_RESUME:-}" ]; then
    if [ ! -f "$DISK" ]; then
        note "resume refused: campaign disk is missing"
        exit 1
    fi
    note "resume: keeping $DISK"
else
    if [ ! -f "$DISK" ]; then
        qemu-img create -f raw "$DISK" 128M >/dev/null
    fi
fi
avail_kb="$(df -Pk "$(dirname "$DISK")" | awk 'NR==2 {print $4}')"
note "disk budget: image=128M serial estimate=30M available_kb=${avail_kb:-unknown}"
if [ -n "${avail_kb:-}" ] && [ "$avail_kb" -lt $((20 * 1024 * 1024)) ]; then
    note "disk budget refused: less than 20G free"
    exit 1
fi

fifo="${LOG}.stdin"
rm -f "$LOG" "$fifo"
mkfifo "$fifo"
exec 3<>"$fifo"
qemu_pid=""
watchdog_pid=""
slice_pid=""
lock_dir="$ROOT/target/hermes-sop"
lock_file="$lock_dir/active-qemu.lock"
cleanup() {
    if [ -n "$qemu_pid" ] && kill -0 "$qemu_pid" >/dev/null 2>&1; then
        kill "$qemu_pid" >/dev/null 2>&1 || true
        wait "$qemu_pid" >/dev/null 2>&1 || true
    fi
    if [ -n "$watchdog_pid" ] && kill -0 "$watchdog_pid" >/dev/null 2>&1; then
        kill "$watchdog_pid" >/dev/null 2>&1 || true
        wait "$watchdog_pid" >/dev/null 2>&1 || true
    fi
    if [ -n "$slice_pid" ] && kill -0 "$slice_pid" >/dev/null 2>&1; then
        kill "$slice_pid" >/dev/null 2>&1 || true
        wait "$slice_pid" >/dev/null 2>&1 || true
    fi
    exec 3>&- || true
    rm -f "$fifo" "$lock_file"
}
trap cleanup EXIT INT TERM

qemu_argv=(
    "$QEMU"
    -M virt,gic-version=4,virtualization=on
    -cpu cortex-a710
    -smp "$SMP"
    -m 2G
    -nographic
    -kernel "$KERNEL"
    -drive "file=$DISK,if=none,format=raw,id=fxfs,cache=writethrough"
    -device virtio-blk-device,drive=fxfs
    -netdev user,id=smrosnet
    -device virtio-net-device,netdev=smrosnet
    -accel tcg,thread=multi
    -qmp "unix:$lock_dir/qmp.sock,server,nowait"
    -monitor "unix:$lock_dir/mon.sock,server,nowait"
)
export PYTHONDONTWRITEBYTECODE=1
mkdir -p "$lock_dir"
printf 'pid=pending profile=%s\n' "${PROFILE:-none}" >"$lock_file"
note "campaign profile=${PROFILE:-none} smp=$SMP seed=$SEED iterations=$ITERATIONS timeout=$TIMEOUT"
python3 "$ROOT/scripts/smros-vm-launcher.py" \
    --write-campaign-preamble "$LOG" -- "${qemu_argv[@]}"
exec 4> >(python3 "$ROOT/scripts/stamp-serial.py" >>"$LOG")
"${qemu_argv[@]}" <"$fifo" >&4 2>&1 &
qemu_pid=$!
printf 'pid=%s profile=%s\n' "$qemu_pid" "${PROFILE:-none}" >"$lock_file"
stall="${STALL_TIMEOUT:-600}"
python3 "$ROOT/scripts/hermes-watchdog.py" "$qemu_pid" "$LOG" "$stall" \
    "$lock_dir/qmp.sock" "$lock_dir/mon.sock" &
watchdog_pid=$!

deadline=$((SECONDS + ${BOOT_TIMEOUT:-180}))
while [ "$SECONDS" -lt "$deadline" ]; do
    if grep -Fq "smros:/>" "$LOG"; then
        break
    fi
    if ! kill -0 "$qemu_pid" >/dev/null 2>&1; then
        note "qemu exited before prompt"
        exit 1
    fi
    sleep 1
done
if ! grep -Fq "smros:/>" "$LOG"; then
    note "no prompt"
    exit 1
fi
note "prompt_seen"
state_file="$lock_dir/state.json"
printf '{"profile":"%s","seed":"%s","iterations":%s,"vmc":"%s","hostjobs_every":%s}\n' \
    "${PROFILE:-none}" "$SEED" "$ITERATIONS" "${SMROS_HERMES_VMC:-on}" \
    "${SMROS_HERMES_HOSTJOBS:-1}" >"$state_file"
policy="${SMROS_HERMES_POLICY:-rr}"
if [ -n "${SMROS_HERMES_RESUME:-}" ]; then
    python3 "$ROOT/scripts/smros-vm-launcher.py" --expect-reboot 10.0.2.2 7070 \
        >/dev/null 2>&1 || note "resume cookie was not armed; guest may drop the checkpoint"
fi
printf 'hermes test-all suite=%s seed=%s iterations=%s hostjobs_every=%s vmc=%s policy=%s place=%s\n' \
    "${SMROS_HERMES_SUITE:-smoke}" "$SEED" "$ITERATIONS" "${SMROS_HERMES_HOSTJOBS:-1}" \
    "${SMROS_HERMES_VMC:-on}" "$policy" "${SMROS_HERMES_PLACE:-cpu0}" >&3
python3 "$ROOT/scripts/slice-serial.py" "$LOG" &
slice_pid=$!

if [ "$TIMEOUT" = "0" ]; then
    end=0
else
    end=$((SECONDS + TIMEOUT))
fi
while [ "$end" -eq 0 ] || [ "$SECONDS" -lt "$end" ]; do
    if grep -Fq "Hermes test-all result:" "$LOG"; then
        note "campaign_finished"
        grep -F "Hermes test-all summary" "$LOG" | tail -n 1 || true
        conclude_campaign
    fi
    if ! kill -0 "$qemu_pid" >/dev/null 2>&1; then
        note "qemu exited before campaign result"
        tail -n 40 "$LOG" >&2
        conclude_campaign
    fi
    sleep 5
done
note "campaign timeout"
tail -n 40 "$LOG" >&2
conclude_campaign

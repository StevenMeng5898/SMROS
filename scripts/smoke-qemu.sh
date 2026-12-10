#!/usr/bin/env bash
# Boot SMROS in QEMU long enough to prove that the kernel reaches the shell.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

ARCH="${ARCH:-aarch64-unknown-none}"
case "$ARCH" in
    x86_64-unknown-none|x86_64*)
        DEFAULT_QEMU_SYSTEM="qemu-system-x86_64"
        DEFAULT_KERNEL_IMAGE="$REPO_ROOT/target/x86_64-unknown-none/release/smros"
        DEFAULT_QEMU_MACHINE="q35"
        DEFAULT_QEMU_CPU="max"
        DEFAULT_QEMU_BLOCK_DEVICE="virtio-blk-pci,drive=fxfs"
        DEFAULT_QEMU_NET_DEVICE="virtio-net-pci,netdev=smrosnet"
        ;;
    riscv64gc-unknown-none-elf|riscv64*)
        DEFAULT_QEMU_SYSTEM="qemu-system-riscv64"
        DEFAULT_KERNEL_IMAGE="$REPO_ROOT/target/riscv64gc-unknown-none-elf/release/smros"
        DEFAULT_QEMU_MACHINE="virt"
        DEFAULT_QEMU_CPU="rv64"
        DEFAULT_QEMU_BLOCK_DEVICE="virtio-blk-device,drive=fxfs"
        DEFAULT_QEMU_NET_DEVICE="virtio-net-device,netdev=smrosnet"
        ;;
    *)
        DEFAULT_QEMU_SYSTEM="qemu-system-aarch64"
        DEFAULT_KERNEL_IMAGE="$REPO_ROOT/kernel8.img"
        DEFAULT_QEMU_MACHINE="virt,gic-version=4,virtualization=on"
        DEFAULT_QEMU_CPU="cortex-a710"
        DEFAULT_QEMU_BLOCK_DEVICE="virtio-blk-device,drive=fxfs"
        DEFAULT_QEMU_NET_DEVICE="virtio-net-device,netdev=smrosnet"
        ;;
esac

QEMU_SYSTEM="${QEMU_SYSTEM:-$DEFAULT_QEMU_SYSTEM}"
KERNEL_IMAGE="${KERNEL_IMAGE:-$DEFAULT_KERNEL_IMAGE}"
FXFS_DISK="${FXFS_DISK:-$REPO_ROOT/smros-fxfs.img}"
FXFS_DISK_SIZE="${FXFS_DISK_SIZE:-128M}"
QEMU_MACHINE="${QEMU_MACHINE:-$DEFAULT_QEMU_MACHINE}"
QEMU_CPU="${QEMU_CPU:-$DEFAULT_QEMU_CPU}"
QEMU_BLOCK_DEVICE="${QEMU_BLOCK_DEVICE:-$DEFAULT_QEMU_BLOCK_DEVICE}"
QEMU_NET_DEVICE="${QEMU_NET_DEVICE:-$DEFAULT_QEMU_NET_DEVICE}"
QEMU_SMP="${QEMU_SMP:-4}"
QEMU_MEMORY="${QEMU_MEMORY:-2G}"
SMROS_ST_TIMEOUT="${SMROS_ST_TIMEOUT:-180}"
SMROS_ST_LOG="${SMROS_ST_LOG:-$REPO_ROOT/target/smros-smoke-qemu.log}"
SMROS_ST_PROMPT="${SMROS_ST_PROMPT:-smros:/>}"
DEFAULT_SMROS_ST_REQUIRED_PATTERNS="SMROS-A Distributed AI-Native Operating System|[OK] Kernel initialized successfully!|[OK] Serial console initialized|[SYSCALL] Syscall handler initialized|[CHANNEL] Channel subsystem initialized|[INFO] Fast boot complete. Starting shell|[SHELL] Starting shell as scheduled thread...|=== Test Complete ===|[OK] syscall and POSIX fuzz completed|Hermes random campaign complete seed=1 iterations=1|Hermes denied forbidden command: kill|sigstress case=wake_xcpu|smp cores=|sched sample workers=|ZXSMOKE ok rounds=|PIPESMOKE ok|SMPSTRESS ok|$SMROS_ST_PROMPT"
SMROS_ST_REQUIRED_PATTERNS="${SMROS_ST_REQUIRED_PATTERNS:-$DEFAULT_SMROS_ST_REQUIRED_PATTERNS}"
SMROS_ST_COMMANDS="${SMROS_ST_COMMANDS:-testsc
sched sample 8
fuzzsc seed=1 iterations=1
hermes random seed=1 iterations=1
hermes exec kill
run /shared/n6_zx_smoke.elf
run /shared/n6_pipe_smoke.elf
run /shared/n6_smp_stress.elf}"

if ! command -v "$QEMU_SYSTEM" >/dev/null 2>&1; then
    echo "error: $QEMU_SYSTEM not found" >&2
    exit 1
fi

if ! command -v qemu-img >/dev/null 2>&1; then
    echo "error: qemu-img not found" >&2
    exit 1
fi

if [ ! -f "$KERNEL_IMAGE" ]; then
    echo "error: kernel image not found: $KERNEL_IMAGE" >&2
    echo "hint: run make build first" >&2
    exit 1
fi

mkdir -p "$(dirname "$SMROS_ST_LOG")"

if [ ! -f "$FXFS_DISK" ]; then
    echo "Creating persistent FxFS disk image: $FXFS_DISK"
    qemu-img create -f raw "$FXFS_DISK" "$FXFS_DISK_SIZE" >/dev/null
fi

input_fifo="${SMROS_ST_LOG}.stdin"
rm -f "$SMROS_ST_LOG" "$input_fifo"
mkfifo "$input_fifo"
exec 3<>"$input_fifo"
echo "utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
echo "git_head=$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || echo unknown)"
dirty_files="$(git -C "$REPO_ROOT" status --porcelain --untracked-files=no -- . ':(exclude)verification/logs' 2>/dev/null || true)"
if [ -n "$dirty_files" ]; then
    echo "git_dirty=true"
    echo "dirty_files<<END"
    printf '%s\n' "$dirty_files"
    echo "END"
else
    echo "git_dirty=false"
fi
echo "Booting SMROS smoke test for up to ${SMROS_ST_TIMEOUT}s..."

qemu_pid=""
commands_sent=0
runs_sent=0
last_command_was_run=0
smoke_commands=()
while IFS= read -r smoke_command || [ -n "$smoke_command" ]; do
    if [ -n "$smoke_command" ]; then
        smoke_commands+=("$smoke_command")
    fi
done <<< "$SMROS_ST_COMMANDS"
cleanup() {
    if [ -n "$qemu_pid" ] && kill -0 "$qemu_pid" >/dev/null 2>&1; then
        kill "$qemu_pid" >/dev/null 2>&1 || true
        wait "$qemu_pid" >/dev/null 2>&1 || true
    fi
    exec 3>&- || true
    rm -f "$input_fifo"
}
trap cleanup EXIT INT TERM

# Guest output that fails the run as soon as it appears, whatever the
# required patterns say. `[FAIL]` is the shell's failure prefix; the AArch64
# fatal exception handler and the panic handler both halt the guest.
SMROS_ST_FATAL_REGEX="${SMROS_ST_FATAL_REGEX:-KERNEL PANIC|\[PANIC\]|fatal synchronous exception|\[ERROR\] System halted|lock-order violation|lock held across|ZXSMOKE FAIL|PIPESMOKE FAIL|SMPSTRESS FAIL|\[FAIL\]}"
# testsc prints `=== Test Complete ===` from a Drop guard even after an early
# `[FAIL] ... return`. Only TestCompleteGuard::finish (the success path)
# prints the `[MEM] after:` snapshot right before it, so require that line.
TESTSC_SUCCESS_MARKER="[MEM] after:"
testsc_requested=0
case $'\n'"$SMROS_ST_COMMANDS"$'\n' in
    *$'\n'testsc$'\n'*) testsc_requested=1 ;;
esac

fail_on_fatal_output() {
    if grep -Eq "$SMROS_ST_FATAL_REGEX" "$SMROS_ST_LOG" 2>/dev/null; then
        echo "SMROS QEMU smoke test failed: fatal guest output (panic, fatal exception, or [FAIL])." >&2
        grep -En "$SMROS_ST_FATAL_REGEX" "$SMROS_ST_LOG" | tail -n 20 >&2 || true
        exit 1
    fi
}

testsc_succeeded() {
    [ "$testsc_requested" -eq 1 ] || return 0
    awk -v marker="$TESTSC_SUCCESS_MARKER" '
        index($0, "=== Memory Syscall Test ===") { inside = 1; seen = 0; next }
        inside && index($0, marker) { seen = 1 }
        inside && index($0, "=== Test Complete ===") { inside = 0; if (seen) ok = 1 }
        END { exit ok ? 0 : 1 }
    ' "$SMROS_ST_LOG"
}

# missing_patterns is filled by the latest check. Intermediate polls stay quiet:
# a pattern that has not been printed yet is not a failure until the deadline.
missing_patterns=()

required_patterns_missing() {
    local pattern
    local required_patterns=()
    missing_patterns=()
    IFS='|' read -r -a required_patterns <<< "$SMROS_ST_REQUIRED_PATTERNS"
    for pattern in "${required_patterns[@]}"; do
        if [ -z "$pattern" ]; then
            continue
        fi
        if ! grep -Fq "$pattern" "$SMROS_ST_LOG"; then
            missing_patterns+=("$pattern")
        fi
    done
    [ "${#missing_patterns[@]}" -gt 0 ]
}

report_missing_patterns() {
    local pattern
    required_patterns_missing || return 0
    echo "SMROS QEMU smoke test failed: required serial patterns are missing." >&2
    for pattern in "${missing_patterns[@]}"; do
        echo "missing required serial pattern: $pattern" >&2
    done
    return 1
}

pass_if_smoke_complete() {
    fail_on_fatal_output
    if ! grep -Fq "$SMROS_ST_PROMPT" "$SMROS_ST_LOG"; then
        return
    fi

    # One command at a time. `run` reprints the prompt as soon as the guest
    # starts, so the next `run` must wait for process finished (Busy must not
    # abandon a live launch).
    ready_for_next=0
    if [ "$commands_sent" -eq 0 ]; then
        ready_for_next=1
    elif [ "$last_command_was_run" -eq 1 ]; then
        finished="$(grep -Fc 'run: process finished' "$SMROS_ST_LOG" || true)"
        failed="$(grep -Fc 'ELF launch-failed' "$SMROS_ST_LOG" || true)"
        if [ $((finished + failed)) -ge "$runs_sent" ]; then
            ready_for_next=1
        fi
    else
        prompt_count="$(grep -Fc "$SMROS_ST_PROMPT" "$SMROS_ST_LOG" || true)"
        if [ "$prompt_count" -gt "$commands_sent" ]; then
            ready_for_next=1
        fi
    fi
    if [ "$commands_sent" -lt "${#smoke_commands[@]}" ] && [ "$ready_for_next" -eq 1 ]; then
        next="${smoke_commands[$commands_sent]}"
        printf '%s\n' "$next" >&3
        commands_sent=$((commands_sent + 1))
        case "$next" in
            run\ *)
                last_command_was_run=1
                runs_sent=$((runs_sent + 1))
                ;;
            *)
                last_command_was_run=0
                ;;
        esac
        return
    fi
    if [ "$commands_sent" -lt "${#smoke_commands[@]}" ]; then
        return
    fi

    # N-6: an EL0 object syscall or glibc program that panics the kernel
    # (lock-order inversion, kobj held across wake/block/schedule) must fail
    # at once instead of waiting out the timeout.
    if grep -E 'KERNEL PANIC|lock-order violation|lock held across|ZXSMOKE FAIL|PIPESMOKE FAIL|SMPSTRESS FAIL' "$SMROS_ST_LOG" >/dev/null 2>&1; then
        echo "SMROS QEMU smoke test failed: kernel panic or EL0 smoke FAIL." >&2
        grep -E -A6 'KERNEL PANIC|lock-order violation|lock held across|ZXSMOKE|PIPESMOKE|SMPSTRESS' "$SMROS_ST_LOG" | tail -n 40 >&2 || true
        exit 1
    fi
    if grep -E 'sigstress .* result=FAIL|smp cores=.* result=FAIL|sched sample workers=.* result=FAIL|lost=[1-9]|violations=[1-9]' "$SMROS_ST_LOG" >/dev/null 2>&1; then
        echo "SMROS QEMU smoke test failed: sigstress/smp/sched-sample reported FAIL or lost/violations > 0." >&2
        grep -E 'sigstress |smp cores=|sched sample |lost=|violations=' "$SMROS_ST_LOG" | tail -n 20 >&2 || true
        exit 1
    fi
    if ! required_patterns_missing; then
        if ! testsc_succeeded; then
            if grep -Fq "=== Test Complete ===" "$SMROS_ST_LOG"; then
                echo "SMROS QEMU smoke test failed: testsc printed '=== Test Complete ===' without its success marker '$TESTSC_SUCCESS_MARKER'." >&2
                exit 1
            fi
            return
        fi
        # Let the guest flush anything printed with the last line, then re-check.
        sleep 1
        fail_on_fatal_output
        echo "SMROS QEMU smoke test passed: found '$SMROS_ST_PROMPT' and every required serial pattern."
        echo "Log: $SMROS_ST_LOG"
        exit 0
    fi
}

"$QEMU_SYSTEM" \
    -M "$QEMU_MACHINE" \
    -cpu "$QEMU_CPU" \
    -smp "$QEMU_SMP" \
    -m "$QEMU_MEMORY" \
    -nographic \
    -kernel "$KERNEL_IMAGE" \
    -drive file="$FXFS_DISK",if=none,format=raw,id=fxfs,cache=writethrough \
    -device "$QEMU_BLOCK_DEVICE" \
    -netdev user,id=smrosnet \
    -device "$QEMU_NET_DEVICE" \
    <"$input_fifo" \
    >"$SMROS_ST_LOG" 2>&1 &
qemu_pid=$!

deadline=$((SECONDS + SMROS_ST_TIMEOUT))
status=0
while [ "$SECONDS" -lt "$deadline" ]; do
    pass_if_smoke_complete

    if ! kill -0 "$qemu_pid" >/dev/null 2>&1; then
        wait "$qemu_pid" || status=$?
        break
    fi

    sleep 1
done

pass_if_smoke_complete

if grep -Fq "$SMROS_ST_PROMPT" "$SMROS_ST_LOG"; then
    echo "SMROS QEMU smoke test failed: prompt '$SMROS_ST_PROMPT' was found, but required serial patterns were still missing." >&2
    report_missing_patterns || true
else
    echo "SMROS QEMU smoke test failed: did not find '$SMROS_ST_PROMPT'." >&2
    report_missing_patterns || true
fi
echo "QEMU exit status: $status" >&2
echo "Log tail:" >&2
tail -n 80 "$SMROS_ST_LOG" >&2 || true
exit 1

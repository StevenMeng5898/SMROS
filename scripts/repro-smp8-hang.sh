#!/bin/bash
# Run one POSIX test N times on an 8-vCPU guest. Each command waits until
# that run prints posixtest: completed. A halt or 120s of silence stops it.
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
count=500
smp=8
test_id="conformance/interfaces/mq_timedreceive/10-2.c"
while [ "$#" -gt 0 ]; do
    case "$1" in
        -n) count="$2"; shift 2 ;;
        --smp) smp="$2"; shift 2 ;;
        --test) test_id="$2"; shift 2 ;;
        *) echo "usage: repro-smp8-hang.sh [-n 500] [--smp 8] [--test ID]" >&2; exit 2 ;;
    esac
done
disk="$root/target/smoke/mq500.img"
log="$root/target/smoke/mq500.log"
src="$root/target/posix/aarch64/smros-fxfs.img"
cp -f "$src" "$disk"
rm -f "$log" "$log.stdin"
mkfifo "$log.stdin"
qemu-system-aarch64 \
    -M virt,gic-version=4,virtualization=on \
    -cpu cortex-a710 -smp "$smp" -m 2G -nographic \
    -kernel "$root/kernel8.img" \
    -drive "file=$disk,if=none,format=raw,id=fxfs,cache=writethrough" \
    -device virtio-blk-device,drive=fxfs \
    -netdev user,id=smrosnet -device virtio-net-device,netdev=smrosnet \
    <"$log.stdin" >"$log" 2>&1 &
qemu=$!
exec 3<>"$log.stdin"
cleanup() {
    exec 3>&- || true
    kill "$qemu" 2>/dev/null || true
    wait "$qemu" 2>/dev/null || true
    rm -f "$log.stdin"
}
trap cleanup EXIT INT TERM
end=$((SECONDS + 180))
while [ "$SECONDS" -lt "$end" ]; do
    if grep -q 'smros:/>' "$log"; then
        break
    fi
    sleep 1
done
grep -q 'smros:/>' "$log"
i=1
while [ "$i" -le "$count" ]; do
    before=$(grep -c 'posixtest: completed' "$log" || true)
    printf 'posixtest test %s\n' "$test_id" >&3
    wait_end=$((SECONDS + 120))
    while [ "$SECONDS" -lt "$wait_end" ]; do
        if grep -q 'fatal synchronous exception\|System halted\|KERNEL PANIC' "$log"; then
            echo "FAIL run=$i halt"
            exit 1
        fi
        now=$(grep -c 'posixtest: completed' "$log" || true)
        if [ "$now" -gt "$before" ]; then
            break
        fi
        sleep 0.2
    done
    now=$(grep -c 'posixtest: completed' "$log" || true)
    if [ "$now" -le "$before" ]; then
        echo "FAIL run=$i timeout"
        exit 1
    fi
    if grep -q '"timed_out":true\|"status":"fail"\|"status":"unresolved"' "$log"; then
        echo "FAIL run=$i bad-status"
        exit 1
    fi
    i=$((i + 1))
done
echo "PASS runs=$count test=$test_id smp=$smp"
exit 0

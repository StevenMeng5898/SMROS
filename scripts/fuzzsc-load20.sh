#!/bin/bash
# Twenty bounded fuzzsc runs on a 2-vCPU guest while the host burns CPU.
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
disk="$root/target/smoke/fuzz20.img"
log="$root/target/smoke/fuzz20.log"
src="$root/target/posix/aarch64/smros-fxfs.img"
cp -f "$src" "$disk"
rm -f "$log" "$log.stdin"
mkfifo "$log.stdin"
python3 - <<'PY' &
import hashlib, os, time
end = time.time() + 900
while time.time() < end:
    hashlib.sha256(os.urandom(1 << 16)).digest()
PY
load=$!
cleanup() {
    kill "$load" 2>/dev/null || true
    wait "$load" 2>/dev/null || true
    exec 3>&- || true
    if [ -n "${qemu:-}" ]; then
        kill "$qemu" 2>/dev/null || true
        wait "$qemu" 2>/dev/null || true
    fi
    rm -f "$log.stdin"
}
trap cleanup EXIT INT TERM
qemu-system-aarch64 \
    -M virt,gic-version=4,virtualization=on \
    -cpu cortex-a710 -smp 2 -m 2G -nographic \
    -kernel "$root/kernel8.img" \
    -drive "file=$disk,if=none,format=raw,id=fxfs,cache=writethrough" \
    -device virtio-blk-device,drive=fxfs \
    -netdev user,id=smrosnet -device virtio-net-device,netdev=smrosnet \
    <"$log.stdin" >"$log" 2>&1 &
qemu=$!
exec 3<>"$log.stdin"
end=$((SECONDS + 180))
while [ "$SECONDS" -lt "$end" ]; do
    if grep -q 'smros:/>' "$log"; then
        break
    fi
    sleep 1
done
grep -q 'smros:/>' "$log"
for i in $(seq 1 20); do
    before=$(grep -c '\[OK\] syscall and POSIX fuzz completed' "$log" || true)
    printf 'fuzzsc seed=1 iterations=1 time=1\n' >&3
    wait_end=$((SECONDS + 60))
    while [ "$SECONDS" -lt "$wait_end" ]; do
        if grep -q 'fatal synchronous exception\|System halted\|KERNEL PANIC' "$log"; then
            echo "FAIL run=$i halt"
            exit 1
        fi
        now=$(grep -c '\[OK\] syscall and POSIX fuzz completed' "$log" || true)
        if [ "$now" -gt "$before" ]; then
            break
        fi
        sleep 0.2
    done
    now=$(grep -c '\[OK\] syscall and POSIX fuzz completed' "$log" || true)
    if [ "$now" -le "$before" ]; then
        echo "FAIL run=$i timeout"
        exit 1
    fi
done
echo "PASS runs=20 smp=2"
exit 0

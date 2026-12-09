#!/bin/bash
# Cold-boot an 8-vCPU guest 50 times and require every CPU to be Online.
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
disk="$root/target/smoke/boot50.img"
if [ ! -f "$disk" ]; then
    qemu-img create -f raw "$disk" 64M >/dev/null
fi
for i in $(seq 1 50); do
    log="$root/target/smoke/boot50.log"
    rm -f "$log" "$log.pipe"
    mkfifo "$log.pipe"
    while IFS= read -r line; do
        printf '%s\n' "$line" >>"$log"
    done <"$log.pipe" &
    catpid=$!
    qemu-system-aarch64 \
        -M virt,gic-version=4,virtualization=on \
        -cpu cortex-a710 -smp 8 -m 2G -nographic \
        -kernel "$root/kernel8.img" \
        -drive "file=$disk,if=none,format=raw,id=fxfs,cache=writethrough" \
        -device virtio-blk-device,drive=fxfs \
        >"$log.pipe" 2>&1 &
    qemu=$!
    end=$((SECONDS + 45))
    ok=0
    while [ "$SECONDS" -lt "$end" ]; do
        if grep -q 'did not come online\|fatal synchronous exception' "$log"; then
            break
        fi
        if grep -q 'Online CPUs: 8/8' "$log" \
            && grep -q 'CPU0: Online' "$log" \
            && grep -q 'CPU7: Online' "$log"; then
            ok=1
            break
        fi
        sleep 0.5
    done
    kill "$qemu" 2>/dev/null || true
    wait "$qemu" 2>/dev/null || true
    wait "$catpid" 2>/dev/null || true
    rm -f "$log.pipe"
    if [ "$ok" != 1 ]; then
        echo "FAIL boot=$i"
        exit 1
    fi
    echo "boot $i Online CPUs: 8/8"
done
echo "PASS boots=50 smp=8"

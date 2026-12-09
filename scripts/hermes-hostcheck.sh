#!/bin/sh
# Refuse an 8-core SOP unless this machine is idle enough to own all eight CPUs.
set -eu
smp="${1:-8}"
if [ "$(nproc)" -lt "$smp" ]; then
    echo "host-exclusive=fail reason=nproc"
    exit 1
fi
# Wait for the previous profile's QEMU to leave the run queue. Checking
# immediately after 2/4 cores always sees load above 0.5.
end=$((SECONDS + 180))
while [ "$SECONDS" -lt "$end" ]; do
    load="$(awk '{print $1}' /proc/loadavg)"
    if awk "BEGIN { exit !($load < 0.5) }"; then
        break
    fi
    sleep 5
done
load="$(awk '{print $1}' /proc/loadavg)"
if awk "BEGIN { exit !($load >= 0.5) }"; then
    echo "host-exclusive=fail reason=load value=$load"
    exit 1
fi
if pgrep -a qemu-system >/dev/null 2>&1; then
    echo "host-exclusive=fail reason=other-qemu"
    exit 1
fi
avail="$(awk '/MemAvailable/ {print int($2/1024)}' /proc/meminfo)"
if [ "$avail" -lt 4096 ]; then
    echo "host-exclusive=fail reason=memory"
    exit 1
fi
echo "host-exclusive=pass"

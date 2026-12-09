#!/bin/sh
# Refuse an 8-core SOP unless this machine is idle enough to own all eight CPUs.
set -eu
smp="${1:-8}"
if [ "$(nproc)" -lt "$smp" ]; then
    echo "host-exclusive=fail reason=nproc"
    exit 1
fi
load="$(awk '{print $1}' /proc/loadavg)"
if awk "BEGIN { exit !($load >= 0.5) }"; then
    echo "host-exclusive=fail reason=load"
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

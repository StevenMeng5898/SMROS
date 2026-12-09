#!/usr/bin/env python3
"""Stop one Hermes QEMU when its serial log stops growing.

Dumps QMP cpu info and monitor registers, then SIGTERM and SIGKILL that pid
only. Other QEMU processes are left alone.
"""

from __future__ import annotations

import os
import signal
import socket
import subprocess
import sys
import time
from pathlib import Path


def send_unix(path: str, payload: str, wait: float = 1.0) -> str:
    try:
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.settimeout(wait)
        sock.connect(path)
        sock.sendall(payload.encode())
        chunks = []
        end = time.time() + wait
        while time.time() < end:
            try:
                data = sock.recv(65536)
            except socket.timeout:
                break
            if not data:
                break
            chunks.append(data)
        sock.close()
        return b"".join(chunks).decode("utf-8", "replace")
    except OSError as error:
        return f"unavailable: {error}\n"


def dump(run: Path, pid: int, qmp: str, monitor: str) -> None:
    hang = run / f"hang-{time.strftime('%Y%m%dT%H%M%S')}"
    hang.mkdir(parents=True, exist_ok=True)
    (hang / "qmp-cpus.txt").write_text(
        send_unix(qmp, '{"execute":"qmp_capabilities"}\n{"execute":"query-cpus-fast"}\n'),
        encoding="utf-8",
    )
    (hang / "registers.txt").write_text(
        send_unix(monitor, "info registers -a\ninfo irq\n"),
        encoding="utf-8",
    )
    tasks = Path(f"/proc/{pid}/task")
    lines = []
    if tasks.is_dir():
        for task in tasks.iterdir():
            stat = task / "stat"
            if stat.is_file():
                lines.append(stat.read_text(encoding="utf-8", errors="replace"))
    (hang / "tasks.txt").write_text("".join(lines), encoding="utf-8")
    print(f"watchdog dump {hang}", flush=True)


def main() -> int:
    if len(sys.argv) != 6:
        print(
            "usage: hermes-watchdog.py PID SERIAL STALL_SECONDS QMP MONITOR",
            file=sys.stderr,
        )
        return 2
    pid = int(sys.argv[1])
    serial = Path(sys.argv[2])
    stall = int(sys.argv[3])
    qmp = sys.argv[4]
    monitor = sys.argv[5]
    last_size = -1
    last_change = time.time()
    while True:
        try:
            os.kill(pid, 0)
        except OSError:
            return 0
        size = serial.stat().st_size if serial.is_file() else 0
        now = time.time()
        if size != last_size:
            last_size = size
            last_change = now
        elif now - last_change >= stall:
            print(f"watchdog stall pid={pid} seconds={stall}", flush=True)
            dump(serial.parent, pid, qmp, monitor)
            os.kill(pid, signal.SIGTERM)
            time.sleep(5)
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
            return 1
        time.sleep(5)


if __name__ == "__main__":
    sys.exit(main())

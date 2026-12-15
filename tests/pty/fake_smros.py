#!/usr/bin/env python3
"""Fake SMROS shell for the PTY tests. It does not import the kernel tree."""

from __future__ import annotations

import os
import sys
import termios
import time
import tty

CWD = "/"
HISTORY: list[str] = []
POLICY = "round-robin"
MODE = os.environ.get("FAKE_MODE", "pass")
SPEED = float(os.environ.get("FAKE_SPEED", "0"))


def prompt() -> str:
    shown = CWD if CWD else "/"
    return f"smros:{shown}> "


def setup_tty() -> None:
    if not os.isatty(0):
        return
    tty.setraw(0)
    attr = termios.tcgetattr(0)
    attr[1] = attr[1] | termios.OPOST | termios.ONLCR
    termios.tcsetattr(0, termios.TCSANOW, attr)


def emit(text: str) -> None:
    sys.stdout.buffer.write(text.encode())
    sys.stdout.buffer.flush()


def handle(line: str) -> bool:
    global CWD, POLICY
    if line in {"quit"}:
        return False
    if line.startswith("echo "):
        emit("Echo: " + line[5:] + "\n\n")
    elif line.startswith("mkdir "):
        emit(f"created {line[6:]}\n")
    elif line.startswith("cd "):
        target = line[3:]
        if target.startswith("/"):
            CWD = target or "/"
        elif CWD == "/":
            CWD = "/" + target
        else:
            CWD = CWD.rstrip("/") + "/" + target
    elif line == "pwd":
        emit(CWD + "\n")
    elif line.startswith("write "):
        parts = line.split()
        name = parts[1]
        data = " ".join(parts[2:])
        path = name if name.startswith("/") else (CWD.rstrip("/") + "/" + name if CWD != "/" else "/" + name)
        emit(f"wrote {len(data)} bytes to {path}\n")
    elif line.startswith("cat "):
        emit("state-ok\n")
    elif line == "sched status":
        emit(f"scheduler policy: {POLICY}\nactive threads: 1\n")
    elif line.startswith("sched set "):
        # Match SchedulePolicy::as_str: the shell accepts "rr" but prints "round-robin".
        requested = line.split()[-1].lower()
        POLICY = "round-robin" if requested in {"rr", "round-robin"} else requested
        emit(f"scheduler policy set to {POLICY}\n")
    elif line == "hermes exec kill":
        emit("Hermes denied forbidden command: kill\n")
    elif line == "sectest list":
        emit("sectest cases: all | undef | el0-read-kernel-ram\n")
        emit("el0-read-kernel-ram\n")
    elif line == "sectest undef":
        emit("SECTEST SUMMARY pass=103 fail=0 xfail=0 xpass=0\n")
    elif line.startswith("hermes random"):
        emit("Hermes random campaign complete seed=1 iterations=1 completed=1\n")
    elif line.startswith("hermes test-all"):
        hermes(line)
    elif line.startswith("run "):
        emit(prompt())
        time.sleep(SPEED)
        emit("run: process finished\n")
    elif line == "reboot":
        emit("Rebooting...\n")
        emit("SMROS Shell v0.5.0\n")
        if MODE != "resume-dropped":
            emit("Hermes resume: continuing\n")
    elif MODE == "usage" or "bogus" in line:
        emit("usage: hermes test-all suite=smoke|sop\n")
    return True


def hermes(line: str) -> None:
    if MODE == "panic":
        emit("KERNEL PANIC\n")
        return
    if MODE == "hang":
        time.sleep(30)
        return
    if MODE == "dribble":
        # Keep printing. A wall clock must not be reported as a silent stall.
        emit("Hermes test-all phase posixtest all\n")
        end = time.monotonic() + float(os.environ.get("FAKE_DRIBBLE_S", "30"))
        count = 0
        while time.monotonic() < end:
            count += 1
            emit(f"progress tests={count}/1600 pass={count} fail=0\n")
            time.sleep(0.15)
        return
    if MODE == "usage" or "bogus" in line or ("posixtest=skip" in line and "sop" not in line):
        emit("usage: hermes test-all suite=smoke|sop\n")
        return
    if MODE == "reboot-resume":
        emit("Rebooting...\n")
        emit("SMROS Shell v0.5.0\n")
        emit("Hermes resume: continuing\n")
    if MODE == "resume-dropped":
        emit("Rebooting...\n")
        emit("SMROS Shell v0.5.0\n")
        time.sleep(30)
        return
    total = 2
    for index in range(1, total + 1):
        if MODE == "fail-at-iter" and index == 1:
            emit(f"Hermes test-all iteration {index}/{total} op=bad\n")
            emit("[FAIL] injected\n")
            emit("Hermes test-all result: FAIL\n")
            return
        emit(f"Hermes test-all iteration {index}/{total} op=echo\n")
        time.sleep(SPEED)
    emit("Hermes test-all phase el0 deferred-to-host\n")
    emit("Hermes test-all result: PASS\n")


def main() -> None:
    setup_tty()
    if MODE == "eof":
        return
    if MODE == "boot-fatal":
        emit("KERNEL PANIC\n")
        time.sleep(2)
        return
    if MODE == "boot-soft":
        emit("usage: hermes test-all suite=smoke|sop\n")
        time.sleep(2)
        return
    emit("SMROS Shell v0.5.0\n")
    emit(prompt())
    buf = ""
    while True:
        try:
            char = os.read(0, 1)
        except OSError:
            break
        if not char:
            break
        if char in {b"\r", b"\n"}:
            emit("\n")
            line = buf
            buf = ""
            if line:
                HISTORY.append(line)
            if not handle(line):
                break
            emit(prompt())
            continue
        if char == b"\x1b":
            rest = os.read(0, 2)
            if rest == b"[A" and HISTORY:
                buf = HISTORY[-1]
                emit("\r" + prompt() + buf + "\x1b[K")
            continue
        if char in {b"\x08", b"\x7f"}:
            if buf:
                buf = buf[:-1]
                emit("\x08 \x08")
            continue
        if char == b"\x01":
            nxt = os.read(0, 1)
            if nxt == b"x":
                break
            continue
        if char == b"\t":
            buf += "    "
            emit("    ")
            continue
        buf += char.decode("utf-8", "replace")
        emit(char.decode("utf-8", "replace"))


if __name__ == "__main__":
    main()

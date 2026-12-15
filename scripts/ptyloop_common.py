#!/usr/bin/env python3
"""Shared helpers for the interactive SMROS shell recorder, replay, and bundles.

The tools drive the same `make run` PTY a person uses. They do not import the
kernel tree. Everything here is the Python standard library.
"""

from __future__ import annotations

import errno
import hashlib
import os
import re
import shlex
import signal
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROMPT_RE = re.compile(r"smros:[^\s>]*> $")
PROMPT_LINE_RE = re.compile(r"(?:^|\n)smros:[^\s>]*> ")
FATAL_RE = re.compile(
    r"KERNEL PANIC|\[PANIC\]|fatal synchronous exception|\[ERROR\] System halted|"
    r"lock-order violation|lock held across"
)
SOFT_FAIL_RE = re.compile(
    r"\[FAIL\]|^usage: hermes test-all|Hermes resume: .*dropping checkpoint|"
    r"^Hermes test-all result: FAIL",
    re.M,
)
ITER_RE = re.compile(r"Hermes test-all iteration (\d+)/(\d+)(?: op=(.*))?")
RESULT_RE = re.compile(r"^Hermes test-all result: (PASS|FAIL)\s*$", re.M)
BANNER_RE = re.compile(r"SMROS Shell v")
DEFERRED_RE = re.compile(r"^Hermes test-all phase (\S+) deferred-to-host$", re.M)
TYPED_HERMES_RE = re.compile(r"(?:^|[\s>])hermes test-all\b[^\n]*", re.M)
PHASE_RE = re.compile(r"^Hermes test-all phase .+$", re.M)
HERMES_LINE_RE = re.compile(r"^hermes test-all\b")

ADVISORY_OK = {
    "smoke-iterations",
    "sop-iterations",
    "smoke-hostjobs-every",
    "sop-hostjobs-every",
    "policy-coverage",
    "missing-posixtest-final",
    "summary-mismatch",
    "sectest-mismatch",
    "missing-verus-phase",
    "missing-verus-summary",
    "commit-dirty",
    "host-job-count",
    "random-count",
}
NEVER_OK = {
    "overall-fail",
    "result-fail",
    "contradiction",
    "sectest-fail",
    "phase-fail",
    "online-cpus",
    "cpu-not-online",
    "smp-cores",
    "cpus-mask",
    "commit-mismatch",
    "missing-commit",
    "notify-gate-late",
    "notify-gate-campaign-late",
}
RESUME_WAIT_DEFAULT = 120.0
WINDOW_LIMIT = 8 * 1024 * 1024


class LockBusy(TimeoutError):
    """The gate lock was not acquired before the bounded wait expired."""


# One flock wait. R6: never block past 60s; diagnose and return instead.
LOCK_WAIT_MAX = 60.0


def clamp_lock_wait(wait_s: float) -> float:
    """Cap a gate-lock wait at 60 seconds. Larger requests are not honored."""
    try:
        value = float(wait_s)
    except (TypeError, ValueError):
        return LOCK_WAIT_MAX
    if value < 0:
        return 0.0
    if value > LOCK_WAIT_MAX:
        return LOCK_WAIT_MAX
    return value


def gate_path() -> str:
    return os.environ.get("SMROS_GATE_LOCK", "/tmp/smros-gate.lock")


def hb_line(step: str, elapsed_s: float, status: str, summary: str) -> str:
    whole = max(0, int(elapsed_s))
    clock = f"{whole // 3600:02d}:{(whole % 3600) // 60:02d}:{whole % 60:02d}"
    return f"[PTY-LOOP] [{step}] [{clock}] [Status: {status}] [{summary}]"


def emit_hb(step: str, started: float, status: str, summary: str) -> None:
    print(hb_line(step, time.monotonic() - started, status, summary), flush=True)


class LineEmu:
    """Replay the bytes a person sees on the prompt line.

    ``\\r`` returns to column 0, ``\\b`` moves left, ``ESC[K`` erases to the
    end of the line, and ``ESC[D`` / ``ESC[C`` move the cursor. Printable
    bytes overwrite.
    """

    def __init__(self) -> None:
        self.lines: list[str] = [""]
        self.row = 0
        self.col = 0
        self._esc = ""

    def feed(self, data: bytes) -> None:
        for byte in data:
            self._byte(byte)

    def _byte(self, byte: int) -> None:
        if self._esc:
            self._esc += chr(byte)
            # ESC [ params/intermediates final. '[' itself is the introducer, not a final.
            if self._esc == "\x1b[":
                return
            if self._esc.startswith("\x1b[") and byte < 0x40:
                if len(self._esc) > 16:
                    self._esc = ""
                return
            if self._esc.startswith("\x1b[") and 0x40 <= byte <= 0x7E:
                self._apply_esc(self._esc)
                self._esc = ""
                return
            self._esc = ""
            return
        if byte == 0x1B:
            self._esc = "\x1b"
            return
        if byte == 0x0D:
            self.col = 0
            return
        if byte == 0x0A:
            self.lines.append("")
            self.row = len(self.lines) - 1
            self.col = 0
            return
        if byte in (0x08, 0x7F):
            if self.col > 0:
                self.col -= 1
            return
        if byte < 32:
            return
        line = self.lines[self.row]
        ch = chr(byte)
        if self.col < len(line):
            self.lines[self.row] = line[: self.col] + ch + line[self.col + 1 :]
        else:
            self.lines[self.row] = line + (" " * (self.col - len(line))) + ch
        self.col += 1

    def _apply_esc(self, seq: str) -> None:
        line = self.lines[self.row]
        if seq.endswith("K"):
            self.lines[self.row] = line[: self.col]
        elif seq.endswith("D") and self.col > 0:
            self.col -= 1
        elif seq.endswith("C"):
            self.col += 1

    def text(self) -> str:
        return "\n".join(self.lines)


def extract_commands(serial: str) -> list[str]:
    """Commands typed after a line-start prompt, with redraws collapsed."""
    commands: list[str] = []
    for match in PROMPT_LINE_RE.finditer(serial):
        rest = serial[match.end() :]
        newline = rest.find("\n")
        chunk = rest if newline < 0 else rest[:newline]
        emu = LineEmu()
        emu.feed(chunk.encode("utf-8", "replace"))
        line = emu.text().split("\n")[-1]
        line = re.sub(r"^smros:[^\s>]*> ", "", line).strip()
        if line:
            commands.append(line)
    return commands


def normalize_text(data: bytes | str) -> str:
    """CRLF to LF, then drop leftover CR, matching scripts/stamp-serial.py."""
    if isinstance(data, str):
        raw = data.encode("utf-8", "replace")
    else:
        raw = data
    text = raw.replace(b"\r\n", b"\n").replace(b"\r", b"").decode("utf-8", "replace")
    return text


def make_serial_log(raw: bytes, preamble: str) -> str:
    text = normalize_text(raw)
    if preamble and not preamble.endswith("\n"):
        preamble += "\n"
    return preamble + text


def signature(kind: str, key: str) -> str:
    normalized = key
    normalized = re.sub(r"\[[^\]]*\]", "", normalized)
    normalized = re.sub(r"0x[0-9a-fA-F]+", "0x", normalized)
    normalized = re.sub(r"seed=\d+", "seed=N", normalized)
    normalized = re.sub(r"iteration \d+/\d+", "iteration N/N", normalized)
    normalized = re.sub(r"\d{4,}", "N", normalized)
    digest = hashlib.sha1(f"{kind}|{normalized}".encode()).hexdigest()
    return digest[:12]


def is_never_ok(code: str) -> bool:
    if code in NEVER_OK or code.startswith("nested-qemu"):
        return True
    return code.startswith("post-guest-") and code.endswith("-fail")


def is_advisory_blocking(code: str) -> bool:
    return is_never_ok(code) or code not in ADVISORY_OK


def failure_key(
    kind: str,
    text: str,
    *,
    command: str = "",
    regex: str = "",
    problems: list[str] | None = None,
) -> str:
    """Stable key for one failure. Iteration numbers and addresses are not part of it."""
    if kind == "panic":
        loc = re.search(r"([\w./-]+\.\w+:\d+)", text)
        frames: list[str] = []
        if loc:
            frames = [line.strip() for line in text[loc.end() :].splitlines() if line.strip()][:2]
        where = loc.group(1) if loc else "panic"
        return " ".join([where, *frames])
    if kind == "fatal-exc":
        match = re.search(r"ESR[^\n]*", text) or re.search(r"(?i)exception class[^\n]*|exception[^\n]*", text)
        return match.group(0).strip() if match else "fatal-exc"
    if kind == "result-fail":
        for line in text.splitlines():
            if not line.startswith("Hermes phase "):
                continue
            if re.search(r"\bfail=0\b", line) and "FAIL" not in line:
                continue
            return line
        return "result-fail"
    if kind in {"summarizer", "grade"}:
        return ",".join(sorted(problems or []))
    if kind == "expect-miss":
        return f"{command}+{regex}"
    if kind == "timeout":
        # Wall clock expired. Not a stall: the guest may still have been printing.
        return "timeout"
    if kind == "hang":
        op = ""
        phase = ""
        for line in text.splitlines():
            found = ITER_RE.search(line)
            if found and found.group(3):
                op = found.group(3).strip()
            if line.startswith("Hermes test-all phase "):
                phase = line.strip()
        return f"{op}+{phase}"
    if kind == "resume-dropped":
        return "resume-dropped"
    return kind or "fail"


def parse_hermes_command(line: str) -> dict | None:
    """Parse one typed `hermes test-all` line. None when it is not that command."""
    stripped = line.strip()
    if not HERMES_LINE_RE.match(stripped):
        return None
    parts = stripped.split()
    args = parts[2:]
    suite = None
    iterations = None
    seed = 1
    extras: list[str] = []
    place_rr = False
    invalid = False
    for arg in args:
        if arg in {"smoke", "sop"} and suite is None:
            suite = arg
            continue
        if "=" not in arg:
            extras.append(arg)
            invalid = True
            continue
        key, value = arg.split("=", 1)
        if key == "suite" and suite is None and value in {"smoke", "sop"}:
            suite = value
            extras.append(arg)
        elif key == "iterations" and value.isdigit():
            iterations = int(value)
            extras.append(arg)
        elif key == "seed" and value.isdigit():
            seed = int(value)
            extras.append(arg)
        else:
            if key == "place" and value == "rr":
                place_rr = True
            extras.append(arg)
    if suite not in {"smoke", "sop"}:
        invalid = True
    if iterations is None and suite in {"smoke", "sop"}:
        iterations = 10 if suite == "smoke" else 10000
    return {
        "line": stripped,
        "suite": suite,
        "iterations": iterations or 0,
        "seed": seed,
        "place_rr": place_rr,
        "strict": suite in {"smoke", "sop"} and not extras and not invalid,
        "invalid": invalid or suite not in {"smoke", "sop"},
        "extras": extras,
    }


def parse_hermes_in_log(text: str) -> dict | None:
    match = TYPED_HERMES_RE.search(text)
    if not match:
        return None
    line = match.group(0).strip()
    line = re.sub(r"^>\s*", "", line)
    return parse_hermes_command(line)


def profile_values(smp: int) -> dict[str, str]:
    path = ROOT / "scripts" / "hermes-profiles" / f"smp{smp}.env"
    values: dict[str, str] = {}
    if not path.is_file():
        return values
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        values[key.strip()] = value.strip()
    return values


def boot_timeout_for(smp: int) -> int:
    return int(profile_values(smp).get("BOOT_TIMEOUT", "300"))


def stall_timeout_for(smp: int) -> int:
    return int(profile_values(smp).get("STALL_TIMEOUT", "600"))


def campaign_timeout_for(smp: int, iterations: int) -> int | None:
    """Wall clock from `scripts/run-hermes-campaign.sh` `campaign_timeout`.

    BOOT_TIMEOUT + POSIX_PHASE_BUDGET + iterations * T_ITER_BUDGET
    + HOST_STAGES_BUDGET + 600. This is not STALL_TIMEOUT. None when the
    profile does not define those four fields.
    """
    if iterations <= 0:
        return None
    values = profile_values(smp)
    keys = ("BOOT_TIMEOUT", "POSIX_PHASE_BUDGET", "T_ITER_BUDGET", "HOST_STAGES_BUDGET")
    if any(key not in values for key in keys):
        return None
    try:
        boot = int(values["BOOT_TIMEOUT"])
        posix = int(values["POSIX_PHASE_BUDGET"])
        per_iter = int(values["T_ITER_BUDGET"])
        host = int(values["HOST_STAGES_BUDGET"])
    except ValueError:
        return None
    return boot + posix + iterations * per_iter + host + 600


def load_case(name: str) -> dict:
    path = Path(name)
    if not path.is_file():
        path = ROOT / "tests" / "pty" / "cases" / f"{name}.json"
    if not path.is_file():
        raise SystemExit(f"case not found: {name}")
    import json

    case = json.loads(path.read_text(encoding="utf-8"))
    case["_path"] = str(path)
    for index, step in enumerate(case.get("steps", []), start=1):
        send = step.get("send", "")
        if len(send.encode("utf-8")) > 255:
            raise SystemExit(f"case {path.name} step {index} is longer than 255 bytes")
    return case


def _cmdline(pid: int) -> str:
    try:
        raw = Path(f"/proc/{pid}/cmdline").read_bytes()
    except OSError:
        return ""
    return raw.replace(b"\0", b" ").decode("utf-8", "replace")


def qemu_running() -> bool:
    """True when some other process is a qemu-system binary."""
    me = os.getpid()
    proc = Path("/proc")
    try:
        entries = list(proc.iterdir())
    except OSError:
        return False
    for entry in entries:
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        if pid == me:
            continue
        cmd = _cmdline(pid)
        if re.search(r"(^|[\s/])qemu-system(\s|$|-)", cmd):
            return True
    return False


def lock_holders(path: str) -> list[int]:
    try:
        info = os.stat(path)
    except OSError:
        return []
    found: list[int] = []
    proc = Path("/proc")
    try:
        entries = list(proc.iterdir())
    except OSError:
        return []
    for entry in entries:
        if not entry.name.isdigit():
            continue
        fd_dir = entry / "fd"
        try:
            fds = list(fd_dir.iterdir())
        except OSError:
            continue
        for fd in fds:
            try:
                target = os.stat(fd)
            except OSError:
                continue
            if target.st_ino == info.st_ino and target.st_dev == info.st_dev:
                found.append(int(entry.name))
                break
    return found


def reap_stale_gate_lock() -> bool:
    """Kill an idle launcher that inherited the gate lock.

    Only when this machine has no qemu-system process. A live QEMU means
    somebody is using the machine; leave the lock alone.
    """
    if qemu_running():
        return False
    path = gate_path()
    killed = False
    for pid in lock_holders(path):
        if pid == os.getpid():
            continue
        if "smros-vm-launcher" not in _cmdline(pid):
            continue
        print(
            f"[PTY-LOOP] [gate-lock] killing stale idle smros-vm-launcher pid={pid} "
            f"holding {path} (no qemu-system is running)",
            file=__import__("sys").stderr,
            flush=True,
        )
        try:
            os.kill(pid, signal.SIGTERM)
            killed = True
        except OSError:
            continue
    if killed:
        time.sleep(0.3)
        for pid in lock_holders(path):
            if pid == os.getpid():
                continue
            if "smros-vm-launcher" not in _cmdline(pid):
                continue
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        time.sleep(0.2)
    return killed


class GateLock:
    def __init__(self, fd: int, owner: str, *, noop: bool = False) -> None:
        self.fd = fd
        self.owner = owner
        self.noop = noop

    def release(self) -> None:
        if self.noop or self.fd < 0:
            self.fd = -1
            return
        import fcntl

        try:
            fcntl.flock(self.fd, fcntl.LOCK_UN)
        except OSError:
            pass
        try:
            os.close(self.fd)
        except OSError:
            pass
        self.fd = -1

    def __enter__(self) -> "GateLock":
        return self

    def __exit__(self, *args: object) -> None:
        self.release()


def diagnose_gate_lock(path: str | None = None) -> str:
    """One line: who holds the lock, and whether qemu-system is running."""
    target = path or gate_path()
    rows: list[str] = []
    for pid in lock_holders(target):
        cmd = " ".join(_cmdline(pid).split())
        if len(cmd) > 160:
            cmd = cmd[:160]
        rows.append(f"pid={pid} cmd={cmd or '?'}")
    holders = "; ".join(rows) if rows else "no visible holder"
    if qemu_running():
        state = "qemu-system is running; not killing other processes"
    else:
        state = "no qemu-system is running"
    return f"{holders}; {state}"


def gate_lock(wait_s: float, owner: str) -> GateLock:
    """Bounded exclusive lock. Never waits forever.

    ``SMROS_GATE_LOCK_HELD=1`` means the caller already holds the lock with
    ``flock -o``. Taking it again would deadlock, so this returns a no-op.
    The fd is not inheritable, which is the Python form of ``flock -o``.
    One wait is at most 60 seconds. On timeout, reap an idle launcher only
    when no qemu-system is running, try once more, then raise with a diagnosis.
    """
    wait_s = clamp_lock_wait(wait_s)
    if os.environ.get("SMROS_GATE_LOCK_HELD") == "1":
        print(
            hb_line("gate-lock", 0, "running", "SMROS_GATE_LOCK_HELD=1; not taking the lock"),
            flush=True,
        )
        return GateLock(-1, owner, noop=True)
    import fcntl

    path = gate_path()
    fd = os.open(path, os.O_CREAT | os.O_RDWR, 0o644)
    os.set_inheritable(fd, False)
    deadline = time.monotonic() + max(0.0, wait_s)
    started = time.monotonic()
    last_reap = started
    last_note = started - 30

    def try_lock() -> bool:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return False
        return True

    while True:
        if try_lock():
            break
        now = time.monotonic()
        if now >= deadline:
            # Last chance: an idle launcher may be the only holder.
            reap_stale_gate_lock()
            if try_lock():
                break
            os.close(fd)
            raise LockBusy(
                f"gate lock busy for {owner} after {wait_s:.0f}s; {diagnose_gate_lock(path)}"
            )
        if now - last_reap >= 60:
            reap_stale_gate_lock()
            last_reap = now
        if now - last_note >= 30:
            holder = ""
            owner_file = Path("/tmp/smros-gate.owner")
            if owner_file.is_file():
                holder = owner_file.read_text(encoding="utf-8", errors="replace").strip()
            print(
                f"[PTY-LOOP] [gate-lock] lock held ({holder or 'unknown'}), waiting "
                f"({now - started:.0f}s/{wait_s:.0f}s)",
                flush=True,
            )
            last_note = now
        time.sleep(0.2)
    try:
        Path("/tmp/smros-gate.owner").write_text(
            f"pid={os.getpid()} owner={owner} start={time.time()}\n",
            encoding="utf-8",
        )
    except OSError:
        pass
    return GateLock(fd, owner)


def write_preamble(path: Path | str, qemu_argv: list[str]) -> None:
    """Ask the launcher for the campaign preamble. Failure is infrastructure (exit 3)."""
    import sys

    if not qemu_argv:
        print("write_preamble: empty qemu argv", file=sys.stderr)
        raise SystemExit(3)
    proc = subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts" / "smros-vm-launcher.py"),
            "--write-campaign-preamble",
            str(path),
            "--",
            *qemu_argv,
        ],
        cwd=ROOT,
    )
    if proc.returncode != 0:
        print(f"write_preamble failed rc={proc.returncode}", file=sys.stderr)
        raise SystemExit(3)


def guess_qemu_argv(smp: int) -> list[str]:
    env = os.environ.copy()
    env["QEMU_SMP"] = str(smp)
    proc = subprocess.run(
        ["make", "-n", "-s", "run"],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
    )
    for line in (proc.stdout or "").splitlines():
        if "qemu-system" not in line:
            continue
        try:
            argv = shlex.split(line.strip())
        except ValueError:
            continue
        if argv and "qemu-system" in argv[0]:
            return argv
    return ["qemu-system-aarch64", "-M", "virt", "-smp", str(smp), "-nographic"]


def grade_serial(
    serial_log: str,
    *,
    smp: int,
    suite: str | None,
    iterations: int,
    seed: int,
    post_guest: str | None,
    mode: str,
) -> dict:
    """Run the campaign summarizer. Advisory mode drops ADVISORY_OK codes only."""
    if smp not in {1, 2, 4, 8}:
        guest = RESULT_RE.search(serial_log)
        fatal = FATAL_RE.search(serial_log) is not None
        ok = bool(guest and guest.group(1) == "PASS" and not fatal)
        return {
            "rc": 0 if ok else 1,
            "problems": [],
            "blocking": [],
            "mode": "ungraded-profile",
            "summary_path": "",
            "stderr": "",
        }
    cmd = [os.environ.get("PYTHON", "python3"), str(ROOT / "scripts" / "summarize-hermes-campaign.py")]
    # A suite selects the profile checks. Without one, grade the log the way
    # the summarizer's own passing-serial self-test does.
    if suite:
        cmd.extend(
            [
                "--profile",
                f"smp{smp}",
                "--iterations",
                str(iterations),
                "--seed",
                str(seed),
                "--suite",
                suite,
            ]
        )
        if "place=rr" not in serial_log:
            cmd.append("--allow-cpu0-only")
    if post_guest:
        cmd.extend(["--post-guest", post_guest])
    handle = tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".log", delete=False)
    try:
        handle.write(serial_log if serial_log.endswith("\n") else serial_log + "\n")
        handle.close()
        cmd.append(handle.name)
        done = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    finally:
        try:
            os.unlink(handle.name)
        except OSError:
            pass
    problems: list[str] = []
    match = re.search(r"campaign summary rejected: ([^\n]+)", done.stderr)
    if match:
        problems = [item.strip() for item in match.group(1).split(",") if item.strip()]
    blocking = [item for item in problems if is_advisory_blocking(item)]
    guest = RESULT_RE.search(serial_log)
    guest_pass = bool(guest and guest.group(1) == "PASS")
    fatal = FATAL_RE.search(serial_log) is not None
    soft = False
    for line in serial_log.splitlines():
        if SOFT_FAIL_RE.search(line):
            soft = True
            break
    if mode == "advisory":
        rc = 0 if guest_pass and not fatal and not soft and not blocking else 1
    else:
        rc = done.returncode
    summary_path = ""
    for line in (done.stdout or "").splitlines():
        if line.strip():
            summary_path = line.strip()
            break
    return {
        "rc": rc,
        "problems": problems,
        "blocking": blocking if mode == "advisory" else problems,
        "mode": mode,
        "summary_path": summary_path,
        "stderr": done.stderr,
        "guest_pass": guest_pass,
    }


class PtyChild:
    """One child on its own PTY and process group. kill() signals only that group."""

    def __init__(self, argv: list[str], env: dict, cwd: str, raw_path: str) -> None:
        import pty

        self.argv = argv
        self.raw_path = raw_path
        Path(raw_path).parent.mkdir(parents=True, exist_ok=True)
        self.raw = open(raw_path, "ab", buffering=0)
        self.window = bytearray()
        self.mark_at = 0
        self.qemu_argv: list[str] | None = None
        self.returncode: int | None = None
        self._reaped = False
        self.fd = -1
        pid, fd = pty.fork()
        if pid == 0:
            try:
                os.chdir(cwd)
                os.execvpe(argv[0], argv, env)
            except OSError as exc:
                os.write(2, f"exec failed: {exc}\n".encode())
            os._exit(127)
        self.pid = pid
        self.fd = fd
        os.set_inheritable(fd, False)
        os.set_blocking(fd, False)

    def mark(self) -> None:
        self.mark_at = len(self.window)

    def read_some(self, timeout: float) -> bytes:
        import select

        if self.fd < 0:
            return b""
        try:
            ready, _, _ = select.select([self.fd], [], [], timeout)
        except (OSError, ValueError):
            return b""
        if not ready:
            return b""
        try:
            data = os.read(self.fd, 65536)
        except BlockingIOError:
            return b""
        except OSError as exc:
            if exc.errno in {errno.EIO, errno.EBADF}:
                return b""
            raise
        if not data:
            return b""
        self.raw.write(data)
        self.window.extend(data)
        if len(self.window) > WINDOW_LIMIT:
            drop = len(self.window) - WINDOW_LIMIT
            del self.window[:drop]
            self.mark_at = max(0, self.mark_at - drop)
        if self.qemu_argv is None:
            self.descendants_qemu_argv()
        return data

    def send(self, text: str, char_delay_s: float = 0.0) -> None:
        data = text.encode()
        for index, byte in enumerate(data):
            self.send_bytes(bytes([byte]))
            if char_delay_s and index + 1 < len(data):
                time.sleep(char_delay_s)

    def send_bytes(self, data: bytes) -> None:
        if self.fd < 0:
            return
        view = data
        while view:
            try:
                wrote = os.write(self.fd, view)
            except BlockingIOError:
                time.sleep(0.01)
                continue
            except OSError:
                return
            view = view[wrote:]

    def window_text(self) -> str:
        return self.window.decode("utf-8", "replace")

    def since_mark(self) -> str:
        return self.window[self.mark_at :].decode("utf-8", "replace")

    def prompt_ready(self, quiet_s: float, quiet_at: float) -> bool:
        # Ignore a prompt that was already on screen before this step. The shell
        # has to send new bytes (echo, output, or the next prompt) first.
        if len(self.window) <= self.mark_at:
            return False
        tail = self.window_text()[-120:]
        if not PROMPT_RE.search(tail):
            return False
        return time.monotonic() - quiet_at >= quiet_s

    def wait_prompt(self, timeout: float, quiet_s: float = 0.15, *, watch_soft: bool = True) -> str:
        deadline = time.monotonic() + timeout
        quiet_at = time.monotonic()
        self.mark()
        while time.monotonic() < deadline:
            data = self.read_some(0.05)
            region = self.since_mark()
            if FATAL_RE.search(region):
                return "fatal"
            if watch_soft and SOFT_FAIL_RE.search(region):
                return "soft"
            if data:
                quiet_at = time.monotonic()
            if self.prompt_ready(quiet_s, quiet_at):
                return "prompt"
            if self.exited():
                # Drain once more so a prompt that raced with exit is visible.
                self.read_some(0.0)
                if self.prompt_ready(0.0, quiet_at):
                    return "prompt"
                return "eof"
        if self.exited():
            return "eof"
        return "timeout"

    def exited(self) -> bool:
        return self.poll() is not None

    def poll(self) -> int | None:
        if self._reaped:
            return self.returncode
        try:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
        except ChildProcessError:
            self._reaped = True
            self.returncode = self.returncode if self.returncode is not None else 0
            return self.returncode
        if pid == 0:
            return None
        self._reaped = True
        self.returncode = status
        return status

    def descendants_qemu_argv(self) -> list[str] | None:
        if self.qemu_argv:
            return self.qemu_argv
        for pid in _descendants(self.pid):
            try:
                raw = Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
            except OSError:
                continue
            argv = [part.decode("utf-8", "replace") for part in raw if part]
            if argv and Path(argv[0]).name.startswith("qemu-system"):
                self.qemu_argv = argv
                return argv
        return None

    def kill(self) -> None:
        if not self._reaped:
            try:
                os.killpg(self.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline and self.poll() is None:
                time.sleep(0.1)
            if self.poll() is None:
                try:
                    os.killpg(self.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                try:
                    os.waitpid(self.pid, 0)
                except ChildProcessError:
                    pass
                self._reaped = True
        self.close()

    def close(self) -> None:
        if self.fd >= 0:
            try:
                os.close(self.fd)
            except OSError:
                pass
            self.fd = -1
        if not self.raw.closed:
            self.raw.close()


def _descendants(root: int) -> list[int]:
    found = [root]
    children: dict[int, list[int]] = {}
    proc = Path("/proc")
    try:
        entries = list(proc.iterdir())
    except OSError:
        return found
    for path in entries:
        if not path.name.isdigit():
            continue
        try:
            stat = (path / "stat").read_text(encoding="utf-8", errors="replace")
            # comm can contain spaces and parentheses; rsplit from the end is safer
            rparen = stat.rfind(")")
            fields = stat[rparen + 2 :].split()
            parent = int(fields[1])
        except (OSError, IndexError, ValueError):
            continue
        children.setdefault(parent, []).append(int(path.name))
    stack = [root]
    while stack:
        current = stack.pop()
        for child in children.get(current, []):
            found.append(child)
            stack.append(child)
    return found

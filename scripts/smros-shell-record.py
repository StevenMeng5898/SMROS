#!/usr/bin/env python3
"""Record a typed SMROS shell session and export a replay case."""

from __future__ import annotations

import atexit
import json
import os
import signal
import sys
import termios
import time
import tty
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ptyloop_common as common  # noqa: E402

ROOT = common.ROOT
OLD_ATTR = None
CHILD: common.PtyChild | None = None


def main(argv: list[str]) -> int:
    if not argv or "--help" in argv:
        print(
            "usage: smros-shell-record.py [--smp N] [--run-cmd CMD] [--out DIR] "
            "[--no-lock|--lock-wait SECS] [--to-case NAME] [--list]",
            file=sys.stderr,
        )
        return 0 if "--help" in argv else 2
    if "--list" in argv:
        return list_sessions()
    if "--mark-fail" in argv:
        return mark_fail(argv)
    if "--to-case" in argv:
        return to_case(argv)
    return record(argv)


def sessions_root() -> Path:
    return ROOT / "target" / "shell-sessions"


def resolve_session(token: str) -> Path:
    root = sessions_root()
    if token in {"latest", ""}:
        path = (root / "latest").resolve()
    else:
        path = Path(token)
        if not path.is_dir():
            path = root / token
    if not path.is_dir():
        raise SystemExit(f"session not found: {token}")
    return path


def list_sessions() -> int:
    root = sessions_root()
    if not root.is_dir():
        return 0
    names = sorted(path for path in root.iterdir() if path.is_dir())
    for path in names[-20:]:
        verdict = ""
        verdict_path = path / "verdict.json"
        if verdict_path.is_file():
            try:
                verdict = json.loads(verdict_path.read_text(encoding="utf-8")).get("verdict", "")
            except json.JSONDecodeError:
                verdict = ""
        print(f"{path.name} {verdict}".rstrip())
    return 0


def mark_fail(argv: list[str]) -> int:
    session = resolve_session(_value(argv, "--session") or "latest")
    note = _value(argv, "--mark-fail") or "marked failed"
    (session / "verdict.json").write_text(
        json.dumps({"verdict": "FAIL", "note": note}) + "\n",
        encoding="utf-8",
    )
    print(session)
    return 0


def to_case(argv: list[str]) -> int:
    session = resolve_session(_value(argv, "--session") or "latest")
    name = _value(argv, "--to-case")
    if not name:
        print("--to-case needs a name", file=sys.stderr)
        return 2
    commands = json.loads((session / "commands.json").read_text(encoding="utf-8"))
    meta = {}
    meta_path = session / "meta.json"
    if meta_path.is_file():
        meta = json.loads(meta_path.read_text(encoding="utf-8"))
    start = int(_value(argv, "--from-step") or "1")
    end = int(_value(argv, "--to-step") or "0")
    tier = _value(argv, "--tier") or "fast"
    expect_from_output = "--expect-from-output" in argv
    items = commands.get("commands", [])
    if end <= 0:
        end = len(items)
    chosen = [item for item in items if start <= int(item.get("i", 0)) <= end]
    steps = []
    for item in chosen:
        line = item.get("line", "")
        step: dict = {"send": line, "wait": {"kind": "prompt"}}
        if line.startswith("run ") and ".elf" in line:
            step["wait"] = {"until": "run: process finished", "then_prompt": True}
        elif line.startswith("hermes test-all smoke") or line.startswith("hermes test-all sop"):
            step["wait"] = {"until": r"^Hermes test-all result: (PASS|FAIL)$", "then_prompt": True}
            step["grade"] = {"mode": "strict", "profile": "auto", "post_guest": "auto"}
            step["stall_s"] = "profile"
        elif line.strip() == "reboot":
            step["wait"] = {"until": "SMROS Shell v", "then_prompt": True}
        if expect_from_output:
            output = item.get("output", "")
            first = next((part.strip() for part in output.splitlines() if part.strip()), "")
            if first:
                step["expect"] = ["^" + re_escape_line(first) + "$"]
        steps.append(step)
    description = f"exported from {session.name}"
    if meta.get("disk_preexisted"):
        description += " 录制时用了持久盘，回放用新盘，可能无法复现；必要时 --disk-from。"
    case = {
        "schema": 1,
        "name": name,
        "tier": tier,
        "smp": int(meta.get("qemu_smp") or 4),
        "description": description,
        "steps": steps,
    }
    dest = ROOT / "tests" / "pty" / "cases" / f"{name}.json"
    if dest.exists() and "--force" not in argv:
        print(f"refusing to overwrite {dest} without --force", file=sys.stderr)
        return 2
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps(case, indent=2) + "\n", encoding="utf-8")
    print(dest)
    return 0


def re_escape_line(text: str) -> str:
    return __import__("re").escape(text)


def record(argv: list[str]) -> int:
    global CHILD, OLD_ATTR
    smp = int(_value(argv, "--smp") or os.environ.get("QEMU_SMP") or "4")
    out = _value(argv, "--out")
    run_cmd = _run_cmd(argv)
    lock_wait = common.clamp_lock_wait(float(_value(argv, "--lock-wait") or str(common.LOCK_WAIT_MAX)))
    no_lock = "--no-lock" in argv
    note = _value(argv, "--note") or ""
    grade_mode = _value(argv, "--grade") or "auto"
    extra = _extra_make(argv)
    lock = None
    if not no_lock:
        try:
            lock = common.gate_lock(lock_wait, "pty-record")
        except common.LockBusy as exc:
            print(common.hb_line("record", 0, "blocked", str(exc)), flush=True)
            return 3
    stamp = time.strftime("%Y%m%d-%H%M%S")
    session = Path(out) if out else sessions_root() / stamp
    session.mkdir(parents=True, exist_ok=True)
    disk = Path(os.environ.get("FXFS_DISK", str(ROOT / "smros-fxfs.img")))
    disk_preexisted = disk.exists()
    env = os.environ.copy()
    env["QEMU_SMP"] = str(smp)
    argv_run = run_cmd or ["make", "run", *extra]
    started = time.monotonic()
    child = common.PtyChild(argv_run, env, str(ROOT), str(session / "transcript.raw"))
    CHILD = child
    keys = (session / "keys.jsonl").open("a", encoding="utf-8")
    events = (session / "events.jsonl").open("a", encoding="utf-8")
    assembler = KeyLine()
    commands: list[dict] = []
    fatal = False
    prelude_written = False
    last_fsync = time.monotonic()
    last_status = 0.0
    last_output = time.monotonic()
    banners = 0
    current = ""
    last_iter = ""

    def event(kind: str, **fields: object) -> None:
        payload = {"t": round(time.monotonic() - started, 3), "kind": kind, **fields}
        events.write(json.dumps(payload, ensure_ascii=False) + "\n")
        events.flush()

    def restore_tty() -> None:
        global OLD_ATTR
        if OLD_ATTR is not None and os.isatty(0):
            try:
                termios.tcsetattr(0, termios.TCSANOW, OLD_ATTR)
            except OSError:
                pass
            OLD_ATTR = None

    def finalize(ended_by: str) -> str:
        keys.close()
        events.close()
        child.close()
        commands_doc = {"schema": 1, "session": session.name, "commands": commands}
        (session / "commands.json").write_text(json.dumps(commands_doc, indent=2) + "\n", encoding="utf-8")
        meta = {
            "git_head": _git_head(),
            "dirty": _git_dirty(),
            "qemu_smp": smp,
            "disk_preexisted": disk_preexisted,
            "argv": argv_run,
            "started": started,
            "ended": time.time(),
            "note": note,
            "env_qemu_smp": env.get("QEMU_SMP"),
        }
        (session / "meta.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
        if not prelude_written and not (session / "make-prelude.log").is_file():
            (session / "make-prelude.log").write_bytes(b"")
        _link_latest(session)
        restore_tty()
        if grade_mode != "off" and any(item["line"].startswith("hermes test-all ") for item in commands):
            return _grade_session(session, smp, ended_by, run_cmd=bool(run_cmd))
        return "FAIL" if ended_by == "fatal" else "PASS"

    def on_stop(signum: int, _frame: object) -> None:
        if child.fd >= 0 and not child.exited():
            child.send_bytes(b"\x01x")
            time.sleep(0.5)
            if not child.exited():
                child.kill()
        finalize("killed")
        raise SystemExit(0)

    if os.isatty(0):
        OLD_ATTR = termios.tcgetattr(0)
        tty.setraw(0)
        atexit.register(restore_tty)
    signal.signal(signal.SIGHUP, on_stop)
    signal.signal(signal.SIGTERM, on_stop)
    signal.signal(signal.SIGWINCH, lambda *_: _forward_winch(child))
    import select

    stdin_fd = sys.stdin.fileno()
    verdict = "PASS"
    try:
        while not child.exited():
            watch = [stdin_fd]
            if child.fd >= 0:
                watch.append(child.fd)
            try:
                ready, _, _ = select.select(watch, [], [], 0.2)
            except InterruptedError:
                continue
            if stdin_fd in ready:
                try:
                    data = os.read(stdin_fd, 4096)
                except OSError:
                    data = b""
                if data:
                    keys.write(json.dumps({"t": round(time.monotonic() - started, 3), "hex": data.hex()}) + "\n")
                    keys.flush()
                    child.send_bytes(data)
                    for line in assembler.feed(data):
                        current = line
                        entry = _command_entry(len(commands) + 1, line, time.monotonic() - started, data)
                        commands.append(entry)
                        event("cmd_start", line=line, i=entry["i"])
                        if line.startswith("hermes test-all"):
                            event("hermes_start", line=line)
                elif not os.isatty(0):
                    break
            if child.fd in ready:
                data = child.read_some(0)
                if data:
                    last_output = time.monotonic()
                    # The guest PTY is private. Mirror it so a controlling
                    # terminal (or the real-recorder test) can see the prompt.
                    try:
                        os.write(sys.stdout.fileno(), data)
                    except OSError:
                        pass
            if not prelude_written and b"Starting QEMU..." in child.window:
                marker = child.window.find(b"Starting QEMU...")
                (session / "make-prelude.log").write_bytes(bytes(child.window[:marker]))
                prelude_written = True
            text = child.window_text()
            new_banners = len(common.BANNER_RE.findall(text))
            while banners < new_banners:
                banners += 1
                event("banner", n=banners)
            if common.PROMPT_RE.search(text[-80:]):
                if commands and commands[-1].get("ended_by") == "":
                    commands[-1]["ended_by"] = "prompt"
                    commands[-1]["t_prompt_back"] = round(time.monotonic() - started, 3)
                    event("prompt")
            for match in common.ITER_RE.finditer(common.normalize_text(text)):
                label = f"{match.group(1)}/{match.group(2)}"
                if label != last_iter and int(match.group(1)) % 100 == 0:
                    last_iter = label
                    event("hermes_iter", iteration=label, op=match.group(3) or "")
            if common.RESULT_RE.search(common.normalize_text(text)):
                event("hermes_result", line=common.RESULT_RE.search(common.normalize_text(text)).group(0))
            if common.FATAL_RE.search(text):
                fatal = True
                event("fatal")
                break
            if time.monotonic() - last_output > 60 and time.monotonic() - last_status > 60:
                event("stall", age=round(time.monotonic() - last_output, 1))
            if time.monotonic() - last_fsync > 1:
                child.raw.flush()
                os.fsync(child.raw.fileno())
                last_fsync = time.monotonic()
            if time.monotonic() - last_status > 60:
                (session / "status.txt").write_text(
                    f"command={current}\niter={last_iter}\nidle={time.monotonic() - last_output:.0f}\nrestarts={max(0, banners - 1)}\n",
                    encoding="utf-8",
                )
                last_status = time.monotonic()
                common.emit_hb(
                    "record",
                    started,
                    "running",
                    f"command={current or '-'} iter={last_iter or '-'} idle={time.monotonic() - last_output:.0f}s",
                )
        ended = "fatal" if fatal else "eof"
        if commands and commands[-1].get("ended_by") == "":
            commands[-1]["ended_by"] = ended
        (session / "status.txt").write_text(
            f"command={current}\niter={last_iter}\nidle={time.monotonic() - last_output:.0f}\nrestarts={max(0, banners - 1)}\n",
            encoding="utf-8",
        )
        verdict = finalize(ended)
    finally:
        restore_tty()
        if lock is not None:
            lock.release()
    if verdict == "FAIL":
        print(common.hb_line("record", time.monotonic() - started, "done", f"verdict=FAIL 会话 {session}"), flush=True)
        return 1
    print(common.hb_line("record", time.monotonic() - started, "done", f"verdict=PASS 会话 {session}"), flush=True)
    return 0


class KeyLine:
    def __init__(self) -> None:
        self.buf = ""
        self.history: list[str] = []
        self.esc = ""

    def feed(self, data: bytes) -> list[str]:
        done: list[str] = []
        for byte in data:
            if self.esc:
                self.esc += chr(byte)
                if self.esc == "\x1b[A":
                    if self.history:
                        self.buf = self.history[-1]
                    self.esc = ""
                elif self.esc == "\x1b[B":
                    self.esc = ""
                elif self.esc[-1:].isalpha() or len(self.esc) > 8:
                    self.esc = ""
                continue
            if byte == 0x1B:
                self.esc = "\x1b"
                continue
            if byte in (0x0D, 0x0A):
                if self.buf:
                    done.append(self.buf)
                    self.history.append(self.buf)
                self.buf = ""
                continue
            if byte in (0x08, 0x7F):
                self.buf = self.buf[:-1]
                continue
            if byte < 32:
                continue
            self.buf += chr(byte)
        return done


def _command_entry(index: int, line: str, t_start: float, typed: bytes) -> dict:
    parsed = common.parse_hermes_command(line)
    entry = {
        "i": index,
        "line": line,
        "t_start": round(t_start, 3),
        "t_prompt_back": None,
        "typed_hex": typed.hex(),
        "ended_by": "",
        "kind": "shell",
    }
    if parsed and not parsed.get("invalid"):
        entry.update(
            {
                "kind": "hermes_test_all",
                "suite": parsed["suite"],
                "seed": parsed["seed"],
                "iterations": parsed["iterations"],
            }
        )
    return entry


def _grade_session(session: Path, smp: int, ended_by: str, *, run_cmd: bool = False) -> str:
    raw_path = session / "transcript.raw"
    raw = raw_path.read_bytes() if raw_path.is_file() else b""
    marker = raw.find(b"Starting QEMU...")
    body = raw if marker < 0 else raw[raw.find(b"\n", marker) + 1 :]
    serial = session / "serial.log"
    qemu = CHILD.qemu_argv if CHILD is not None else None
    if not qemu:
        qemu = common.guess_qemu_argv(smp)
    try:
        common.write_preamble(serial, qemu)
        with serial.open("a", encoding="utf-8") as handle:
            handle.write(common.make_serial_log(body, ""))
    except SystemExit:
        serial.write_text(common.make_serial_log(body, ""), encoding="utf-8")
    text = serial.read_text(encoding="utf-8", errors="replace")
    parsed = common.parse_hermes_in_log(text) or {}
    mode = "strict" if parsed.get("strict") else "advisory"
    post_guest = _post_guest_for_record(session, text, ended_by, run_cmd=run_cmd)
    if (
        not run_cmd
        and parsed.get("suite") == "sop"
        and ended_by != "fatal"
        and common.RESULT_RE.search(text)
        and common.RESULT_RE.search(text).group(1) == "PASS"
    ):
        post_path = Path(post_guest) if post_guest else session / "post-guest.log"
        _append_sop_coverage(session, post_path)
        post_guest = str(post_path)
    graded = common.grade_serial(
        text,
        smp=smp,
        suite=parsed.get("suite"),
        iterations=int(parsed.get("iterations") or 0),
        seed=int(parsed.get("seed") or 1),
        post_guest=post_guest,
        mode=mode,
    )
    verdict = "PASS" if graded["rc"] == 0 and ended_by != "fatal" else "FAIL"
    (session / "verdict.json").write_text(
        json.dumps({"verdict": verdict, "grade": graded, "ended_by": ended_by}) + "\n",
        encoding="utf-8",
    )
    return verdict


def _post_guest_for_record(session: Path, text: str, ended_by: str, *, run_cmd: bool) -> str | None:
    """Attach el0/skt/st when the guest deferred them. Never starts a nested QEMU.

    A fake `--run-cmd` child is not `make run`. Guest FAIL still records
    `not-run` so the summarizer sees the three stages. A real PASS that
    deferred host stages is graded only after this QEMU has exited; the
    stages themselves are separate `make` invocations, same as replay.
    """
    path = session / "post-guest.log"
    guest = common.RESULT_RE.search(text)
    guest_pass = bool(guest and guest.group(1) == "PASS")
    deferred = bool(common.DEFERRED_RE.search(text))
    if run_cmd:
        if guest is not None and (not guest_pass or ended_by == "fatal"):
            _write_post_guest_not_run(path)
            return str(path)
        return None
    if guest_pass and deferred and ended_by != "fatal":
        if common.qemu_running():
            _write_post_guest_not_run(path)
            path.write_text(
                path.read_text(encoding="utf-8") + "skipped: qemu-system still running; not nesting QEMU\n",
                encoding="utf-8",
            )
            return str(path)
        _run_record_post_guest(session, path)
        return str(path)
    if (guest is not None and not guest_pass) or ended_by == "fatal":
        _write_post_guest_not_run(path)
        return str(path)
    return None


def _append_sop_coverage(session: Path, log: Path) -> None:
    """Closed sop-coverage job after post-guest. suite=smoke never calls this."""
    formal = ""
    for candidate in (
        ROOT / "target" / "hermes-tests" / "verus.log",
        ROOT / "verification" / "logs" / "verus-final-summary.txt",
    ):
        if candidate.is_file():
            formal = str(candidate)
            break
    cmd = [
        sys.executable,
        str(ROOT / "scripts" / "sop-coverage.py"),
        "--request-launcher",
        "--run-dir",
        str(session),
    ]
    if formal:
        cmd.extend(["--formal-log", formal])
    proc = __import__("subprocess").run(cmd, cwd=ROOT, capture_output=True, text=True)
    log.parent.mkdir(parents=True, exist_ok=True)
    with log.open("a", encoding="utf-8") as handle:
        handle.write(proc.stdout or "")
        if proc.stderr:
            handle.write(proc.stderr)
        if proc.returncode != 0:
            head = _git_head() or "missing"
            handle.write(
                "SOP-COVERAGE ut=missing it=missing st=missing formal=missing "
                f"status=FAIL reason=rc{proc.returncode} head={head} run={session.name}\n"
            )


def _write_post_guest_not_run(path: Path) -> None:
    path.write_text(
        "".join(f"Post-guest stage {name} not-run\n" for name in ("el0", "skt", "st")),
        encoding="utf-8",
    )


def _run_record_post_guest(session: Path, log: Path) -> None:
    stages = [
        ("el0", [sys.executable, str(ROOT / "tests/security/aarch64/run_el0_cases.py"), "--timeout", "180"]),
        (
            "skt",
            [
                "make",
                "skt",
                "SMROS_HERMES_ISOLATED=1",
                f"FXFS_DISK={session / 'skt-fxfs.img'}",
                f"SMROS_ST_LOG={session / 'skt-serial.log'}",
            ],
        ),
        (
            "st",
            [
                "make",
                "st",
                "SMROS_HERMES_ISOLATED=1",
                f"FXFS_DISK={session / 'st-fxfs.img'}",
                f"SMROS_ST_LOG={session / 'st-serial.log'}",
            ],
        ),
    ]
    with log.open("ab") as handle:
        for name, cmd in stages:
            proc = __import__("subprocess").run(cmd, cwd=ROOT, stdout=handle, stderr=__import__("subprocess").STDOUT)
            word = "PASS" if proc.returncode == 0 else "FAIL"
            handle.write(f"Post-guest stage {name} {word}\n".encode())
            handle.flush()


def _forward_winch(child: common.PtyChild) -> None:
    if not os.isatty(0) or child.fd < 0:
        return
    import fcntl
    import struct

    packed = fcntl.ioctl(0, termios.TIOCGWINSZ, struct.pack("HHHH", 0, 0, 0, 0))
    try:
        fcntl.ioctl(child.fd, termios.TIOCSWINSZ, packed)
    except OSError:
        pass


def _link_latest(session: Path) -> None:
    root = sessions_root()
    root.mkdir(parents=True, exist_ok=True)
    tmp = root / f".latest-tmp-{os.getpid()}"
    if tmp.is_symlink() or tmp.exists():
        tmp.unlink()
    tmp.symlink_to(session.name)
    os.replace(tmp, root / "latest")


def _git_head() -> str:
    proc = __import__("subprocess").run(
        ["git", "describe", "--always", "--dirty"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    return (proc.stdout or "").strip()


def _git_dirty() -> bool:
    proc = __import__("subprocess").run(["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True)
    return bool((proc.stdout or "").strip())


def _value(argv: list[str], flag: str) -> str | None:
    if flag not in argv:
        return None
    index = argv.index(flag)
    if index + 1 >= len(argv) or argv[index + 1].startswith("--"):
        return ""
    return argv[index + 1]


def _run_cmd(argv: list[str]) -> list[str] | None:
    if "--run-cmd" not in argv:
        return None
    index = argv.index("--run-cmd") + 1
    parts = []
    while index < len(argv) and not argv[index].startswith("--"):
        parts.append(argv[index])
        index += 1
    if len(parts) == 1 and " " in parts[0]:
        return __import__("shlex").split(parts[0])
    return parts or None


def _extra_make(argv: list[str]) -> list[str]:
    if "--" not in argv:
        return []
    return argv[argv.index("--") + 1 :]


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except KeyboardInterrupt:
        sys.exit(130)

#!/usr/bin/env python3
"""Replay typed SMROS shell commands through the same `make run` PTY."""

from __future__ import annotations

import json
import os
import re
import shlex
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ptyloop_common as common  # noqa: E402

ROOT = common.ROOT
FAST_CASES = ("basic-state", "sectest-sched", "hermes-guard")
LONG_CASES = (
    "hermes-smoke-smp2",
    "hermes-smoke-smp4",
    "hermes-sop-smp8",
    "pre-sop-smp8",
)


def main(argv: list[str]) -> int:
    if not argv or "--help" in argv:
        print(
            "usage: smros-shell-replay.py (--case NAME|PATH | --suite fast|long | "
            "--hermes smoke|sop|pre-sop) [--smp N[,N]] [--args TEXT] "
            "[--run-cmd CMD] [--grade auto|off|strict|advisory]",
            file=sys.stderr,
        )
        return 0 if argv and "--help" in argv else 2
    try:
        opts = parse_args(argv)
    except SystemExit as exc:
        return int(exc.code) if isinstance(exc.code, int) else 2
    if opts["error"]:
        print(opts["error"], file=sys.stderr)
        return 2
    started = time.monotonic()
    if opts["print_argv"]:
        return _print_launch_argv(opts)
    try:
        lock = common.gate_lock(opts["lock_wait"], "pty-replay")
    except common.LockBusy as exc:
        print(common.hb_line("replay", time.monotonic() - started, "blocked", str(exc)), flush=True)
        return 75
    try:
        plan = build_plan(opts)
        if isinstance(plan, int):
            return plan
        rc = 0
        built: set[int] = set()
        for case, smp in plan:
            if not opts["run_cmd"] and not opts["no_build"] and smp not in built:
                if not build_kernel(smp, opts, started):
                    return 3
                built.add(smp)
            one = run_case(case, smp, opts, started)
            if one != 0:
                rc = one
                if not opts["keep_going"]:
                    return rc
        return rc
    finally:
        lock.release()


def parse_args(argv: list[str]) -> dict:
    opts = {
        "case": None,
        "suite": None,
        "hermes": None,
        "smp": None,
        "args": "",
        "run_cmd": None,
        "out": None,
        "char_delay": 0.015,
        "quiet_ms": 150,
        "boot_timeout": None,
        "heartbeat": None,
        "stall": None,
        "total_secs": 0,
        "fail_fast": "soft",
        "lock_wait": common.LOCK_WAIT_MAX,
        "print_argv": False,
        "disk_from": None,
        "keep_disk": False,
        "no_build": False,
        "keep_going": False,
        "grade": "auto",
        "post_guest": "auto",
        "no_bundle": False,
        "upto": None,
        "error": "",
    }
    index = 0
    while index < len(argv):
        arg = argv[index]
        def need() -> str:
            nonlocal index
            if index + 1 >= len(argv):
                raise SystemExit(2)
            index += 1
            return argv[index]

        if arg == "--case":
            opts["case"] = need()
        elif arg == "--suite":
            opts["suite"] = need()
        elif arg == "--hermes":
            opts["hermes"] = need()
        elif arg == "--smp":
            opts["smp"] = need()
        elif arg == "--args":
            opts["args"] = need()
        elif arg == "--out":
            opts["out"] = need()
        elif arg == "--run-cmd":
            parts: list[str] = []
            index += 1
            while index < len(argv) and not argv[index].startswith("--"):
                parts.append(argv[index])
                index += 1
            index -= 1
            if len(parts) == 1 and " " in parts[0]:
                opts["run_cmd"] = shlex.split(parts[0])
            else:
                opts["run_cmd"] = parts
        elif arg == "--char-delay-ms":
            opts["char_delay"] = float(need()) / 1000.0
        elif arg == "--quiet-ms":
            opts["quiet_ms"] = int(need())
        elif arg == "--boot-timeout":
            opts["boot_timeout"] = float(need())
        elif arg == "--heartbeat":
            opts["heartbeat"] = float(need())
        elif arg == "--stall-secs":
            opts["stall"] = need()
        elif arg == "--total-secs":
            opts["total_secs"] = float(need())
        elif arg == "--fail-fast":
            opts["fail_fast"] = need()
        elif arg == "--lock-wait":
            opts["lock_wait"] = common.clamp_lock_wait(float(need()))
        elif arg == "--print-argv":
            opts["print_argv"] = True
        elif arg == "--disk-from":
            opts["disk_from"] = need()
        elif arg == "--keep-disk":
            opts["keep_disk"] = True
        elif arg == "--no-build":
            opts["no_build"] = True
        elif arg == "--keep-going":
            opts["keep_going"] = True
        elif arg == "--grade":
            opts["grade"] = need()
        elif arg == "--post-guest":
            opts["post_guest"] = need()
        elif arg == "--no-bundle":
            opts["no_bundle"] = True
        elif arg == "--upto":
            opts["upto"] = int(need())
        else:
            opts["error"] = f"unknown argument {arg}"
            return opts
        index += 1
    if opts["run_cmd"]:
        opts["no_build"] = True
    chosen = [opts["case"], opts["suite"], opts["hermes"]]
    if sum(item is not None for item in chosen) != 1:
        opts["error"] = "choose exactly one of --case, --suite, --hermes"
    return opts


def build_plan(opts: dict) -> list[tuple[dict, int]] | int:
    if opts["hermes"] == "sop":
        smp = _smp_list(opts, default=[8])[0]
        proc = __import__("subprocess").run(
            ["scripts/hermes-hostcheck.sh", str(smp)],
            cwd=ROOT,
        )
        if proc.returncode != 0:
            print(f"hermes-hostcheck.sh {smp} failed", file=sys.stderr)
            return 3
    cases: list[tuple[dict, int]] = []
    if opts["case"]:
        case = common.load_case(opts["case"])
        for smp in _smp_list(opts, default=[int(case.get("smp", 4))]):
            cases.append((case, smp))
        return cases
    if opts["suite"] == "fast":
        names = FAST_CASES
    elif opts["suite"] == "long":
        names = LONG_CASES
    elif opts["suite"]:
        print(f"unknown suite {opts['suite']}", file=sys.stderr)
        return 2
    else:
        names = []
    if names:
        for name in names:
            case = common.load_case(name)
            for smp in _smp_list(opts, default=[int(case.get("smp", 4))]):
                cases.append((case, smp))
        return cases
    which = opts["hermes"]
    if which == "pre-sop":
        case = common.load_case("pre-sop-smp8")
        for smp in _smp_list(opts, default=[int(case.get("smp", 8))]):
            cases.append((case, smp))
        return cases
    if which not in {"smoke", "sop"}:
        print(f"unknown hermes mode {which}", file=sys.stderr)
        return 2
    default_smp = [2, 4] if which == "smoke" else [8]
    line = f"hermes test-all {which}"
    if opts["args"]:
        line = f"{line} {opts['args']}".strip()
    if len(line.encode()) > 255:
        print("hermes command longer than 255 bytes", file=sys.stderr)
        return 2
    for smp in _smp_list(opts, default=default_smp):
        case = {
            "schema": 1,
            "name": f"hermes-{which}-smp{smp}",
            "tier": "long",
            "smp": smp,
            "steps": [
                {
                    "send": line,
                    "wait": {"until": r"^Hermes test-all result: (PASS|FAIL)$", "then_prompt": True},
                    "grade": {"mode": "strict" if not opts["args"] else "advisory", "post_guest": "auto"},
                    "stall_s": "profile",
                }
            ],
        }
        cases.append((case, smp))
    return cases


def make_run_argv(disk: Path, smp: int) -> list[str]:
    """`make run` argv. FXFS_DISK and QEMU_SMP are command-line assignments."""
    return ["make", "run", f"FXFS_DISK={disk}", f"QEMU_SMP={smp}"]


def _print_launch_argv(opts: dict) -> int:
    """Print the make argv and exit. Does not take the lock or start QEMU."""
    plan = build_plan(opts)
    if isinstance(plan, int):
        return plan
    if not plan:
        print("no cases", file=sys.stderr)
        return 2
    lines: list[str] = []
    for case, smp in plan:
        if opts["out"]:
            run = Path(opts["out"])
        else:
            run = ROOT / "target" / "pty-runs" / f"print-argv-smp{smp}-{case.get('name', 'case')}"
        disk = run / "fxfs.img"
        argv = list(opts["run_cmd"]) if opts["run_cmd"] else make_run_argv(disk, smp)
        lines.append(" ".join(shlex.quote(part) for part in argv))
    print("\n".join(lines))
    return 0


def _smp_list(opts: dict, default: list[int]) -> list[int]:
    if not opts["smp"]:
        return default
    return [int(part) for part in str(opts["smp"]).split(",") if part]


def build_kernel(smp: int, opts: dict, started: float) -> bool:
    step = f"replay:build smp{smp}"
    common.emit_hb(step, started, "running", f"make build QEMU_SMP={smp}")
    env = os.environ.copy()
    env["QEMU_SMP"] = str(smp)
    proc = __import__("subprocess").Popen(
        ["make", "build", f"QEMU_SMP={smp}"],
        cwd=ROOT,
        env=env,
        stdout=__import__("subprocess").PIPE,
        stderr=__import__("subprocess").STDOUT,
        text=True,
    )
    last = time.monotonic()
    assert proc.stdout is not None
    for line in proc.stdout:
        sys.stdout.write(line)
        sys.stdout.flush()
        if time.monotonic() - last >= _heartbeat(opts, ""):
            common.emit_hb(step, started, "running", line.strip()[:150] or "make build")
            last = time.monotonic()
    rc = proc.wait()
    if rc != 0:
        common.emit_hb(step, started, "running", f"make build failed rc={rc}")
        return False
    common.emit_hb(step, started, "done", f"kernel built QEMU_SMP={smp}")
    return True


def _heartbeat(opts: dict, command: str) -> float:
    if opts["heartbeat"] is not None:
        return float(opts["heartbeat"])
    if "hermes test-all sop" in command or "pre-sop" in command:
        return 600.0
    return 300.0


def run_case(case: dict, smp: int, opts: dict, started: float) -> int:
    name = case.get("name", "case")
    stamp = time.strftime("%Y%m%d-%H%M%S") + f"-{time.time_ns() % 1_000_000:06d}"
    if opts["out"]:
        run = Path(opts["out"])
    else:
        run = ROOT / "target" / "pty-runs" / f"{stamp}-smp{smp}-{name}"
    run.mkdir(parents=True, exist_ok=True)
    disk = run / "fxfs.img"
    if not opts["run_cmd"]:
        if opts["disk_from"]:
            __import__("shutil").copy(opts["disk_from"], disk)
        else:
            __import__("subprocess").run(
                ["qemu-img", "create", "-f", "raw", str(disk), "128M"],
                check=False,
                stdout=__import__("subprocess").DEVNULL,
            )
    env = os.environ.copy()
    env["QEMU_SMP"] = str(smp)
    env["SMROS_SYNC_HOST_SHARED"] = "0"
    if not opts["run_cmd"]:
        # FXFS_DISK is a makefile `=` assignment, so the environment does not
        # override it. Pass it on the command line or every run shares smros-fxfs.img.
        # QEMU_SMP stays on the command line too (M2); do not drop it.
        env["FXFS_DISK"] = str(disk)
        argv = make_run_argv(disk, smp)
    else:
        argv = list(opts["run_cmd"])
    child = common.PtyChild(argv, env, str(ROOT), str(run / "transcript.raw"))
    serial_at = 0
    prelude = run / "make-prelude.log"
    step_name = f"replay:{name} smp{smp}"
    restarts = 0
    last_iter = ""
    failure: dict | None = None
    try:
        boot_timeout = opts["boot_timeout"]
        if boot_timeout is None:
            boot_timeout = common.boot_timeout_for(smp) if not opts["run_cmd"] else 10
        boot = _boot(child, float(boot_timeout), opts["quiet_ms"] / 1000.0, prelude, started, step_name)
        serial_at = _serial_offset(child)
        if boot != "prompt":
            kind = "fatal-exc" if boot == "fatal" else "infra"
            failure = _fail(kind, 0, "", "", child.since_mark())
            code = 1 if boot == "fatal" else 3
            _stop_guest(child)
            code, failure = _finish(
                run, case, smp, opts, child, serial_at, failure, restarts, last_iter, started, code
            )
            return code
        steps = case.get("steps", [])
        limit = opts["upto"] if opts["upto"] else len(steps)
        for index, step in enumerate(steps[:limit], start=1):
            outcome = run_step(child, step, index, smp, opts, started, step_name, run)
            restarts += int(outcome.get("restarts", 0))
            if outcome.get("last_iter"):
                last_iter = outcome["last_iter"]
            if outcome["ok"]:
                continue
            failure = outcome
            if opts["fail_fast"] == "off":
                continue
            if opts["fail_fast"] == "hard" and outcome["kind"] not in {"panic", "fatal-exc", "hang", "timeout"}:
                continue
            break
        code = 0 if failure is None else _code_for(failure["kind"])
        _stop_guest(child)
        code, failure = _finish(
            run, case, smp, opts, child, serial_at, failure, restarts, last_iter, started, code
        )
        return code
    finally:
        _stop_guest(child)
        if not opts["keep_disk"] and disk.is_file() and failure is None:
            try:
                disk.unlink()
            except OSError:
                pass


def _boot(child: common.PtyChild, timeout: float, quiet: float, prelude: Path, started: float, step: str) -> str:
    deadline = time.monotonic() + timeout
    quiet_at = time.monotonic()
    last_hb = time.monotonic()
    seen_qemu = False
    while time.monotonic() < deadline:
        data = child.read_some(0.05)
        text = child.window_text()
        if not seen_qemu and "Starting QEMU..." in text:
            seen_qemu = True
            marker = text.find("Starting QEMU...")
            prelude.write_bytes(text[:marker].encode("utf-8", "replace"))
        if common.FATAL_RE.search(text):
            return "fatal"
        if data:
            quiet_at = time.monotonic()
        if child.prompt_ready(quiet, quiet_at):
            return "prompt"
        if child.exited():
            return "eof"
        if time.monotonic() - last_hb >= 60:
            common.emit_hb(step, started, "running", "phase=boot qemu=up" if not child.exited() else "phase=boot qemu=down")
            last_hb = time.monotonic()
    return "timeout"


def _serial_offset(child: common.PtyChild) -> int:
    text = child.window_text()
    marker = text.find("Starting QEMU...")
    if marker < 0:
        return 0
    # Bytes and characters can diverge; search the raw window for the marker.
    raw = bytes(child.window)
    found = raw.find(b"Starting QEMU...")
    if found < 0:
        return 0
    line_end = raw.find(b"\n", found)
    return len(raw) if line_end < 0 else line_end + 1


def run_step(
    child: common.PtyChild,
    step: dict,
    index: int,
    smp: int,
    opts: dict,
    started: float,
    step_name: str,
    run: Path,
) -> dict:
    send = step.get("send", "")
    child.mark()
    banners_before = len(common.BANNER_RE.findall(child.window_text()))
    child.send(send, opts["char_delay"])
    child.send("\r", 0)
    wait = step.get("wait") or {"kind": "prompt"}
    until = wait.get("until")
    then_prompt = bool(wait.get("then_prompt", bool(until)))
    quiet = opts["quiet_ms"] / 1000.0
    stall, wall = step_limits(step, smp, opts)
    deadline = None if wall is None else time.monotonic() + wall
    if _campaign_wait(step):
        wall_text = "none" if wall is None else f"{wall:.0f}s"
        common.emit_hb(
            step_name,
            started,
            "running",
            f"stall={stall:.0f}s wall={wall_text}",
        )
    last_byte = time.monotonic()
    last_hb = 0.0
    resume_deadline = None
    restarts = 0
    last_iter = ""
    phase = "boot"
    allow = [re.compile(item) for item in step.get("allow_soft", [])]
    hb_every = _heartbeat(opts, send)
    total = float(opts["total_secs"] or 0)
    while True:
        now = time.monotonic()
        if total and now - started >= total:
            return _fail("timeout", index, send, "wall-clock", child.since_mark(), restarts=restarts, last_iter=last_iter)
        if deadline is not None and now >= deadline:
            # The guest can still be printing. This is not a stall.
            return _fail("timeout", index, send, "wall-clock", child.since_mark(), restarts=restarts, last_iter=last_iter)
        data = child.read_some(0.05)
        region = child.since_mark()
        normalized = common.normalize_text(region)
        found = common.ITER_RE.findall(normalized)
        if found:
            last_iter = f"{found[-1][0]}/{found[-1][1]} op={found[-1][2] or ''}".strip()
        phase_lines = common.PHASE_RE.findall(normalized)
        if phase_lines:
            phase = phase_lines[-1].replace("Hermes test-all phase ", "", 1)
        banners = len(common.BANNER_RE.findall(child.window_text()))
        if banners > banners_before + restarts:
            restarts = banners - banners_before
            resume_deadline = time.monotonic() + _resume_wait()
        if resume_deadline is not None and _resume_seen(region):
            resume_deadline = None
        if resume_deadline is not None and time.monotonic() > resume_deadline:
            return _fail("resume-dropped", index, send, "", region, restarts=restarts, last_iter=last_iter)
        if common.FATAL_RE.search(region):
            kind = "panic" if re.search(r"PANIC", region) else "fatal-exc"
            return _fail(kind, index, send, "", region, restarts=restarts, last_iter=last_iter)
        soft_hit = _soft_line(normalized)
        if soft_hit and not any(item.search(soft_hit) or item.search(normalized) for item in allow):
            kind = "result-fail" if "result: FAIL" in soft_hit or normalized.endswith("FAIL") or "result: FAIL" in normalized else "soft"
            if "Hermes test-all result: FAIL" in normalized:
                kind = "result-fail"
            return _fail(kind, index, send, soft_hit, region, restarts=restarts, last_iter=last_iter)
        if data:
            last_byte = time.monotonic()
        until_hit = bool(until) and re.search(until, normalized, re.M) is not None
        prompt_back = child.prompt_ready(quiet, last_byte)
        if until:
            if until_hit and (not then_prompt or prompt_back):
                break
        elif prompt_back:
            break
        if child.exited():
            if until_hit or (not until and _expects_met(step, normalized)):
                break
            if send.strip() == "quit" and not common.FATAL_RE.search(region):
                break
            return _fail("infra", index, send, "", region, restarts=restarts, last_iter=last_iter)
        if time.monotonic() - last_byte > stall and not data:
            return _fail("hang", index, send, "", region, restarts=restarts, last_iter=last_iter)
        if time.monotonic() - last_hb >= hb_every:
            age = time.monotonic() - last_byte
            qemu = "down" if child.exited() else "up"
            if wall is None:
                wall_text = "wall=none"
            else:
                wall_text = f"wall_left={max(0.0, deadline - time.monotonic()):.0f}s"
            if last_iter:
                detail = f"iter={last_iter} restarts={restarts} last_output_age={age:.0f}s {wall_text} qemu={qemu}"
            else:
                detail = f"phase={phase} restarts={restarts} last_output_age={age:.0f}s {wall_text} qemu={qemu}"
            common.emit_hb(step_name, started, "running", detail)
            last_hb = time.monotonic()
    normalized = common.normalize_text(child.since_mark())
    missed = _missing_expect(step, normalized)
    if missed:
        return _fail("expect-miss", index, send, missed, child.since_mark(), restarts=restarts, last_iter=last_iter)
    prompt_expect = step.get("expect_prompt")
    if prompt_expect and re.search(prompt_expect, child.window_text()[-80:]) is None:
        tail = common.normalize_text(child.window_text()[-80:])
        if re.search(prompt_expect, tail) is None:
            return _fail("expect-miss", index, send, prompt_expect, child.since_mark(), restarts=restarts, last_iter=last_iter)
    for forbid in step.get("forbid", []):
        if re.search(forbid, normalized, re.M):
            return _fail("expect-miss", index, send, f"forbid:{forbid}", child.since_mark(), restarts=restarts, last_iter=last_iter)
    return {"ok": True, "restarts": restarts, "last_iter": last_iter, "kind": "pass", "step": index}


def _resume_wait() -> float:
    raw = os.environ.get("SMROS_PTY_RESUME_WAIT")
    if raw:
        return float(raw)
    return common.RESUME_WAIT_DEFAULT


def _campaign_wait(step: dict) -> bool:
    until = (step.get("wait") or {}).get("until")
    return bool(until) and "Hermes test-all result" in str(until)


def _iterations_for_step(step: dict) -> int:
    send = str(step.get("send") or "")
    if not send.startswith("hermes test-all"):
        return 0
    parsed = common.parse_hermes_command(send)
    if not parsed:
        return 0
    return int(parsed.get("iterations") or 0)


def step_limits(step: dict, smp: int, opts: dict) -> tuple[float, float | None]:
    """Stall seconds, and the step wall clock (None means stall-only).

    A step that waits for `Hermes test-all result` must not use STALL_TIMEOUT
    as its wall clock. The wall clock is the Hermes campaign timeout when the
    case does not set a different one. Reaching it is `timeout`, not `hang`.
    """
    stall = _stall_for(step, smp, opts)
    explicit = step.get("timeout")
    has_explicit = explicit is not None and explicit != ""
    if not _campaign_wait(step):
        if not has_explicit:
            return stall, max(stall, 60.0)
        return stall, float(explicit)
    if has_explicit and float(explicit) != stall:
        return stall, float(explicit)
    hermes = common.campaign_timeout_for(smp, _iterations_for_step(step))
    if hermes is None or float(hermes) <= stall:
        return stall, None
    return stall, float(hermes)


def _stall_for(step: dict, smp: int, opts: dict) -> float:
    raw = step.get("stall_s", opts["stall"] if opts["stall"] is not None else "profile")
    if opts["stall"] is not None and step.get("stall_s") is None:
        raw = opts["stall"]
    if opts["stall"] is not None and str(opts["stall"]) != "profile":
        raw = opts["stall"]
    if str(raw) == "profile":
        if opts["run_cmd"]:
            return 30.0
        return float(common.stall_timeout_for(smp))
    return float(raw)


def _soft_line(text: str) -> str:
    for line in text.splitlines():
        if common.SOFT_FAIL_RE.search(line):
            return line
    if common.SOFT_FAIL_RE.search(text):
        return text
    return ""


def _expects_met(step: dict, text: str) -> bool:
    return _missing_expect(step, text) is None


def _missing_expect(step: dict, text: str) -> str | None:
    for item in step.get("expect", []):
        if re.search(item, text, re.M) is None:
            return item
    return None


def _fail(kind: str, step: int, command: str, regex: str, region: str, restarts: int = 0, last_iter: str = "") -> dict:
    return {
        "ok": False,
        "kind": kind,
        "step": step,
        "command": command,
        "regex": regex,
        "region": region,
        "restarts": restarts,
        "last_iter": last_iter,
    }


def _code_for(kind: str) -> int:
    if kind in {"hang", "timeout"}:
        return 4
    if kind == "infra":
        return 3
    return 1


def _resume_seen(region: str) -> bool:
    for line in region.splitlines():
        if "Hermes resume" in line and "dropping checkpoint" not in line:
            return True
    return False


def _stop_guest(child: common.PtyChild) -> None:
    if child.exited():
        child.close()
        return
    child.send_bytes(b"\x01x")
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline and not child.exited():
        child.read_some(0.1)
    if not child.exited():
        child.kill()
    else:
        child.close()


def _finish(
    run: Path,
    case: dict,
    smp: int,
    opts: dict,
    child: common.PtyChild,
    serial_at: int,
    failure: dict | None,
    restarts: int,
    last_iter: str,
    started: float,
    code: int,
) -> tuple[int, dict | None]:
    del serial_at
    raw = b""
    raw_path = run / "transcript.raw"
    if raw_path.is_file():
        raw = raw_path.read_bytes()
    marker = raw.find(b"Starting QEMU...")
    if marker >= 0:
        line_end = raw.find(b"\n", marker)
        body = raw[line_end + 1 :] if line_end >= 0 else b""
    else:
        body = raw
    qemu_argv = child.qemu_argv or ([] if opts["run_cmd"] else common.guess_qemu_argv(smp))
    serial_path = run / "serial.log"
    if qemu_argv and not opts["run_cmd"]:
        try:
            common.write_preamble(serial_path, qemu_argv)
        except SystemExit:
            serial_path.write_text("", encoding="utf-8")
        with serial_path.open("a", encoding="utf-8") as handle:
            handle.write(common.make_serial_log(body, ""))
    else:
        serial_path.write_text(common.make_serial_log(body, ""), encoding="utf-8")
    text = serial_path.read_text(encoding="utf-8", errors="replace")
    command = ""
    parsed = None
    # A rejected `hermes test-all` (usage / denied) is not a campaign. The
    # parser still accepts `posixtest=skip`, so key off the guest result line
    # that only a started campaign prints. Otherwise the whole boot is graded
    # and the rejection invents missing-posixtest-final and friends.
    if common.RESULT_RE.search(text):
        for step in case.get("steps", []):
            send = step.get("send", "")
            if not send.startswith("hermes test-all"):
                continue
            candidate = common.parse_hermes_command(send)
            if candidate is None:
                continue
            command = send
            parsed = candidate
    grade_mode = _grade_mode(opts, case, parsed)
    post_path = None
    guest = common.RESULT_RE.search(text)
    guest_pass = bool(guest and guest.group(1) == "PASS")
    deferred = bool(common.DEFERRED_RE.search(text))
    if opts["post_guest"] != "off" and parsed and not opts["run_cmd"]:
        post_path = run / "post-guest.log"
        if guest_pass and deferred and failure is None:
            _post_guest(run, post_path, started)
            if parsed.get("suite") == "sop":
                _sop_coverage(run, post_path)
        elif not guest_pass or (failure and failure["kind"] in {"result-fail", "panic", "fatal-exc"}):
            with post_path.open("w", encoding="utf-8") as handle:
                for stage in ("el0", "skt", "st"):
                    handle.write(f"Post-guest stage {stage} not-run\n")
        else:
            post_path = None
    grade = {"rc": 0, "problems": [], "mode": grade_mode or "off"}
    if grade_mode and grade_mode != "off" and parsed:
        grade = common.grade_serial(
            text,
            smp=smp,
            suite=parsed.get("suite"),
            iterations=int(parsed.get("iterations") or 0),
            seed=int(parsed.get("seed") or 1),
            post_guest=str(post_path) if post_path and post_path.is_file() else None,
            mode=grade_mode,
        )
        if failure is None and grade["rc"] != 0:
            failure = _fail("summarizer", 0, command, "", text, restarts=restarts, last_iter=last_iter)
            failure["problems"] = grade.get("problems", [])
            code = 1
    kind = "pass" if failure is None else failure["kind"]
    problems = list(grade.get("problems") or [])
    if failure and failure.get("problems"):
        problems = list(failure["problems"])
    key = common.failure_key(
        kind,
        text if failure is None else failure.get("region", text),
        command=failure.get("command", command) if failure else command,
        regex=failure.get("regex", "") if failure else "",
        problems=problems,
    )
    sig = common.signature(kind, key)
    elapsed = time.monotonic() - started
    result = {
        "verdict": "PASS" if failure is None else "FAIL",
        "kind": kind,
        "step": 0 if failure is None else failure.get("step", 0),
        "signature": sig,
        "grade": {"mode": grade.get("mode", grade_mode or "off"), "rc": grade.get("rc", 0), "problems": problems},
        "restarts": restarts,
        "last_iter": last_iter,
        "elapsed": round(elapsed, 3),
        "case": case.get("_path") or case.get("name"),
        "smp": smp,
        "command": command,
        "seed": int(parsed.get("seed") or 1) if parsed else None,
        "iterations": int(parsed.get("iterations") or 0) if parsed else None,
    }
    (run / "results.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    # This run's signature, not the newest file under target/. repro.sh reads it.
    (run / "signature.txt").write_text(sig + "\n", encoding="utf-8")
    if failure is not None and not opts["no_bundle"]:
        bundle_main = ROOT / "scripts" / "sop-bundle.py"
        proc = __import__("subprocess").run(
            [sys.executable, str(bundle_main), "--run", str(run), "--out", str(run / "bundle")],
            cwd=ROOT,
        )
        print(run / "bundle", flush=True)
        if proc.returncode not in {0, 1}:
            print(f"sop-bundle rc={proc.returncode}", file=sys.stderr)
    status = "done" if failure is None else "running"
    common.emit_hb(
        f"replay:{case.get('name', 'case')} smp{smp}",
        started,
        status,
        f"verdict={result['verdict']} kind={kind} signature={sig}",
    )
    return code, failure


def _grade_mode(opts: dict, case: dict, parsed: dict | None) -> str | None:
    forced = opts["grade"]
    if forced == "off":
        return None
    if forced in {"strict", "advisory"}:
        return forced
    for step in case.get("steps", []):
        grade = step.get("grade") or {}
        if grade.get("mode") in {"strict", "advisory"}:
            return grade["mode"]
    if not parsed or parsed.get("invalid"):
        return None
    if opts["args"]:
        return "advisory"
    return "strict" if parsed.get("strict") else "advisory"


def _coverage_head() -> str:
    proc = __import__("subprocess").run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    return (proc.stdout or "").strip() or "missing"


def _sop_coverage(run: Path, log: Path) -> None:
    """Ask this checkout's launcher to run the closed sop-coverage job.

    The guest has already exited. el0/skt/st ran on the host; coverage reuses
    this run directory and does not accept a command string from the guest.
    """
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
        str(run),
    ]
    if formal:
        cmd.extend(["--formal-log", formal])
    proc = __import__("subprocess").run(cmd, cwd=ROOT, capture_output=True, text=True)
    with log.open("a", encoding="utf-8") as handle:
        handle.write(proc.stdout or "")
        if proc.stderr:
            handle.write(proc.stderr)
            if not proc.stderr.endswith("\n"):
                handle.write("\n")
        if proc.returncode != 0:
            head = _coverage_head()
            handle.write(
                "SOP-COVERAGE ut=missing it=missing st=missing formal=missing "
                f"status=FAIL reason=rc{proc.returncode} head={head} run={run.name}\n"
            )


def _post_guest(run: Path, log: Path, started: float) -> None:
    stages = [
        ("el0", [sys.executable, str(ROOT / "tests/security/aarch64/run_el0_cases.py"), "--timeout", "180"]),
        (
            "skt",
            [
                "make",
                "skt",
                "SMROS_HERMES_ISOLATED=1",
                f"FXFS_DISK={run / 'skt-fxfs.img'}",
                f"SMROS_ST_LOG={run / 'skt-serial.log'}",
            ],
        ),
        (
            "st",
            [
                "make",
                "st",
                "SMROS_HERMES_ISOLATED=1",
                f"FXFS_DISK={run / 'st-fxfs.img'}",
                f"SMROS_ST_LOG={run / 'st-serial.log'}",
            ],
        ),
    ]
    with log.open("ab") as handle:
        for name, cmd in stages:
            common.emit_hb("replay:post-guest", started, "running", f"stage={name}")
            proc = __import__("subprocess").Popen(cmd, cwd=ROOT, stdout=handle, stderr=__import__("subprocess").STDOUT)
            last = time.monotonic()
            while proc.poll() is None:
                if time.monotonic() - last >= 300:
                    common.emit_hb("replay:post-guest", started, "running", f"stage={name} still running")
                    last = time.monotonic()
                time.sleep(2)
            word = "PASS" if proc.returncode == 0 else "FAIL"
            handle.write(f"Post-guest stage {name} {word}\n".encode())
            handle.flush()


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except BrokenPipeError:
        sys.exit(0)

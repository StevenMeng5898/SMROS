#!/usr/bin/env python3
"""Host launcher for SMROS `vm -c`.

Run this on the host before starting SMROS:

    scripts/smros-vm-launcher.py

The SMROS guest reaches the host through QEMU user networking at 10.0.2.2 and
asks this daemon to spawn a real QEMU process for Linux VM configs.
"""

from __future__ import annotations

import argparse
import builtins
import hashlib
import json
from datetime import datetime
from zoneinfo import ZoneInfo

_PLAIN_PRINT = builtins.print


def print(*args, **kwargs):  # noqa: A001
    stamp = datetime.now(ZoneInfo("Asia/Tokyo")).isoformat(timespec="seconds")
    _PLAIN_PRINT(f"[{stamp}]", *args, **kwargs)

import os
import re
import shlex
import shutil
import signal
import socket
import socketserver
import subprocess
import sys
import threading
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DEFAULT_PORT = 7070
MAX_REQUEST = 4096
LAUNCHER_VERSION = 16
DEFAULT_LAUNCH_STABLE_SECONDS = 2.0
DEFAULT_LAUNCH_ATTEMPTS = 3
DEFAULT_LAUNCH_RETRY_DELAY_SECONDS = 0.4
DEFAULT_LINUX_BOOT_SECONDS = 45.0
DEFAULT_TERMINATE_TIMEOUT_SECONDS = 3.0
DEFAULT_TEST_TIMEOUT_SECONDS = 300.0
DEFAULT_TEST_JOB_ATTEMPTS = 3
DEFAULT_TEST_JOB_RETRY_DELAY_SECONDS = 1.0
LINUX_BOOT_MARKERS = ("SMROS Linux VM initramfs",)
MAX_TEST_LOG_BYTES = 64 * 1024

LOCK = threading.Lock()
TEST_JOB_LOCK = threading.Lock()
JOBS_LOCK = threading.Lock()
JOBS: dict[str, dict[str, object]] = {}
NEXT_JOB_TOKEN = 1
GUEST_SESSION = 0
EXPECT_GUEST_REBOOT = False
MAX_JOB_RECORDS = 32
PROCS: dict[str, subprocess.Popen[bytes]] = {}


def parse_request(data: bytes) -> tuple[str, dict[str, str]]:
    text = data.decode("utf-8", errors="strict")
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if not lines:
        raise ValueError("empty request")
    header = lines[0]
    if header not in {
        "SMROS_VM_LAUNCH 1",
        "SMROS_VM_STOP 1",
        "SMROS_VM_PING 1",
        "SMROS_VM_WAIT_BOOT 1",
        "SMROS_TRACE_SYNC 1",
        "SMROS_TEST_RUN 1",
        "SMROS_TEST_STATUS 1",
        "SMROS_VM_GUEST_BEGIN 1",
        "SMROS_VM_EXPECT_REBOOT 1",
        "SMROS_VM_RESUME_QUERY 1",
    }:
        raise ValueError("bad header")
    values: dict[str, str] = {}
    for line in lines[1:]:
        if line == "end":
            break
        if "=" not in line:
            raise ValueError(f"bad line: {line!r}")
        key, value = line.split("=", 1)
        if not key or "\x00" in value or "\n" in value or "\r" in value:
            raise ValueError("bad key/value")
        values[key] = value
    return header, values


def repo_path(raw: str | None, *, required: bool) -> Path | None:
    if not raw:
        if required:
            raise ValueError("missing required path")
        return None
    path = Path(raw)
    if not path.is_absolute():
        path = ROOT / path
    path = path.resolve()
    if required and not path.exists():
        raise FileNotFoundError(str(path))
    if path.exists() and ROOT not in path.parents and path != ROOT:
        raise ValueError(f"path escapes repo: {path}")
    return path


def retrying_launch(operation, attempts: int, delay_seconds: float, sleep=time.sleep):
    last_error: Exception | None = None
    for attempt in range(1, attempts + 1):
        try:
            return operation()
        except RuntimeError as exc:
            last_error = exc
            print(
                f"smros-vm-launcher: launch attempt {attempt}/{attempts} failed: {exc}",
                flush=True,
            )
            if attempt >= attempts:
                break
            sleep(delay_seconds)
    assert last_error is not None
    raise last_error


CROSS_CPU_NOTE = (
    "QEMU -smp and SMROS_CPUS select the hardware CPU count. "
    "ARM64 PSCI-starts each secondary CPU up to that count."
)
BOOT_SCRIPT_PATHS = (
    "scripts/smros-vm-launcher.py",
    "scripts/run-hermes-campaign.sh",
    "scripts/measure-notify-gate-sleep.sh",
)


def _git_describe() -> str:
    try:
        completed = subprocess.run(
            ["git", "-C", str(ROOT), "describe", "--always", "--dirty"],
            check=False,
            capture_output=True,
            text=True,
            timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired):
        return "unknown"
    text = (completed.stdout or "").strip()
    if completed.returncode != 0 or not text or any(char.isspace() for char in text):
        return "unknown"
    return text


def smp_from_argv(argv: list[str]) -> str:
    try:
        index = argv.index("-smp")
    except ValueError:
        return "8"
    if index + 1 >= len(argv):
        return "8"
    value = argv[index + 1]
    if value.isdigit() and 1 <= int(value) <= 64:
        return value
    return "8"


def campaign_serial_preamble(argv: list[str]) -> str:
    """Header written at the start of a guest serial log before QEMU runs.

    utc, git_head, git_dirty, and smros_commit come from this function. The
    kernel later prints the commit that was compiled into the image; the
    summary requires that line to match git_head as well.
    """
    described = _git_describe()
    utc = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    return (
        "qemu_argv=" + shlex.join(argv) + "\n"
        f"hardware_online_cpus={smp_from_argv(argv)}\n"
        + CROSS_CPU_NOTE
        + "\n"
        + f"utc={utc}\n"
        + f"git_head={described}\n"
        + f"git_dirty={'true' if described.endswith('-dirty') else 'false'}\n"
        + f"smros_commit={described}\n"
        + _boot_script_sha_lines()
    )


def _boot_script_sha_lines() -> str:
    lines = []
    for rel in BOOT_SCRIPT_PATHS:
        path = ROOT / rel
        if path.is_file():
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
        else:
            digest = "missing"
        lines.append(f"script_sha256 {rel}={digest}")
    return "\n".join(lines) + "\n"


def write_campaign_preamble(path: Path, argv: list[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(campaign_serial_preamble(argv))


def launch_qemu(values: dict[str, str]) -> str:
    name = values.get("name", "vm")
    kernel = repo_path(values.get("kernel"), required=True)
    initrd = repo_path(values.get("initrd"), required=False)
    dtb = repo_path(values.get("dtb"), required=False)
    disk = repo_path(values.get("disk"), required=False)

    cmd = [
        "qemu-system-aarch64",
        "-M",
        values.get("machine", "virt"),
        "-cpu",
        values.get("cpu", "cortex-a57"),
        "-smp",
        values.get("smp", "1"),
        "-m",
        values.get("memory", "512M"),
        "-display",
        values.get("display", "gtk"),
        "-monitor",
        "none",
        *qemu_serial_args(name, values.get("serial", "vc")),
        "-kernel",
        str(kernel),
        "-append",
        values.get("append", "console=ttyAMA0"),
        "-name",
        f"SMROS-{name}",
    ]
    if initrd is not None:
        cmd.extend(["-initrd", str(initrd)])
    if dtb is not None:
        cmd.extend(["-dtb", str(dtb)])
    if disk is not None:
        cmd.extend(
            [
                "-drive",
                f"file={disk},if=none,format={values.get('disk_format', 'raw')},id=rootfs",
                "-device",
                "virtio-blk-device,drive=rootfs",
            ]
        )

    log_path = vm_log_path(name)
    print("smros-vm-launcher: qemu " + shlex.join(cmd[1:]), flush=True)
    print(f"smros-vm-launcher: vm log {log_path.relative_to(ROOT)}", flush=True)

    def attempt() -> str:
        with LOCK:
            old = PROCS.get(name)
            if old is not None and old.poll() is None:
                print(f"smros-vm-launcher: replacing running VM {name} pid={old.pid}", flush=True)
                terminate_process(old)
            for pid in terminate_qemu_by_name(name):
                print(f"smros-vm-launcher: terminated stale VM {name} pid={pid}", flush=True)
            try:
                serial = serial_log_path(name)
                serial.parent.mkdir(parents=True, exist_ok=True)
                serial.write_text(campaign_serial_preamble(cmd))
            except OSError:
                pass
            log_file = log_path.open("ab", buffering=0)
            log_file.write(f"\n--- launch {time.strftime('%Y-%m-%d %H:%M:%S')} ---\n".encode())
            log_file.write(("qemu " + shlex.join(cmd[1:]) + "\n").encode())
            print(
                f"smros-vm-launcher: parallel-qemu kind=vm-c-demo name={name}",
                flush=True,
            )
            try:
                env = qemu_environment()
                env["SMROS_QEMU_ALLOW"] = "vm-c-demo"
                proc = subprocess.Popen(
                    cmd,
                    cwd=str(ROOT),
                    env=env,
                    stdin=subprocess.DEVNULL,
                    stdout=log_file,
                    stderr=subprocess.STDOUT,
                    close_fds=True,
                    start_new_session=True,
                )
            except Exception:
                log_file.close()
                raise
            log_file.close()
            PROCS[name] = proc
        wait_for_stable_launch(name, proc, log_path)
        print(f"smros-vm-launcher: launched {name} pid={proc.pid}", flush=True)
        return f"OK pid={proc.pid} log={log_path.relative_to(ROOT)}\n"

    return retrying_launch(attempt, launch_attempts(), launch_retry_delay_seconds())


def stop_qemu(values: dict[str, str]) -> str:
    name = values.get("name", "")
    pid_text = values.get("pid", "0")
    with LOCK:
        proc = PROCS.pop(name, None)
    if proc is not None and proc.poll() is None:
        terminate_process(proc)
        return "OK stopped=tracked\n"
    killed = terminate_qemu_by_name(name)
    if killed:
        return f"OK stopped=name count={len(killed)}\n"
    try:
        pid = int(pid_text)
    except ValueError:
        pid = 0
    if pid > 0:
        try:
            os.kill(pid, signal.SIGTERM)
            wait_pid_exit(pid, terminate_timeout_seconds())
            return "OK stopped=pid\n"
        except ProcessLookupError:
            return "OK stopped=already-exited\n"
    return "OK stopped=none\n"


def git_commit() -> str:
    try:
        result = subprocess.run(
            ["git", "-C", str(ROOT), "rev-parse", "--short=12", "HEAD"],
            capture_output=True,
            text=True,
            check=False,
            timeout=2,
        )
    except (OSError, subprocess.TimeoutExpired):
        return "unknown"
    commit = result.stdout.strip()
    if result.returncode == 0 and commit:
        return commit
    return "unknown"


def git_dirty() -> bool:
    try:
        result = subprocess.run(
            [
                "git",
                "-C",
                str(ROOT),
                "status",
                "--porcelain",
                "--untracked-files=no",
                "--",
                ".",
                ":(exclude,glob)**/__pycache__/**",
                ":(exclude,glob)**/*.pyc",
            ],
            capture_output=True,
            text=True,
            check=False,
            timeout=2,
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    return result.returncode == 0 and bool(result.stdout.strip())


def script_sha256() -> str:
    digest = hashlib.sha256(Path(__file__).resolve().read_bytes()).hexdigest()
    return digest


def code_fingerprint() -> str:
    """Identity of the on-disk launcher.

    `make run` used to keep any version>=11 daemon. The fingerprint changes
    when this file changes or the git checkout is dirty, so the start script
    replaces that process instead of leaving the old sanitizer in place.
    """
    dirty = "-dirty" if git_dirty() else ""
    return wire_token(f"{git_commit()}{dirty}:{script_sha256()}")


def wire_token(value: str, limit: int = 180) -> str:
    chars = []
    for char in value:
        if char.isascii() and char.isprintable() and not char.isspace():
            chars.append(char)
        else:
            chars.append("_")
    token = "".join(chars)
    return token[:limit] or "unknown"


def argv_token(job: str) -> str:
    return wire_token(",".join(host_job_command(job)), limit=220)


COMMIT = git_commit()
FINGERPRINT = code_fingerprint()


def launcher_status() -> str:
    session, expect_reboot = guest_resume_fields()
    return (
        f"OK version={LAUNCHER_VERSION} commit={wire_token(COMMIT)} "
        f"fingerprint={FINGERPRINT} "
        f"root={wire_token(str(ROOT))} argv_ut={argv_token('ut')} "
        f"host_jobs_inflight={host_jobs_inflight()} "
        "monitor_none=1 stale_qemu_cleanup=1 "
        "trace_sync=1 stable_launch=1 vm_log=1 hermes_test_jobs=1 linux_boot=1 "
        "launch_retry=1 async_test_jobs=1 "
        f"guest_reset=1 reboot_cookie=1 guest_session={session} "
        f"expect_reboot={expect_reboot}\n"
    )


def accept_running_launcher(status_text: str) -> bool:
    """True only for a current daemon bound to this checkout.

    Version 11 daemons already advertised hermes_test_jobs=1, so `make run`
    used to leave a pre-fix process in place. That process kept the old
    summary sanitizer (Unicode letters preserved, so zh_CN make errors stayed
    Chinese and punctuation became underscores).
    """
    if not status_text.startswith("OK "):
        return False
    fields = {
        part.split("=", 1)[0]: part.split("=", 1)[1]
        for part in status_text.split()
        if "=" in part
    }
    try:
        version = int(fields.get("version", "0"))
    except ValueError:
        return False
    if version < LAUNCHER_VERSION:
        return False
    for key in (
        "monitor_none",
        "trace_sync",
        "stable_launch",
        "vm_log",
        "hermes_test_jobs",
        "linux_boot",
        "launch_retry",
        "async_test_jobs",
        "guest_reset",
        "reboot_cookie",
    ):
        if fields.get(key) != "1":
            return False
    if fields.get("root") != wire_token(str(ROOT)):
        return False
    if fields.get("fingerprint") != FINGERPRINT:
        return False
    if fields.get("argv_ut") != argv_token("ut"):
        return False
    return True


def fixed_test_jobs() -> set[str]:
    """Closed job set. Callers cannot supply host command text."""
    return {
        "ut",
        "it",
        "el0",
        "skt",
        "st",
        "posix-tool-test",
        "posix-fetch",
        "posix-audit",
        "posix-build",
        "posix-stage",
        "launcher-test",
        "verus",
        "cbmc-futex",
        "signal-wake-model",
        "futex-stress",
        "sop-coverage",
    }


def parse_test_job(values: dict[str, str]) -> tuple[str, ...]:
    if set(values) != {"job"}:
        raise ValueError("test request requires exactly one job field")
    job = values["job"]
    if job not in fixed_test_jobs():
        raise ValueError(f"unsupported test job: {job}")
    return tuple(host_job_command(job))


def host_make_command(job: str) -> list[str]:
    """Always build the repo-root ut/it rules, independent of the caller's cwd."""
    if job not in {"ut", "it"}:
        raise ValueError(f"unsupported test job: {job}")
    return make_job_command(job)


def make_job_command(job: str, extra: list[str] | None = None) -> list[str]:
    command = [
        "make",
        "-C",
        str(ROOT),
        "-f",
        str(ROOT / "Makefile"),
        job,
    ]
    if extra:
        command.extend(extra)
    return command


def host_job_command(job: str) -> list[str]:
    if job not in fixed_test_jobs():
        raise ValueError(f"unsupported test job: {job}")
    if job in {"ut", "it"}:
        return host_make_command(job)
    if job == "el0":
        return [
            sys.executable,
            str(ROOT / "tests" / "security" / "aarch64" / "run_el0_cases.py"),
            "--timeout",
            "180",
        ]
    if job == "sop-coverage":
        # Fixed argv. The run directory and formal log come from
        # target/hermes-tests/sop-coverage-context.json, never from the request.
        return [
            sys.executable,
            str(ROOT / "scripts" / "sop-coverage.py"),
            "--from-launcher-context",
        ]
    if job in {"skt", "st"}:
        disk = ROOT / "target" / "hermes-tests" / f"{job}-fxfs.img"
        log = ROOT / "target" / "hermes-tests" / f"{job}-serial.log"
        return make_job_command(
            job,
            [
                "SMROS_HERMES_ISOLATED=1",
                f"FXFS_DISK={disk}",
                f"SMROS_ST_LOG={log}",
            ],
        )
    return make_job_command(job)


def verus_toolchain_present() -> bool:
    if (ROOT / ".tools" / "verus" / "current" / "verus").is_file():
        return True
    return shutil.which("verus") is not None


def cbmc_present() -> bool:
    if (ROOT / ".tools" / "cbmc" / "current" / "cbmc").is_file():
        return True
    return shutil.which("cbmc") is not None


def verus_stopped_before_proofs(output: str) -> bool:
    """The coverage audit gates `make verus` before any harness runs.

    A missing classification or shared-logic include is a toolchain/repo gate,
    not a failed proof. Proof failures stay ordinary job failures.
    """
    markers = (
        "docs/VERUS_COVERAGE.md must classify",
        "missing Verus include for shared logic",
        "missing Verus macro use",
    )
    return any(marker in output for marker in markers)


def job_unavailable_reason(job: str) -> str | None:
    """Missing tools are UNAVAILABLE, never a silent pass.

    Verus is not in this list: a missing toolchain is a hard job failure.
    """
    if job in {"el0", "skt", "st"}:
        if shutil.which(os.environ.get("QEMU_SYSTEM", "qemu-system-aarch64")) is None:
            return "UNAVAILABLE_qemu"
        if not (ROOT / "kernel8.img").is_file():
            return "UNAVAILABLE_kernel"
    if job == "cbmc-futex" and not cbmc_present():
        return "UNAVAILABLE_toolchain"
    return None


def test_job_attempts() -> int:
    raw = os.environ.get("SMROS_HERMES_TEST_JOB_ATTEMPTS")
    if raw is None:
        return DEFAULT_TEST_JOB_ATTEMPTS
    try:
        value = int(raw)
    except ValueError:
        return DEFAULT_TEST_JOB_ATTEMPTS
    if value < 1:
        return 1
    if value > 5:
        return 5
    return value


def test_job_retry_delay_seconds() -> float:
    return env_float(
        "SMROS_HERMES_TEST_JOB_RETRY_DELAY_SECONDS",
        DEFAULT_TEST_JOB_RETRY_DELAY_SECONDS,
    )


def test_job_environment() -> dict[str, str]:
    env = os.environ.copy()
    for name in list(env):
        # A parent `make -C somewhere` stores that directory in MAKEFLAGS /
        # GNUMAKEFLAGS and CURDIR. Leaving it set makes `make ut` miss the
        # repo-root rules (`make[1]: *** No rule to make target 'ut'`).
        if name.startswith("MAKE") or name in {"MFLAGS", "GNUMAKEFLAGS", "CURDIR", "RUSTFLAGS"}:
            env.pop(name, None)
    env["CARGO_TERM_COLOR"] = "never"
    env["LC_ALL"] = "C"
    env["LANG"] = "C"
    env["LANGUAGE"] = "C"
    extra_path = [
        str(ROOT / ".tools" / "cbmc" / "current"),
        str(ROOT / ".tools" / "verus" / "current"),
        str(ROOT / ".tools" / "qemu-user" / "current"),
        env.get("PATH", ""),
    ]
    env["PATH"] = os.pathsep.join(part for part in extra_path if part)
    return env


def next_job_token() -> str:
    global NEXT_JOB_TOKEN
    token = str(NEXT_JOB_TOKEN)
    NEXT_JOB_TOKEN += 1
    if NEXT_JOB_TOKEN > 1_000_000:
        NEXT_JOB_TOKEN = 1
    return token


def jobs_state_path() -> Path:
    override = os.environ.get("SMROS_VM_LAUNCHER_JOBS")
    if override:
        return Path(override)
    return ROOT / "target" / "hermes-tests" / "host-jobs.json"


def persist_jobs_locked() -> None:
    path = jobs_state_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "next": NEXT_JOB_TOKEN,
        "jobs": JOBS,
        "guest_session": GUEST_SESSION,
        "expect_reboot": EXPECT_GUEST_REBOOT,
    }
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(payload), encoding="utf-8")
    temporary.replace(path)


def load_jobs() -> None:
    global NEXT_JOB_TOKEN, GUEST_SESSION, EXPECT_GUEST_REBOOT
    path = jobs_state_path()
    if not path.exists():
        return
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return
    jobs = payload.get("jobs")
    if isinstance(jobs, dict):
        JOBS.clear()
        JOBS.update(jobs)
    try:
        NEXT_JOB_TOKEN = int(payload.get("next", NEXT_JOB_TOKEN))
    except (TypeError, ValueError):
        return
    try:
        GUEST_SESSION = int(payload.get("guest_session", GUEST_SESSION))
    except (TypeError, ValueError):
        return
    # A daemon restart is host `make run` / terminate, not a Hermes reboot.
    # Restoring the cookie would let a leftover resume.cfg continue.
    EXPECT_GUEST_REBOOT = False


def reset_jobs_for_tests() -> None:
    global NEXT_JOB_TOKEN, GUEST_SESSION, EXPECT_GUEST_REBOOT
    with JOBS_LOCK:
        JOBS.clear()
        NEXT_JOB_TOKEN = 1
        GUEST_SESSION = 0
        EXPECT_GUEST_REBOOT = False
        path = jobs_state_path()
        if path.exists():
            path.unlink()


def current_guest_session() -> int:
    with JOBS_LOCK:
        return GUEST_SESSION


def guest_resume_fields() -> tuple[int, int]:
    with JOBS_LOCK:
        return GUEST_SESSION, int(EXPECT_GUEST_REBOOT)


def reset_guest_state_locked() -> None:
    global EXPECT_GUEST_REBOOT
    JOBS.clear()
    EXPECT_GUEST_REBOOT = False
    persist_jobs_locked()


def begin_guest_session() -> str:
    """Host `make run` starts a new QEMU. Hermes reboot does not call this."""
    global GUEST_SESSION
    with JOBS_LOCK:
        reset_guest_state_locked()
        GUEST_SESSION += 1
        if GUEST_SESSION == 0:
            GUEST_SESSION = 1
        persist_jobs_locked()
        session = GUEST_SESSION
    print(f"smros-vm-launcher: guest-begin session={session}", flush=True)
    return f"OK guest_session={session} guest_reset=1 expect_reboot=0\n"


def mark_expect_guest_reboot() -> str:
    """Hermes `reboot` marks an in-guest reset. Host `make run` never calls this."""
    global EXPECT_GUEST_REBOOT
    with JOBS_LOCK:
        EXPECT_GUEST_REBOOT = True
        persist_jobs_locked()
        session = GUEST_SESSION
    print(f"smros-vm-launcher: expect-reboot session={session}", flush=True)
    return f"OK expect_reboot=1 reboot_cookie=1 guest_session={session}\n"


def consume_guest_resume() -> str:
    """Boot-time resume query. Consumes the cookie so leftover boots cannot continue."""
    global EXPECT_GUEST_REBOOT
    with JOBS_LOCK:
        expect_reboot = EXPECT_GUEST_REBOOT
        EXPECT_GUEST_REBOOT = False
        persist_jobs_locked()
        session = GUEST_SESSION
    print(
        f"smros-vm-launcher: resume-query session={session} expect_reboot={int(expect_reboot)}",
        flush=True,
    )
    return (
        f"OK guest_session={session} expect_reboot={int(expect_reboot)} "
        "reboot_cookie=1\n"
    )


def launcher_rpc(host: str, port: int, request: bytes, ok_token: str) -> str:
    with socket.create_connection((host, port), timeout=2.0) as sock:
        sock.sendall(request)
        data = sock.recv(4096)
    text = data.decode("utf-8", errors="replace")
    if not text.startswith("OK ") or ok_token not in text:
        raise RuntimeError(text.strip() or "launcher rpc failed")
    return text


def guest_begin_remote(host: str, port: int) -> str:
    return launcher_rpc(host, port, b"SMROS_VM_GUEST_BEGIN 1\nend\n", "guest_reset=1")


def expect_reboot_remote(host: str, port: int) -> str:
    return launcher_rpc(
        host, port, b"SMROS_VM_EXPECT_REBOOT 1\nend\n", "expect_reboot=1"
    )


def resume_query_remote(host: str, port: int) -> str:
    return launcher_rpc(host, port, b"SMROS_VM_RESUME_QUERY 1\nend\n", "reboot_cookie=1")


def host_jobs_inflight() -> int:
    with JOBS_LOCK:
        return sum(1 for rec in JOBS.values() if rec.get("state") == "running")


def classify_launcher(status_text: str) -> str:
    """keep the daemon, drain a live host job, or replace it.

    Guest reboot never calls this. Only the host start script does, and it
    waits out `drain` before stopping the process so an accepted ut/it job
    can still be polled.
    """
    if accept_running_launcher(status_text):
        return "keep"
    fields = {
        part.split("=", 1)[0]: part.split("=", 1)[1]
        for part in status_text.split()
        if "=" in part
    }
    try:
        inflight = int(fields.get("host_jobs_inflight", "0"))
    except ValueError:
        inflight = 0
    if inflight > 0:
        return "drain"
    return "replace"


def reusable_job_locked(job: str) -> str | None:
    for token, rec in reversed(list(JOBS.items())):
        if rec.get("job") != job:
            continue
        if rec.get("state") == "running" or (
            rec.get("state") == "done" and not rec.get("acked")
        ):
            return str(token)
    return None


def prune_jobs_locked() -> None:
    done = [
        token
        for token, rec in JOBS.items()
        if rec.get("state") != "running" and rec.get("acked")
    ]
    overflow = max(0, len(JOBS) - MAX_JOB_RECORDS)
    for token in done[:overflow]:
        JOBS.pop(token, None)


def start_test_job(values: dict[str, str]) -> str:
    parse_test_job(values)
    job = values["job"]
    with JOBS_LOCK:
        prune_jobs_locked()
        token = reusable_job_locked(job)
        if token is None:
            token = next_job_token()
            JOBS[token] = {
                "job": job,
                "state": "running",
                "response": None,
                "acked": False,
            }
            persist_jobs_locked()
        else:
            return f"OK job={job} accepted=1 token={token}\n"
    thread = threading.Thread(
        target=execute_test_job,
        args=(token, job),
        name=f"smros-test-{job}-{token}",
        daemon=True,
    )
    thread.start()
    print(f"smros-vm-launcher: job={job} accepted token={token}", flush=True)
    return f"OK job={job} accepted=1 token={token}\n"


def execute_test_job(token: str, job: str) -> None:
    try:
        response = run_test_job({"job": job})
    except Exception as exc:  # Keep daemon alive; report concise cause.
        response = f"ERR {type(exc).__name__}: {exc}\n"
        print(
            f"smros-vm-launcher: job={job} token={token} {response.strip()}",
            flush=True,
        )
    with JOBS_LOCK:
        rec = JOBS.get(token)
        if rec is not None:
            rec["state"] = "done"
            rec["response"] = response
            rec["acked"] = False
            persist_jobs_locked()


def test_job_status(values: dict[str, str]) -> str:
    token = values.get("token", "")
    if not token or not token.isdigit() or len(token) > 16:
        raise ValueError("bad token")
    job = values.get("job")
    with JOBS_LOCK:
        rec = JOBS.get(token)
        if rec is None:
            raise ValueError(f"unknown token: {token}")
        if job is not None and rec.get("job") != job:
            raise ValueError("token job mismatch")
        if rec.get("state") == "running":
            return f"OK job={rec['job']} token={token} running=1\n"
        rec["acked"] = True
        persist_jobs_locked()
        return str(rec.get("response") or f"ERR job={rec['job']} status=failed\n")


def job_timeout_seconds(job: str) -> float:
    if job == "sop-coverage":
        # llvm-cov for UT and IT can outlast the generic long-job cap.
        timeout = float(os.environ.get("SMROS_SOP_COVERAGE_TIMEOUT", "21600"))
        if timeout <= 0 or timeout > 21600:
            return 21600.0
        return timeout
    if job in {"ut", "it", "posix-tool-test", "launcher-test"}:
        timeout = float(os.environ.get("SMROS_HERMES_TEST_TIMEOUT", DEFAULT_TEST_TIMEOUT_SECONDS))
        if timeout <= 0 or timeout > 1800:
            return DEFAULT_TEST_TIMEOUT_SECONDS
        return timeout
    timeout = float(os.environ.get("SMROS_HERMES_LONG_TEST_TIMEOUT", "7200"))
    if timeout <= 0 or timeout > 7200:
        return 7200.0
    return timeout


def run_test_job(values: dict[str, str]) -> str:
    cmd = parse_test_job(values)
    job = values["job"]
    if job in {"el0", "skt", "st"} and campaign_qemu_is_active():
        print(
            f"smros-vm-launcher: job={job} status=refused-nested-qemu",
            flush=True,
        )
        return f"ERR job={job} status=refused-nested-qemu\n"
    if job == "verus" and not verus_toolchain_present():
        print(
            "smros-vm-launcher: job=verus status=toolchain-missing summary=VERUS_TOOLCHAIN_MISSING",
            flush=True,
        )
        return "ERR job=verus status=toolchain-missing summary=VERUS_TOOLCHAIN_MISSING\n"
    unavailable = job_unavailable_reason(job)
    if unavailable is not None:
        print(
            f"smros-vm-launcher: job={job} status=unavailable summary={unavailable}",
            flush=True,
        )
        return f"ERR job={job} status=unavailable summary={unavailable}\n"
    test_dir = ROOT / "target" / "hermes-tests"
    test_dir.mkdir(parents=True, exist_ok=True)
    timeout = job_timeout_seconds(job)
    last_response = f"ERR job={job} status=failed\n"
    attempts = test_job_attempts()
    for attempt in range(1, attempts + 1):
        with TEST_JOB_LOCK:
            try:
                result = subprocess.run(
                    cmd,
                    cwd=str(ROOT),
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    check=False,
                    timeout=timeout,
                    stdin=subprocess.DEVNULL,
                    start_new_session=True,
                    env=test_job_environment(),
                )
            except subprocess.TimeoutExpired as exc:
                if exc.pid is not None:
                    terminate_process_group(exc.pid)
                write_test_log(
                    job, (exc.stdout or "") + (exc.stderr or ""), failed=True
                )
                last_response = f"ERR job={job} status=timeout\n"
                print(
                    f"smros-vm-launcher: job={job} status=timeout attempt={attempt}/{attempts}",
                    flush=True,
                )
                if attempt < attempts:
                    time.sleep(test_job_retry_delay_seconds())
                continue
        output = (result.stdout or "") + (result.stderr or "")
        write_test_log(job, output, failed=result.returncode != 0)
        summary = bounded_test_summary(output)
        print(
            f"smros-vm-launcher: job={job} status={result.returncode} "
            f"attempt={attempt}/{attempts} commit={COMMIT} root={ROOT} argv={cmd} "
            f"summary={summary}",
            flush=True,
        )
        if result.returncode == 0:
            return f"OK job={job} status=0 summary={summary}\n"
        identified = f"{summary}{job_identity_suffix(job)}"
        last_response = f"ERR job={job} status={result.returncode} summary={identified}\n"
        if attempt < attempts:
            time.sleep(test_job_retry_delay_seconds())
    return last_response


_KEPT_LOG_LINE = (
    re.compile(r"^git_head=[0-9a-fA-F]+$"),
    re.compile(r"^git_dirty=(?:true|false)$"),
    re.compile(r"^VERUS-SUMMARY .*$"),
)


def _last_whole_line(text: str, pattern: re.Pattern[str]) -> str | None:
    found = None
    for raw in text.splitlines():
        if pattern.fullmatch(raw):
            found = raw
    return found


def write_test_log(job: str, output: str, failed: bool = False) -> None:
    log_dir = ROOT / "target" / "hermes-tests"
    log_dir.mkdir(parents=True, exist_ok=True)
    encoded = output.encode("utf-8", errors="replace")
    if len(encoded) > MAX_TEST_LOG_BYTES:
        tail = encoded[-MAX_TEST_LOG_BYTES:]
        tail_lines = set(tail.decode("utf-8", errors="replace").splitlines())
        missing = []
        for pattern in _KEPT_LOG_LINE:
            line = _last_whole_line(output, pattern)
            if line is not None and line not in tail_lines:
                missing.append(line)
        if missing:
            prefix = ("\n".join(missing) + "\n# truncated: tail follows\n").encode("utf-8")
            budget = MAX_TEST_LOG_BYTES + 1024
            encoded = prefix + tail
            if len(encoded) > budget:
                keep = max(0, budget - len(prefix))
                encoded = prefix + tail[-keep:]
        else:
            encoded = tail
    (log_dir / f"{job}.log").write_bytes(encoded)
    if failed:
        (log_dir / f"{job}.fail.log").write_bytes(encoded)


def bounded_test_summary(output: str) -> str:
    for line in output.splitlines():
        stripped = line.strip()
        if stripped.startswith("SOP-COVERAGE ut="):
            return _ascii_summary(stripped)
    for line in output.splitlines():
        stripped = line.strip()
        if stripped.startswith("VERUS-SUMMARY "):
            return _ascii_summary(stripped)
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    preferred = []
    usable = []
    for line in lines:
        lowered = line.lower()
        if "leaving directory" in lowered or "entering directory" in lowered:
            continue
        usable.append(line)
        if (
            "panicked at" in line
            or line.startswith("---- ")
            or line.startswith("failures:")
            or "FAILED" in line
            or line.startswith("error:")
            or "assertion" in lowered
        ):
            preferred.append(line)
    summary = preferred[-1] if preferred else (usable[-1] if usable else "no-output")
    return _ascii_summary(summary)


def _ascii_summary(summary: str) -> str:
    safe_chars = []
    for char in summary:
        if char.isascii() and char.isprintable() and not char.isspace():
            safe_chars.append(char)
        else:
            safe_chars.append("_")
    safe = "".join(safe_chars)
    return safe[:160] or "no-output"


def job_identity_suffix(job: str) -> str:
    return (
        f"@fingerprint={FINGERPRINT}"
        f"@commit={wire_token(COMMIT)}"
        f"@root={wire_token(str(ROOT))}"
        f"@argv={argv_token(job)}"
    )


def sync_trace(values: dict[str, str]) -> str:
    path = values.get("path", "")
    if path != "/shared/trace.pftrace":
        raise ValueError(f"unsupported trace path: {path}")
    disk = Path(os.environ.get("FXFS_DISK", "smros-fxfs.img"))
    if not disk.is_absolute():
        disk = ROOT / disk
    if not disk.exists():
        raise FileNotFoundError(str(disk))
    cmd = [sys.executable, "scripts/sync-host-shared.py", str(disk), "host_shared"]
    result = subprocess.run(cmd, cwd=str(ROOT), capture_output=True, text=True, check=False)
    if result.stdout.strip():
        print("smros-vm-launcher: " + result.stdout.strip(), flush=True)
    if result.stderr.strip():
        print("smros-vm-launcher: " + result.stderr.strip(), flush=True)
    if result.returncode != 0:
        raise RuntimeError(f"sync-host-shared exited {result.returncode}")
    target = ROOT / "host_shared" / "trace.pftrace"
    if not target.exists():
        raise FileNotFoundError(str(target))
    return f"OK synced=1 path=host_shared/trace.pftrace bytes={target.stat().st_size}\n"


ACTIVE_QEMU_LOCK = ROOT / "target" / "hermes-sop" / "active-qemu.lock"


def campaign_qemu_is_active() -> bool:
    return ACTIVE_QEMU_LOCK.is_file()


def qemu_environment() -> dict[str, str]:
    keep = {
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "LC_ALL",
        "TERM",
    }
    drop_prefixes = ("LD_", "SNAP", "GTK_", "GDK_", "QT_")
    guard = str(ROOT / "scripts" / "qemu-guard")
    env: dict[str, str] = {
        "PATH": guard + ":/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
        "SMROS_HERMES_LOCK": str(ACTIVE_QEMU_LOCK.resolve()),
        "SMROS_QEMU_REAL": "/usr/bin/qemu-system-aarch64",
    }
    for key in keep:
        value = os.environ.get(key)
        if value:
            env[key] = value
    for key in list(env):
        if key.startswith(drop_prefixes):
            env.pop(key, None)
    return env


def vm_log_path(name: str) -> Path:
    log_dir = ROOT / "target" / "vm-launcher"
    log_dir.mkdir(parents=True, exist_ok=True)
    safe = "".join(ch if ch.isalnum() or ch in ("-", "_", ".") else "_" for ch in name)
    if not safe:
        safe = "vm"
    return log_dir / f"{safe}.log"


def launch_stable_seconds() -> float:
    return env_float("SMROS_VM_LAUNCH_STABLE_SECONDS", DEFAULT_LAUNCH_STABLE_SECONDS)


def launch_attempts() -> int:
    raw = os.environ.get("SMROS_VM_LAUNCH_ATTEMPTS")
    if raw is None:
        return DEFAULT_LAUNCH_ATTEMPTS
    try:
        value = int(raw)
    except ValueError:
        return DEFAULT_LAUNCH_ATTEMPTS
    if value < 1:
        return 1
    if value > 5:
        return 5
    return value


def launch_retry_delay_seconds() -> float:
    return env_float(
        "SMROS_VM_LAUNCH_RETRY_DELAY_SECONDS",
        DEFAULT_LAUNCH_RETRY_DELAY_SECONDS,
    )


def linux_boot_seconds() -> float:
    return env_float(
        "SMROS_VM_LINUX_BOOT_SECONDS",
        DEFAULT_LINUX_BOOT_SECONDS,
        maximum=120.0,
    )


def terminate_timeout_seconds() -> float:
    return env_float("SMROS_VM_TERMINATE_TIMEOUT_SECONDS", DEFAULT_TERMINATE_TIMEOUT_SECONDS)


def env_float(name: str, default: float, maximum: float = 30.0) -> float:
    raw = os.environ.get(name)
    if raw is None:
        return default
    try:
        value = float(raw)
    except ValueError:
        return default
    if value < 0.1:
        return 0.1
    if value > maximum:
        return maximum
    return value


def serial_log_path(name: str) -> Path:
    return vm_log_path(name).with_suffix(".serial")


def qemu_serial_args(name: str, serial: str) -> list[str]:
    if serial == "vc" or serial.startswith("vc:"):
        path = serial_log_path(name)
        chardev = f"vc,id=smros-serial,logfile={path},logappend=on"
        if serial.startswith("vc:") and "x" in serial:
            geom = serial.split(":", 1)[1]
            width, _, height = geom.partition("x")
            if width.isdigit() and height.isdigit():
                chardev = (
                    f"vc,id=smros-serial,width={width},height={height},"
                    f"logfile={path},logappend=on"
                )
        return ["-chardev", chardev, "-serial", "chardev:smros-serial"]
    return ["-serial", serial]


def linux_boot_seen_text(text: str) -> bool:
    return any(marker in text for marker in LINUX_BOOT_MARKERS)


def linux_boot_seen(path: Path) -> bool:
    try:
        data = path.read_bytes()
    except OSError:
        return False
    return linux_boot_seen_text(data.decode("utf-8", errors="replace"))


def wait_for_linux_boot(values: dict[str, str]) -> str:
    name = values.get("name", "")
    if not name:
        raise ValueError("missing name")
    serial_path = serial_log_path(name)
    with LOCK:
        proc = PROCS.get(name)
    if not qemu_is_running(name, proc):
        if linux_boot_seen(serial_path):
            print(f"smros-vm-launcher: linux boot OK {name}", flush=True)
            return "OK boot=1 marker=initramfs\n"
        print(f"smros-vm-launcher: linux boot skipped, qemu not running {name}", flush=True)
        return "OK boot=0 timed_out=1\n"
    deadline = time.monotonic() + linux_boot_seconds()
    while time.monotonic() < deadline:
        if not qemu_is_running(name, proc):
            raise RuntimeError(
                f"qemu exited before linux boot status={None if proc is None else proc.returncode} "
                f"serial={serial_path.name} tail={log_tail(serial_path)}"
            )
        if linux_boot_seen(serial_path):
            print(f"smros-vm-launcher: linux boot OK {name}", flush=True)
            return "OK boot=1 marker=initramfs\n"
        time.sleep(0.1)
    if linux_boot_seen(serial_path):
        print(f"smros-vm-launcher: linux boot OK {name}", flush=True)
        return "OK boot=1 marker=initramfs\n"
    print(f"smros-vm-launcher: linux boot timed out {name}", flush=True)
    return "OK boot=0 timed_out=1\n"


def wait_for_stable_launch(name: str, proc: subprocess.Popen[bytes], log_path: Path) -> None:
    deadline = time.monotonic() + launch_stable_seconds()
    while time.monotonic() < deadline:
        return_code = proc.poll()
        if return_code is not None:
            running = qemu_pids_by_name(name)
            if running:
                print(
                    f"smros-vm-launcher: adopted still-running {name} pids={running} after parent status={return_code}",
                    flush=True,
                )
                return
            with LOCK:
                if PROCS.get(name) is proc:
                    PROCS.pop(name, None)
            raise RuntimeError(
                f"qemu exited during startup status={return_code} "
                f"log={log_path.relative_to(ROOT)} tail={log_tail(log_path)}"
            )
        time.sleep(0.1)


def log_tail(path: Path, limit: int = 600) -> str:
    try:
        data = path.read_bytes()[-limit:]
    except OSError:
        return "<unavailable>"
    text = data.decode("utf-8", errors="replace").replace("\n", " | ")
    return text.strip() or "<empty>"


def terminate_process(proc: subprocess.Popen[bytes]) -> None:
    terminate_process_group(proc.pid)
    deadline = time.monotonic() + terminate_timeout_seconds()
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            return
        time.sleep(0.05)
    try:
        os.killpg(proc.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    try:
        proc.wait(timeout=1.0)
    except subprocess.TimeoutExpired:
        pass


def terminate_process_group(pid: int | None) -> None:
    if pid is None or pid <= 0:
        return
    try:
        os.killpg(pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    wait_pid_exit(pid, terminate_timeout_seconds())


def qemu_is_running(name: str, proc: subprocess.Popen[bytes] | None) -> bool:
    if proc is not None and proc.poll() is None:
        return True
    return bool(qemu_pids_by_name(name))


def qemu_pids_by_name(name: str) -> list[int]:
    if not name:
        return []
    expected = f"SMROS-{name}"
    found: list[int] = []
    proc_root = Path("/proc")
    for entry in proc_root.iterdir():
        if not entry.name.isdecimal():
            continue
        try:
            raw = (entry / "cmdline").read_bytes()
        except OSError:
            continue
        if not raw:
            continue
        args = [part.decode("utf-8", errors="replace") for part in raw.split(b"\0") if part]
        if not args or Path(args[0]).name != "qemu-system-aarch64":
            continue
        if qemu_args_match_name(args, expected):
            found.append(int(entry.name))
    return found


def terminate_qemu_by_name(name: str) -> list[int]:
    killed: list[int] = []
    for pid in qemu_pids_by_name(name):
        try:
            os.kill(pid, signal.SIGTERM)
            wait_pid_exit(pid, terminate_timeout_seconds())
            killed.append(pid)
        except ProcessLookupError:
            continue
    return killed


def wait_pid_exit(pid: int, timeout_seconds: float) -> None:
    deadline = time.monotonic() + timeout_seconds
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.05)
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        return


def qemu_args_match_name(args: list[str], expected: str) -> bool:
    for index, arg in enumerate(args):
        if arg == "-name" and index + 1 < len(args):
            name_arg = args[index + 1]
            return name_arg == expected or name_arg.startswith(expected + ",")
    return False


class Handler(socketserver.BaseRequestHandler):
    def handle(self) -> None:
        try:
            self.request.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
        except OSError:
            pass
        data = b""
        while b"\nend\n" not in data and len(data) < MAX_REQUEST:
            chunk = self.request.recv(MAX_REQUEST - len(data))
            if not chunk:
                break
            data += chunk
        try:
            header, values = parse_request(data)
            if header == "SMROS_VM_LAUNCH 1":
                action = "launch"
            elif header == "SMROS_VM_STOP 1":
                action = "stop"
            elif header == "SMROS_VM_WAIT_BOOT 1":
                action = "wait-boot"
            elif header == "SMROS_TRACE_SYNC 1":
                action = "trace-sync"
            elif header == "SMROS_TEST_RUN 1":
                action = "test-run"
            elif header == "SMROS_TEST_STATUS 1":
                action = "test-status"
            elif header == "SMROS_VM_GUEST_BEGIN 1":
                action = "guest-begin"
            elif header == "SMROS_VM_EXPECT_REBOOT 1":
                action = "expect-reboot"
            elif header == "SMROS_VM_RESUME_QUERY 1":
                action = "resume-query"
            else:
                action = "ping"
            print(
                f"smros-vm-launcher: {action} request from {self.client_address[0]}:{self.client_address[1]} name={values.get('name', '')}",
                flush=True,
            )
            if header == "SMROS_VM_LAUNCH 1":
                response = launch_qemu(values)
            elif header == "SMROS_VM_STOP 1":
                response = stop_qemu(values)
            elif header == "SMROS_VM_WAIT_BOOT 1":
                response = wait_for_linux_boot(values)
            elif header == "SMROS_TRACE_SYNC 1":
                response = sync_trace(values)
            elif header == "SMROS_TEST_RUN 1":
                response = start_test_job(values)
            elif header == "SMROS_TEST_STATUS 1":
                response = test_job_status(values)
            elif header == "SMROS_VM_GUEST_BEGIN 1":
                response = begin_guest_session()
            elif header == "SMROS_VM_EXPECT_REBOOT 1":
                response = mark_expect_guest_reboot()
            elif header == "SMROS_VM_RESUME_QUERY 1":
                response = consume_guest_resume()
            else:
                response = launcher_status()
        except Exception as exc:  # Keep daemon alive; report concise cause.
            response = f"ERR {type(exc).__name__}: {exc}\n"
            print(f"smros-vm-launcher: {response.strip()}", flush=True)
        self.request.sendall(response.encode("utf-8"))


class LauncherServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True

    def server_bind(self) -> None:
        self.socket.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
        super().server_bind()


def probe_launcher_action(host: str, port: int) -> str:
    request = b"SMROS_VM_PING 1\nname=__smros_probe__\nend\n"
    try:
        with socket.create_connection((host, port), timeout=0.2) as sock:
            sock.sendall(request)
            data = sock.recv(4096)
    except OSError:
        return "down"
    return classify_launcher(data.decode("utf-8", errors="replace"))


def main() -> int:
    parser = argparse.ArgumentParser(description="SMROS host VM launcher")
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=DEFAULT_PORT)
    parser.add_argument(
        "--write-campaign-preamble",
        type=Path,
        help="Write qemu_argv and the single-CPU note to this serial log, then exit",
    )
    parser.add_argument(
        "--action",
        nargs=2,
        metavar=("HOST", "PORT"),
        help="Print keep, drain, replace, or down for the launcher on HOST:PORT",
    )
    parser.add_argument(
        "--guest-begin",
        nargs=2,
        metavar=("HOST", "PORT"),
        help="Bump the guest session and clear leftover Hermes host-job state",
    )
    parser.add_argument(
        "--expect-reboot",
        nargs=2,
        metavar=("HOST", "PORT"),
        help="Mark an in-guest Hermes reboot so leftover make-run boots do not resume",
    )
    parser.add_argument(
        "--resume-query",
        nargs=2,
        metavar=("HOST", "PORT"),
        help="Consume the in-guest reboot cookie and report whether resume is allowed",
    )
    args, preamble_argv = parser.parse_known_args()
    if args.write_campaign_preamble is not None:
        argv = preamble_argv[1:] if preamble_argv[:1] == ["--"] else preamble_argv
        if not argv:
            print("usage: smros-vm-launcher.py --write-campaign-preamble LOG -- QEMU ARG...", file=sys.stderr)
            return 2
        write_campaign_preamble(args.write_campaign_preamble, argv)
        return 0
    if args.action:
        print(probe_launcher_action(args.action[0], int(args.action[1])), flush=True)
        return 0
    if args.guest_begin:
        try:
            print(
                guest_begin_remote(args.guest_begin[0], int(args.guest_begin[1])).strip(),
                flush=True,
            )
        except (OSError, RuntimeError, ValueError) as exc:
            print(f"smros-vm-launcher: guest-begin failed: {exc}", file=sys.stderr)
            return 1
        return 0
    if args.expect_reboot:
        try:
            print(
                expect_reboot_remote(
                    args.expect_reboot[0], int(args.expect_reboot[1])
                ).strip(),
                flush=True,
            )
        except (OSError, RuntimeError, ValueError) as exc:
            print(f"smros-vm-launcher: expect-reboot failed: {exc}", file=sys.stderr)
            return 1
        return 0
    if args.resume_query:
        try:
            print(
                resume_query_remote(
                    args.resume_query[0], int(args.resume_query[1])
                ).strip(),
                flush=True,
            )
        except (OSError, RuntimeError, ValueError) as exc:
            print(f"smros-vm-launcher: resume-query failed: {exc}", file=sys.stderr)
            return 1
        return 0

    load_jobs()
    with LauncherServer((args.host, args.port), Handler) as server:
        print(
            f"smros-vm-launcher: listening on {args.host}:{args.port} "
            f"version={LAUNCHER_VERSION} commit={COMMIT} fingerprint={FINGERPRINT} root={ROOT}",
            flush=True,
        )
        print(
            "smros-vm-launcher: argv_ut=" + " ".join(host_make_command("ut")),
            flush=True,
        )
        print(
            "smros-vm-launcher: argv_it=" + " ".join(host_make_command("it")),
            flush=True,
        )
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            print("\nsmros-vm-launcher: stopped", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())

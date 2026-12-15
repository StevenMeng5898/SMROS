#!/usr/bin/env python3
"""Offline tests for the PTY recorder, replay, bundle, and bounded loop."""

from __future__ import annotations

import importlib.util
import json
import os
import shutil
import signal
import subprocess
import tempfile
import textwrap
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# A fresh worktree has no target/. Tests must not depend on a previous build.
(ROOT / "target").mkdir(parents=True, exist_ok=True)
os.environ.setdefault("SMROS_GATE_LOCK", "/tmp/smros-pty-test.lock")
os.environ.setdefault("PYTHONDONTWRITEBYTECODE", "1")
import sys

sys.path.insert(0, str(ROOT / "scripts"))
import ptyloop_common as common  # noqa: E402


def run(args: list[str], env: dict | None = None, timeout: float = 30) -> subprocess.CompletedProcess[str]:
    merged = os.environ.copy()
    merged["PYTHONDONTWRITEBYTECODE"] = "1"
    merged.setdefault("SMROS_GATE_LOCK", "/tmp/smros-pty-test.lock")
    if env:
        merged.update(env)
    return subprocess.run(
        args,
        cwd=ROOT,
        env=merged,
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def replay(args: list[str], env: dict | None = None, timeout: float = 30) -> subprocess.CompletedProcess[str]:
    cmd = [
        sys.executable,
        str(ROOT / "scripts" / "smros-shell-replay.py"),
        "--quiet-ms",
        "0",
        "--char-delay-ms",
        "0",
        "--lock-wait",
        "5",
        *args,
    ]
    return run(cmd, env=env, timeout=timeout)


class LineTests(unittest.TestCase):
    def test_backspace_history_edit_and_tab_keep_real_commands(self):
        serial = "smros:/> pwd\nsmros:/> \rsmros:/> pwd\x08\x08wd\n"
        self.assertEqual(common.extract_commands(serial), ["pwd", "pwd"])
        redraw = "smros:/> \rsmros:/> pwd\n"
        self.assertEqual(common.extract_commands(redraw), ["pwd"])
        self.assertEqual(common.extract_commands("smros:/> ec\tho\n"), ["echo"])
        emu = common.LineEmu()
        emu.feed(b"abcd\x1b[D\x1b[K")
        self.assertEqual(emu.text(), "abc")

    def test_prompt_matches_cwd_only_at_end(self):
        self.assertIsNotNone(common.PROMPT_RE.search("smros:/pty1> "))
        self.assertIsNone(common.PROMPT_RE.search("smros:/pty1> next"))
        self.assertIsNone(common.PROMPT_RE.search("saw smros:/> in a log line\n"))

    def test_crlf_becomes_lf_and_preamble_is_first(self):
        text = common.make_serial_log(b"git_head=abc\r\nPASS\rkeep", "utc=now\n")
        self.assertTrue(text.startswith("utc=now\n"))
        self.assertNotIn("\r", text)
        self.assertIn("PASSkeep", text)

    def test_signature_ignores_seed_iteration_address_and_timestamp(self):
        left = common.signature("hang", "op=echo [12:00:01] iteration 12/10000 seed=9 0xdead")
        right = common.signature("hang", "op=echo [99:99:99] iteration 4000/10000 seed=1 0xbeef")
        self.assertEqual(left, right)
        moved = common.signature("panic", "src/a.rs:10")
        other = common.signature("panic", "src/b.rs:20")
        self.assertNotEqual(moved, other)

    def test_case_lines_fit_in_the_shell_buffer(self):
        for path in (ROOT / "tests" / "pty" / "cases").glob("*.json"):
            case = common.load_case(str(path))
            self.assertLessEqual(len(case["steps"]), 20)
            for step in case["steps"]:
                self.assertLessEqual(len(step["send"].encode()), 255)


class PtyTests(unittest.TestCase):
    def test_char_delay_and_prompt_outcomes(self):
        raw = ROOT / "target" / "pty-test-raw"
        raw.parent.mkdir(parents=True, exist_ok=True)
        child = common.PtyChild([sys.executable, "-c", "import time; time.sleep(2)"], os.environ.copy(), str(ROOT), str(raw))
        try:
            started = time.monotonic()
            child.send("abcd", 0.05)
            self.assertGreaterEqual(time.monotonic() - started, 0.12)
        finally:
            child.kill()
        outcomes = {
            "prompt": "import os,time\nos.write(1, b'SMROS Shell v0\\nsmros:/> ')\ntime.sleep(1)\n",
            "fatal": "import time\nos.write(1, b'KERNEL PANIC\\n')\ntime.sleep(1)\n" if False else "import os,time\nos.write(1, b'KERNEL PANIC\\n')\ntime.sleep(1)\n",
            "soft": "import os,time\nos.write(1, b'usage: hermes test-all x\\n')\ntime.sleep(1)\n",
            "eof": "import os\nos.write(1, b'bye\\n')\n",
            "timeout": "import time\ntime.sleep(2)\n",
        }
        # fix fatal snippet (the if False branch is noise)
        outcomes["fatal"] = "import os,time\nos.write(1, b'KERNEL PANIC\\n')\ntime.sleep(1)\n"
        expected = {"prompt": "prompt", "fatal": "fatal", "soft": "soft", "eof": "eof", "timeout": "timeout"}
        for name, code in outcomes.items():
            path = ROOT / "target" / f"pty-outcome-{name}"
            child = common.PtyChild([sys.executable, "-c", code], os.environ.copy(), str(ROOT), str(path))
            try:
                got = child.wait_prompt(0.6, quiet_s=0.0)
            finally:
                child.kill()
            self.assertEqual(got, expected[name], name)

    def test_kill_does_not_signal_an_unrelated_process(self):
        sleeper = subprocess.Popen(["sleep", "30"])
        raw = ROOT / "target" / "pty-kill-raw"
        child = common.PtyChild([sys.executable, "-c", "import time; time.sleep(30)"], os.environ.copy(), "/", str(raw))
        try:
            child.kill()
            time.sleep(0.2)
            self.assertIsNone(sleeper.poll())
        finally:
            sleeper.kill()
            sleeper.wait(timeout=5)

    def test_lock_fd_is_not_inherited_by_a_grandchild(self):
        lock_path = "/tmp/smros-pty-inherit.lock"
        os.environ["SMROS_GATE_LOCK"] = lock_path
        try:
            lock = common.gate_lock(2, "inherit")
            raw = ROOT / "target" / "pty-inherit-raw"
            child = common.PtyChild(
                ["bash", "-c", "exec -a smros-pty-leak-sleep sleep 30 & disown; sleep 0.3"],
                os.environ.copy(),
                "/",
                str(raw),
            )
            deadline = time.monotonic() + 5
            while child.poll() is None and time.monotonic() < deadline:
                child.read_some(0.1)
            lock.release()
            probe = subprocess.run(["flock", "-o", "-n", lock_path, "true"], check=False)
            self.assertEqual(probe.returncode, 0)
        finally:
            subprocess.run(["pkill", "-f", "smros-pty-leak-sleep"], check=False)
            os.environ["SMROS_GATE_LOCK"] = "/tmp/smros-pty-test.lock"


class ReplayTests(unittest.TestCase):
    def _case(self, name: str, steps: list[dict]) -> str:
        path = ROOT / "target" / f"{name}.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            json.dumps({"schema": 1, "name": name, "tier": "fast", "smp": 1, "steps": steps}),
            encoding="utf-8",
        )
        return str(path)

    def test_fake_suite_and_modes(self):
        basic = replay(
            ["--case", "basic-state", "--run-cmd", "python3 tests/pty/fake_smros.py", "--grade", "off"]
        )
        self.assertEqual(basic.returncode, 0, basic.stderr + basic.stdout)
        fast = replay(["--suite", "fast", "--run-cmd", "python3 tests/pty/fake_smros.py", "--grade", "off"])
        self.assertEqual(fast.returncode, 0, fast.stderr + fast.stdout)
        modes = [
            ("pass", 0, None),
            ("fail-at-iter", 1, "bundle"),
            ("panic", 1, None),
            ("hang", 4, None),
            ("reboot-resume", 0, "restarts"),
            ("resume-dropped", 1, None),
            ("usage", 1, None),
        ]
        for mode, code, marker in modes:
            steps = [{"send": "hermes test-all smoke", "wait": {"until": "Hermes test-all result:", "then_prompt": True}}]
            if mode == "usage":
                steps = [{"send": "hermes test-all bogus=1"}]
            if mode == "hang":
                steps = [{"send": "hermes test-all smoke", "stall_s": 2}]
            path = self._case(f"mode-{mode}", steps)
            env = {"FAKE_MODE": mode, "SMROS_PTY_RESUME_WAIT": "0.6"}
            result = replay(
                ["--case", path, "--run-cmd", "python3 tests/pty/fake_smros.py", "--grade", "off", "--stall-secs", "2" if mode == "hang" else "30"],
                env=env,
                timeout=20,
            )
            self.assertEqual(result.returncode, code, f"{mode}\n{result.stdout}\n{result.stderr}")
            signatures = sorted((ROOT / "target" / "pty-runs").glob(f"*-mode-{mode}/signature.txt"))
            self.assertTrue(signatures, mode)
            if marker == "bundle":
                self.assertTrue(list((ROOT / "target" / "pty-runs").glob("*/bundle/summary.md")))
            if marker == "restarts":
                runs = sorted((ROOT / "target" / "pty-runs").glob(f"*-mode-{mode}/results.json"))
                self.assertTrue(runs)
                payload = json.loads(runs[-1].read_text(encoding="utf-8"))
                self.assertEqual(payload["restarts"], 1)
                self.assertEqual(payload["verdict"], "PASS")
        allowed = self._case(
            "allow-soft",
            [{"send": "hermes test-all bogus=1", "allow_soft": ["usage:"], "expect": ["^usage: hermes test-all"]}],
        )
        allowed_run = replay(
            ["--case", allowed, "--run-cmd", "python3 tests/pty/fake_smros.py", "--grade", "off"],
            env={"FAKE_MODE": "usage"},
        )
        self.assertEqual(allowed_run.returncode, 0, allowed_run.stdout + allowed_run.stderr)

    def test_make_run_argv_passes_fxfs_disk_and_qemu_smp(self):
        run_dir = ROOT / "target" / "argv-check-run"
        result = run(
            [
                sys.executable,
                str(ROOT / "scripts" / "smros-shell-replay.py"),
                "--case",
                "basic-state",
                "--smp",
                "4",
                "--out",
                str(run_dir),
                "--print-argv",
            ]
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        disk = run_dir / "fxfs.img"
        self.assertIn(f"FXFS_DISK={disk}", result.stdout)
        self.assertIn("QEMU_SMP=4", result.stdout)
        self.assertNotIn("Starting QEMU", result.stdout + result.stderr)
        self.assertFalse((run_dir / "transcript.raw").exists())
        capped = run(
            [
                sys.executable,
                "-c",
                "import importlib.util; from pathlib import Path; "
                "p=Path('scripts/smros-shell-replay.py'); "
                "s=importlib.util.spec_from_file_location('replay_mod', p); "
                "m=importlib.util.module_from_spec(s); s.loader.exec_module(m); "
                "long=m.parse_args(['--case','basic-state','--lock-wait','1800']); "
                "default=m.parse_args(['--case','basic-state']); "
                "assert long['lock_wait']<=60, long; assert default['lock_wait']<=60, default; "
                "print(default['lock_wait'])",
            ]
        )
        self.assertEqual(capped.returncode, 0, capped.stdout + capped.stderr)
        self.assertLessEqual(float(capped.stdout.strip()), 60.0)
        self.assertEqual(common.clamp_lock_wait(1800), 60.0)
        record = (ROOT / "scripts" / "smros-shell-record.py").read_text(encoding="utf-8")
        replay_src = (ROOT / "scripts" / "smros-shell-replay.py").read_text(encoding="utf-8")
        self.assertNotIn("1800", record)
        self.assertNotIn("1800", replay_src)

    def test_campaign_wall_clock_is_not_the_stall_threshold(self):
        self.assertEqual(common.campaign_timeout_for(2, 10), 9180)
        self.assertEqual(common.campaign_timeout_for(4, 10), 8040)
        self.assertEqual(common.campaign_timeout_for(8, 300), 62100)
        self.assertEqual(common.stall_timeout_for(2), 600)
        self.assertEqual(common.stall_timeout_for(4), 600)
        self.assertNotEqual(common.campaign_timeout_for(2, 10), common.stall_timeout_for(2))
        self.assertIsNone(common.campaign_timeout_for(3, 10))
        self.assertIsNone(common.campaign_timeout_for(2, 0))
        spec = importlib.util.spec_from_file_location(
            "replay_limits", ROOT / "scripts" / "smros-shell-replay.py"
        )
        self.assertIsNotNone(spec)
        assert spec is not None and spec.loader is not None
        replay_mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(replay_mod)
        opts = replay_mod.parse_args(["--case", "hermes-smoke-smp2"])
        step = {
            "send": "hermes test-all smoke",
            "wait": {"until": "^Hermes test-all result: (PASS|FAIL)$", "then_prompt": True},
            "stall_s": "profile",
        }
        stall, wall = replay_mod.step_limits(step, 2, opts)
        self.assertEqual(stall, 600.0)
        self.assertEqual(wall, 9180.0)
        stall4, wall4 = replay_mod.step_limits(step, 4, opts)
        self.assertEqual(stall4, 600.0)
        self.assertEqual(wall4, 8040.0)
        short = dict(step, timeout=2)
        stall_s, wall_s = replay_mod.step_limits(short, 2, opts)
        self.assertEqual(stall_s, 600.0)
        self.assertEqual(wall_s, 2.0)
        same = dict(step, timeout=600)
        stall_e, wall_e = replay_mod.step_limits(same, 2, opts)
        self.assertEqual(stall_e, 600.0)
        self.assertEqual(wall_e, 9180.0)
        self.assertEqual(common.failure_key("timeout", "still printing"), "timeout")
        self.assertNotEqual(
            common.signature("timeout", "timeout"),
            common.signature("hang", "op+phase"),
        )

    def test_wall_clock_is_not_reported_as_stall_hang(self):
        path = self._case(
            "wall-clock",
            [
                {
                    "send": "hermes test-all smoke",
                    "wait": {"until": "^Hermes test-all result: (PASS|FAIL)$", "then_prompt": True},
                    "timeout": 1.5,
                    "stall_s": 8,
                }
            ],
        )
        result = replay(
            [
                "--case",
                path,
                "--run-cmd",
                "python3 tests/pty/fake_smros.py",
                "--grade",
                "off",
                "--smp",
                "2",
            ],
            env={"FAKE_MODE": "dribble", "FAKE_DRIBBLE_S": "20"},
            timeout=25,
        )
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        self.assertIn("kind=timeout", result.stdout)
        self.assertNotIn("kind=hang", result.stdout)
        runs = sorted((ROOT / "target" / "pty-runs").glob("*-wall-clock/results.json"))
        self.assertTrue(runs)
        payload = json.loads(runs[-1].read_text(encoding="utf-8"))
        self.assertEqual(payload["kind"], "timeout")
        self.assertEqual(payload["verdict"], "FAIL")

    def test_silence_is_still_a_stall_hang(self):
        path = self._case(
            "stall-hang",
            [
                {
                    "send": "hermes test-all smoke",
                    "wait": {"until": "^Hermes test-all result: (PASS|FAIL)$", "then_prompt": True},
                    "stall_s": 1.5,
                }
            ],
        )
        result = replay(
            [
                "--case",
                path,
                "--run-cmd",
                "python3 tests/pty/fake_smros.py",
                "--grade",
                "off",
                "--smp",
                "2",
            ],
            env={"FAKE_MODE": "hang"},
            timeout=25,
        )
        self.assertEqual(result.returncode, 4, result.stdout + result.stderr)
        self.assertIn("kind=hang", result.stdout)
        self.assertNotIn("kind=timeout", result.stdout)
        runs = sorted((ROOT / "target" / "pty-runs").glob("*-stall-hang/results.json"))
        self.assertTrue(runs)
        payload = json.loads(runs[-1].read_text(encoding="utf-8"))
        self.assertEqual(payload["kind"], "hang")

    def test_lock_wait_does_not_kill_a_holder_while_qemu_is_up(self):
        lock_path = "/tmp/smros-pty-held.lock"
        holder = subprocess.Popen(
            [sys.executable, "-c", "import fcntl,os,sys,time; fd=os.open(sys.argv[1], os.O_CREAT|os.O_RDWR, 0o644); fcntl.flock(fd, fcntl.LOCK_EX); time.sleep(30)", lock_path]
        )
        qemu = subprocess.Popen(["bash", "-c", "exec -a qemu-system-aarch64 sleep 30"])
        try:
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                probe = subprocess.run(["flock", "-o", "-n", lock_path, "true"], check=False)
                if probe.returncode != 0:
                    break
                time.sleep(0.05)
            result = replay(
                ["--case", "basic-state", "--run-cmd", "python3 tests/pty/fake_smros.py", "--lock-wait", "1", "--grade", "off"],
                env={"SMROS_GATE_LOCK": lock_path},
                timeout=10,
            )
            self.assertEqual(result.returncode, 75, result.stdout + result.stderr)
            self.assertIn("qemu-system is running", result.stdout + result.stderr)
            self.assertIsNone(holder.poll())
            self.assertIsNone(qemu.poll())
        finally:
            holder.kill()
            qemu.kill()
            holder.wait(timeout=5)
            qemu.wait(timeout=5)

    def test_held_env_does_not_take_the_lock(self):
        lock_path = "/tmp/smros-pty-held-env.lock"
        holder = subprocess.Popen(
            [sys.executable, "-c", "import fcntl,os,sys,time; fd=os.open(sys.argv[1], os.O_CREAT|os.O_RDWR, 0o644); fcntl.flock(fd, fcntl.LOCK_EX); time.sleep(30)", lock_path]
        )
        try:
            time.sleep(0.2)
            result = replay(
                ["--case", "basic-state", "--run-cmd", "python3 tests/pty/fake_smros.py", "--grade", "off"],
                env={"SMROS_GATE_LOCK": lock_path, "SMROS_GATE_LOCK_HELD": "1"},
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIsNone(holder.poll())
        finally:
            holder.kill()
            holder.wait(timeout=5)

    def test_reap_kills_only_an_idle_launcher(self):
        lock_path = "/tmp/smros-pty-reap.lock"
        previous = os.environ.get("SMROS_GATE_LOCK")
        os.environ["SMROS_GATE_LOCK"] = lock_path
        code = "import fcntl,os,sys,time; fd=os.open(sys.argv[1], os.O_CREAT|os.O_RDWR, 0o644); fcntl.flock(fd, fcntl.LOCK_EX); time.sleep(60)"
        holder = subprocess.Popen([sys.executable, "-c", code, lock_path, "smros-vm-launcher"])
        other = subprocess.Popen(["sleep", "30"])
        try:
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if subprocess.run(["flock", "-o", "-n", lock_path, "true"], check=False).returncode != 0:
                    break
                time.sleep(0.05)
            # A neighbor's real QEMU must not make this offline case red.
            # The sibling test still runs a fake qemu-system and checks we do not kill.
            original = common.qemu_running
            common.qemu_running = lambda: False
            try:
                self.assertTrue(common.reap_stale_gate_lock())
            finally:
                common.qemu_running = original
            deadline = time.monotonic() + 3
            while holder.poll() is None and time.monotonic() < deadline:
                time.sleep(0.05)
            self.assertIsNotNone(holder.poll())
            self.assertIsNone(other.poll())
            lock = common.gate_lock(2, "after-reap")
            lock.release()
        finally:
            if holder.poll() is None:
                holder.kill()
            other.kill()
            holder.wait(timeout=5)
            other.wait(timeout=5)
            if previous:
                os.environ["SMROS_GATE_LOCK"] = previous

    def test_reap_does_not_kill_when_qemu_is_running(self):
        lock_path = "/tmp/smros-pty-reap-qemu.lock"
        previous = os.environ.get("SMROS_GATE_LOCK")
        os.environ["SMROS_GATE_LOCK"] = lock_path
        code = "import fcntl,os,sys,time; fd=os.open(sys.argv[1], os.O_CREAT|os.O_RDWR, 0o644); fcntl.flock(fd, fcntl.LOCK_EX); time.sleep(60)"
        holder = subprocess.Popen([sys.executable, "-c", code, lock_path, "smros-vm-launcher"])
        qemu = subprocess.Popen(["bash", "-c", "exec -a qemu-system-aarch64 sleep 30"])
        try:
            time.sleep(0.3)
            self.assertFalse(common.reap_stale_gate_lock())
            self.assertIsNone(holder.poll())
        finally:
            holder.kill()
            qemu.kill()
            holder.wait(timeout=5)
            qemu.wait(timeout=5)
            if previous:
                os.environ["SMROS_GATE_LOCK"] = previous


class RecordTests(unittest.TestCase):
    def test_record_exports_a_case_that_replays_green(self):
        import pty
        import select
        import termios

        out = ROOT / "target" / "shell-sessions" / "unit-record"
        if out.exists():
            subprocess.run(["rm", "-rf", str(out)], check=False)
        master, slave = pty.openpty()
        before = termios.tcgetattr(slave)
        proc = subprocess.Popen(
            [
                sys.executable,
                str(ROOT / "scripts" / "smros-shell-record.py"),
                "--run-cmd",
                "python3 tests/pty/fake_smros.py",
                "--no-lock",
                "--grade",
                "off",
                "--out",
                str(out),
            ],
            stdin=slave,
            stdout=slave,
            stderr=subprocess.PIPE,
            cwd=ROOT,
        )

        def pump(seconds: float) -> None:
            deadline = time.monotonic() + seconds
            while time.monotonic() < deadline:
                ready, _, _ = select.select([master], [], [], 0.05)
                if master in ready:
                    try:
                        os.read(master, 4096)
                    except OSError:
                        return

        try:
            pump(0.5)
            for line in ("echo hello", "cd /tmp", "pwd"):
                os.write(master, (line + "\r").encode())
                pump(0.15)
            os.write(master, b"\x1b[A")
            pump(0.1)
            os.write(master, b"\x08\r")
            pump(0.1)
            os.write(master, b"quit\r")
            pump(0.4)
            proc.wait(timeout=8)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
            after = termios.tcgetattr(slave)
            os.close(master)
            os.close(slave)
        self.assertEqual(proc.returncode, 0, proc.stderr.read().decode() if proc.stderr else "")
        self.assertEqual(before, after)
        raw = (out / "transcript.raw").read_bytes()
        self.assertTrue(raw)
        commands = json.loads((out / "commands.json").read_text(encoding="utf-8"))
        lines = [item["line"] for item in commands["commands"]]
        self.assertEqual(lines, ["echo hello", "cd /tmp", "pwd", "pw", "quit"])
        name = "unit-export-tmp"
        exported = ROOT / "tests" / "pty" / "cases" / f"{name}.json"
        try:
            made = run(
                [sys.executable, str(ROOT / "scripts" / "smros-shell-record.py"), "--session", str(out), "--to-case", name, "--force", "--to-step", "4"]
            )
            self.assertEqual(made.returncode, 0, made.stderr)
            self.assertTrue(exported.is_file())
            case = json.loads(exported.read_text(encoding="utf-8"))
            self.assertEqual(case["schema"], 1)
            self.assertEqual([step["send"] for step in case["steps"]], ["echo hello", "cd /tmp", "pwd", "pw"])
            played = replay(["--case", str(exported), "--run-cmd", "python3 tests/pty/fake_smros.py", "--grade", "off"])
            self.assertEqual(played.returncode, 0, played.stdout + played.stderr)
        finally:
            if exported.exists():
                exported.unlink()

    def test_fail_at_iter_returns_1(self):
        import pty
        import select

        out = ROOT / "target" / "shell-sessions" / "unit-fail-at-iter"
        if out.exists():
            subprocess.run(["rm", "-rf", str(out)], check=False)
        master, slave = pty.openpty()
        env = os.environ.copy()
        env["FAKE_MODE"] = "fail-at-iter"
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["SMROS_GATE_LOCK"] = "/tmp/smros-pty-test.lock"
        proc = subprocess.Popen(
            [
                sys.executable,
                str(ROOT / "scripts" / "smros-shell-record.py"),
                "--run-cmd",
                "python3 tests/pty/fake_smros.py",
                "--no-lock",
                "--out",
                str(out),
            ],
            stdin=slave,
            stdout=slave,
            stderr=subprocess.PIPE,
            cwd=ROOT,
            env=env,
        )
        captured = bytearray()

        def pump_until_exit(timeout: float) -> None:
            deadline = time.monotonic() + timeout
            while proc.poll() is None and time.monotonic() < deadline:
                ready, _, _ = select.select([master], [], [], 0.1)
                if master in ready:
                    try:
                        captured.extend(os.read(master, 4096))
                    except OSError:
                        return

        try:
            pump_until_exit(1.0)
            os.write(master, b"hermes test-all smoke\r")
            pump_until_exit(1.0)
            os.write(master, b"quit\r")
            pump_until_exit(60)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
            else:
                deadline = time.monotonic() + 1
                while time.monotonic() < deadline:
                    ready, _, _ = select.select([master], [], [], 0.1)
                    if not ready:
                        break
                    try:
                        chunk = os.read(master, 4096)
                    except OSError:
                        break
                    if not chunk:
                        break
                    captured.extend(chunk)
            os.close(master)
            os.close(slave)
        err = ""
        if proc.stderr is not None:
            err = proc.stderr.read().decode()
            proc.stderr.close()
        text = captured.decode("utf-8", "replace")
        self.assertEqual(proc.returncode, 1, text + "\n" + err)
        self.assertIn("verdict=FAIL", text + err)
        verdict = json.loads((out / "verdict.json").read_text(encoding="utf-8"))
        self.assertEqual(verdict["verdict"], "FAIL")
        self.assertTrue((out / "make-prelude.log").is_file())
        post = (out / "post-guest.log").read_text(encoding="utf-8")
        for stage in ("el0", "skt", "st"):
            self.assertIn(f"Post-guest stage {stage} not-run", post)


class GradeTests(unittest.TestCase):
    def summarizer(self):
        path = ROOT / "scripts" / "summarize-hermes-campaign.py"
        spec = importlib.util.spec_from_file_location("summarize_hermes_campaign_for_pty", path)
        module = importlib.util.module_from_spec(spec)
        assert spec.loader is not None
        spec.loader.exec_module(module)
        return module

    def test_passing_serial_and_overall_fail(self):
        module = self.summarizer()
        good = module._passing_serial()
        passed = common.grade_serial(good, smp=4, suite=None, iterations=10, seed=1, post_guest=None, mode="strict")
        self.assertEqual(passed["rc"], 0, passed)
        bad = good.replace("overall=PASS", "overall=FAIL")
        failed = common.grade_serial(bad, smp=4, suite=None, iterations=10, seed=1, post_guest=None, mode="strict")
        self.assertNotEqual(failed["rc"], 0)
        self.assertIn("overall-fail", failed["problems"])

    def test_advisory_filters_only_allowed_codes(self):
        module = self.summarizer()
        log = advisory_sop_log(module)
        filtered = common.grade_serial(log, smp=4, suite="sop", iterations=300, seed=1, post_guest=None, mode="advisory")
        self.assertIn("sop-iterations", filtered["problems"], filtered)
        self.assertTrue(all(not common.is_advisory_blocking(item) for item in filtered["problems"]), filtered)
        self.assertEqual(filtered["rc"], 0, filtered)
        blocked = log.replace("overall=PASS", "overall=FAIL")
        rejected = common.grade_serial(blocked, smp=4, suite="sop", iterations=300, seed=1, post_guest=None, mode="advisory")
        self.assertNotEqual(rejected["rc"], 0)
        self.assertIn("overall-fail", rejected["problems"])


def advisory_sop_log(module) -> str:
    policies = ("rr", "edf", "credit", "fair")
    rounds = []
    index = 1
    for policy in policies:
        for _ in range(1000):
            rounds.append(f"Hermes test-all iteration {index}/4000 policy={policy} place=cpu0")
            index += 1
    lines = [
        "utc=2026-01-01T00:00:00Z",
        "git_head=abc",
        "git_dirty=false",
        "smros_commit=abc",
        "hardware_online_cpus=4",
        module.POSIX_FINAL,
        "NOTIFY-GATE SUMMARY attempts=1 late=0 values=1",
        "NOTIFY-GATE CAMPAIGN late=0 threshold=1",
        module.SECTEST_FINAL,
        "Online CPUs: 4/4",
        "CPU0: Online",
        "CPU1: Online",
        "CPU2: Online",
        "CPU3: Online",
        "cpus_mask=0x1",
        "SMPSTRESS ok",
        "smp cores=4 round=64 threads=8 violations=0 result=PASS",
        "sigstress case=all cpus=4 iters=1000 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS",
        "sched sample workers=8 result=PASS",
        "ipi ping cpu=1 sent=1000 recv=1000 lost=0",
        "Hermes test-all suite=sop iterations=10000 hostjobs_every=50 vmc=off",
        "smros:/> hermes test-all sop iterations=300",
        "Hermes phase verus phase=done pass=1 fail=0 unavailable=0",
        "Host stage PASS VERUS-SUMMARY_verified=1_errors=0_harnesses=5/5_files=1_cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0_mutation=1/1_signed_off=0_status=PASS",
        "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 unresolved=0 timeout=0 launch_errors=0",
        f"Hermes phase sectest phase=done pass={module.SECTEST_ALL_CASES} fail=0 xfail=0 xpass=0 ids={module.SECTEST_ALL_CASES}/{module.SECTEST_ALL_CASES} undef_pass=1 undef_fail=0 one_pass=1 one_fail=0",
        "Hermes host-ping rounds=300 ok=300 fail=0",
        *rounds,
        "SOP-COVERAGE ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS log=coverage.log report=coverage.md",
        f"Hermes test-all summary posixtest=1600/1600 fail=0 sectest={module.SECTEST_ALL_CASES}/0/0/0 random=300/300 host-ut=6/0 host-it=6/0 overall=PASS",
        "Hermes test-all result: PASS",
    ]
    return "\n".join(lines) + "\n"


class BundleTests(unittest.TestCase):
    def test_bundle_excerpt_repro_and_stable_signature(self):
        (ROOT / "target").mkdir(parents=True, exist_ok=True)

        def panic_log(location: str, seed: str, iteration: str, address: str, stamp: str) -> str:
            lines = [f"[{stamp}] boot", f"hermes test-all sop seed={seed}"]
            lines.extend(f"pad {index}" for index in range(320))
            lines.append(f"Hermes test-all iteration {iteration} op=echo")
            lines.append(f"KERNEL PANIC at {location}")
            lines.append(f"frame {address}")
            lines.append("frame next")
            lines.extend(f"after {index}" for index in range(120))
            return "\n".join(lines) + "\n"

        first = ROOT / "target" / "panic-a.log"
        second = ROOT / "target" / "panic-b.log"
        third = ROOT / "target" / "panic-c.log"
        first.write_text(panic_log("src/foo.rs:10", "9", "12/10000", "0xdeadbeef", "2026-01-01T00:00:00Z"), encoding="utf-8")
        second.write_text(panic_log("src/foo.rs:10", "1", "4000/10000", "0x11111111", "2026-12-12T00:00:00Z"), encoding="utf-8")
        third.write_text(panic_log("src/bar.rs:20", "9", "12/10000", "0xdeadbeef", "2026-01-01T00:00:00Z"), encoding="utf-8")
        made = run([sys.executable, str(ROOT / "scripts" / "sop-bundle.py"), "--serial", str(first), "--profile", "smp8"])
        self.assertEqual(made.returncode, 1, made.stderr)
        bundle = Path(made.stdout.strip().splitlines()[-1])
        self.assertTrue((bundle / "summary.md").is_file())
        self.assertTrue((bundle / "cli-prompt.md").is_file())
        excerpt = (bundle / "serial-excerpt.log").read_text(encoding="utf-8").splitlines()
        self.assertGreaterEqual(len(excerpt), 400)
        self.assertIn("KERNEL PANIC", "\n".join(excerpt))
        repro = (bundle / "repro.sh").read_text(encoding="utf-8")
        self.assertIn("iterations=14", repro)
        self.assertIn("posixtest=skip", repro)
        self.assertIn("seed=9", repro)
        syntax = subprocess.run(["bash", "-n", str(bundle / "repro.sh")], check=False)
        self.assertEqual(syntax.returncode, 0)
        other = run([sys.executable, str(ROOT / "scripts" / "sop-bundle.py"), "--serial", str(second), "--profile", "smp8"])
        moved = run([sys.executable, str(ROOT / "scripts" / "sop-bundle.py"), "--serial", str(third), "--profile", "smp8"])
        sig = (bundle / "signature.txt").read_text(encoding="utf-8").strip()
        sig2 = Path(other.stdout.strip().splitlines()[-1], "signature.txt").read_text(encoding="utf-8").strip()
        sig3 = Path(moved.stdout.strip().splitlines()[-1], "signature.txt").read_text(encoding="utf-8").strip()
        self.assertEqual(sig, sig2)
        self.assertNotEqual(sig, sig3)
        bare = ROOT / "target" / "panic-noseed.log"
        bare.write_text("hermes test-all sop\nHermes test-all iteration 3/10 op=echo\nKERNEL PANIC at src/foo.rs:10\n", encoding="utf-8")
        nosed = run([sys.executable, str(ROOT / "scripts" / "sop-bundle.py"), "--serial", str(bare)])
        text = Path(nosed.stdout.strip().splitlines()[-1], "repro.sh").read_text(encoding="utf-8")
        self.assertIn("seed=1", text)
        self.assertIn("iterations=5", text)
        self.assertIn('git -C "$(dirname "$0")" rev-parse --show-toplevel', text)
        self.assertNotIn('basename "$PWD"', text)
        self.assertIn('"$OUT/signature.txt"', text)
        self.assertNotIn("find target/pty-runs", text)

    def test_repro_runs_when_checkout_is_not_named_smros_pty(self):
        (ROOT / "target").mkdir(parents=True, exist_ok=True)
        serial = ROOT / "target" / "repro-name-panic.log"
        serial.write_text(
            "hermes test-all sop seed=9\nHermes test-all iteration 12/100 op=echo\nKERNEL PANIC at src/foo.rs:10\n",
            encoding="utf-8",
        )
        made = run(
            [sys.executable, str(ROOT / "scripts" / "sop-bundle.py"), "--serial", str(serial), "--profile", "smp8"]
        )
        self.assertEqual(made.returncode, 1, made.stderr)
        bundle = Path(made.stdout.strip().splitlines()[-1])
        repro = (bundle / "repro.sh").read_text(encoding="utf-8")
        expected = (bundle / "signature.txt").read_text(encoding="utf-8").strip()
        tmp = Path(tempfile.mkdtemp(prefix="pty-repro-"))
        repo = tmp / "wt-not-pty"
        self.addCleanup(lambda: subprocess.run(["rm", "-rf", str(tmp)], check=False))
        self.assertNotEqual(repo.name, "smros-pty")
        (repo / "scripts").mkdir(parents=True)
        (repo / "bundle").mkdir()
        stub = "\n".join(
            [
                "#!/usr/bin/env python3",
                "import os, sys",
                "from pathlib import Path",
                "args = sys.argv[1:]",
                "if '--out' not in args:",
                "    print('missing --out', file=sys.stderr)",
                "    raise SystemExit(2)",
                "out = Path(args[args.index('--out') + 1])",
                "out.mkdir(parents=True, exist_ok=True)",
                "(out / 'signature.txt').write_text(os.environ.get('REPRO_STUB_SIG', '') + chr(10), encoding='utf-8')",
                "Path('ran-in.txt').write_text(str(Path.cwd()), encoding='utf-8')",
                "raise SystemExit(1)",
                "",
            ]
        )
        script = repo / "scripts" / "smros-shell-replay.py"
        script.write_text(stub, encoding="utf-8")
        script.chmod(0o755)
        (repo / "Makefile").write_text("all:\n\t@true\n", encoding="utf-8")
        (repo / "bundle" / "repro.sh").write_text(repro, encoding="utf-8")
        (repo / "bundle" / "repro.sh").chmod(0o755)
        subprocess.check_call(["git", "init", "-b", "wi/WI-PTY-REPRO/unit"], cwd=repo, stdout=subprocess.DEVNULL)
        env = os.environ.copy()
        env["REPRO_STUB_SIG"] = expected
        ran = subprocess.run(
            ["bash", str(repo / "bundle" / "repro.sh")],
            cwd=tmp,
            env=env,
            text=True,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
        self.assertIn("REPRODUCED", ran.stdout)
        self.assertNotIn("DIFFERENT-FAILURE", ran.stdout)
        self.assertEqual((repo / "ran-in.txt").read_text(encoding="utf-8").strip(), str(repo))
        shutil.rmtree(repo / ".git")
        (repo / "ran-in.txt").unlink()
        fallback = subprocess.run(
            ["bash", str(repo / "bundle" / "repro.sh")],
            cwd=tmp,
            env=env,
            text=True,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(fallback.returncode, 1, fallback.stdout + fallback.stderr)
        self.assertIn("REPRODUCED", fallback.stdout)
        self.assertEqual((repo / "ran-in.txt").read_text(encoding="utf-8").strip(), str(repo))
        env["REPRO_STUB_SIG"] = "deadbeefdead"
        other = subprocess.run(
            ["bash", str(repo / "bundle" / "repro.sh")],
            cwd=tmp,
            env=env,
            text=True,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(other.returncode, 1, other.stdout + other.stderr)
        self.assertIn("DIFFERENT-FAILURE", other.stdout)
        self.assertNotIn("REPRODUCED", other.stdout)


class LoopTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="pty-loop-"))
        self.real_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        self.repo = self.tmp / "loop-repo"
        (self.repo / "scripts").mkdir(parents=True)
        shutil.copy(ROOT / "scripts" / "sop-loop.sh", self.repo / "scripts" / "sop-loop.sh")
        subprocess.check_call(["git", "init", "-b", "wi/WI-PTY-LOOPTEST/unit"], cwd=self.repo, stdout=subprocess.DEVNULL)
        subprocess.check_call(["git", "config", "user.email", "pty-loop@local"], cwd=self.repo)
        subprocess.check_call(["git", "config", "user.name", "pty-loop"], cwd=self.repo)
        subprocess.check_call(["git", "add", "scripts/sop-loop.sh"], cwd=self.repo)
        subprocess.check_call(
            ["git", "-c", "commit.gpgsign=false", "commit", "-m", "base"],
            cwd=self.repo,
            stdout=subprocess.DEVNULL,
        )
        self.calls = self.tmp / "calls"
        self.count = self.tmp / "count"
        self.stage_green = self.tmp / "stage-green"
        self.repro_green = self.tmp / "repro-green"
        self.vary = self.tmp / "vary"
        self.replay = self.tmp / "replay.sh"
        self.cli = self.tmp / "cli.sh"
        self.replay.write_text(
            textwrap.dedent(
                f"""\
                #!/bin/bash
                echo "$*" >> "{self.calls}"
                if [[ "$*" == *"--suite fast"* ]]; then
                  exit 0
                fi
                n=0
                if [ -f "{self.count}" ]; then n=$(cat "{self.count}"); fi
                n=$((n + 1))
                echo "$n" > "{self.count}"
                if [ -f "{self.stage_green}" ]; then
                  exit 0
                fi
                sig="siga"
                if [ -f "{self.vary}" ]; then sig="sig$n"; fi
                dest="target/sop-bundles/unit-$sig"
                mkdir -p "$dest"
                printf '%s\\n' "$sig" > "$dest/signature.txt"
                cat > "$dest/repro.sh" <<EOF
                #!/bin/bash
                if [ -f "{self.repro_green}" ]; then exit 0; fi
                exit 1
                EOF
                chmod +x "$dest/repro.sh"
                sleep "${{SLEEP:-0}}"
                exit 1
                """
            ),
            encoding="utf-8",
        )
        self.cli.write_text(
            textwrap.dedent(
                f"""\
                #!/bin/bash
                echo cli >> "{self.calls}"
                action="${{FAKE_CLI_ACTION:-commit}}"
                if [ "$action" = "noop" ]; then exit 0; fi
                if [ "$action" = "fix" ]; then touch "{self.stage_green}"; fi
                touch "{self.repro_green}"
                git -c commit.gpgsign=false commit --allow-empty -m "pty-loop test fix" >/dev/null
                """
            ),
            encoding="utf-8",
        )
        self.replay.chmod(0o755)
        self.cli.chmod(0o755)

    def tearDown(self):
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        subprocess.run(["rm", "-rf", str(self.tmp)], check=False)
        self.assertEqual(head, self.real_head, "LoopTests must not commit on the repository under test")

    def loop(self, args: list[str], env: dict, timeout: float = 20) -> subprocess.CompletedProcess[str]:
        base = {
            "SMROS_PTY_REPLAY": str(self.replay),
            "SMROS_CLI_CMD": str(self.cli),
            "SMROS_LOOP_PUSH": "0",
            "SMROS_LOOP_SKIP_UNIT_TESTS": "1",
            "SMROS_LOOP_FIX": "1",
        }
        base.update(env)
        return run(["bash", str(self.repo / "scripts" / "sop-loop.sh"), *args], env=base, timeout=timeout)

    def test_refuses_commit_off_the_wi_branch(self):
        subprocess.check_call(
            ["git", "checkout", "-B", "topic"],
            cwd=self.repo,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        refused = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"FAKE_CLI_ACTION": "commit"},
        )
        self.assertEqual(refused.returncode, 3, refused.stdout + refused.stderr)
        self.assertIn("REFUSE", refused.stdout + refused.stderr)
        self.assertNotIn("cli", self.calls.read_text(encoding="utf-8") if self.calls.exists() else "")

    def test_same_signature_fuse_and_limits(self):
        same = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"FAKE_CLI_ACTION": "commit"},
        )
        self.assertEqual(same.returncode, 20, same.stdout + same.stderr)
        self.count.write_text("0", encoding="utf-8")
        self.repro_green.unlink(missing_ok=True)
        self.vary.write_text("1", encoding="utf-8")
        limited = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"FAKE_CLI_ACTION": "commit"},
        )
        self.assertEqual(limited.returncode, 21, limited.stdout + limited.stderr)
        self.repro_green.unlink(missing_ok=True)
        quiet = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"FAKE_CLI_ACTION": "noop", "SMROS_LOOP_FIX": "1"},
        )
        self.assertEqual(quiet.returncode, 22, quiet.stdout + quiet.stderr)
        calls = self.calls.read_text(encoding="utf-8")
        self.assertIn("cli", calls)

    def test_fix_reruns_assist_does_not_and_fix_off_skips_cli(self):
        self.calls.write_text("", encoding="utf-8")
        fixed = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"FAKE_CLI_ACTION": "fix"},
        )
        self.assertEqual(fixed.returncode, 0, fixed.stdout + fixed.stderr)
        self.stage_green.unlink(missing_ok=True)
        self.repro_green.unlink(missing_ok=True)
        self.count.write_text("0", encoding="utf-8")
        before = self.calls.read_text(encoding="utf-8").count("--case")
        assist = self.loop(
            ["--mode", "assist", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"FAKE_CLI_ACTION": "fix"},
        )
        self.assertEqual(assist.returncode, 10, assist.stdout + assist.stderr)
        self.assertIn("已修复并提交", assist.stdout)
        after = self.calls.read_text(encoding="utf-8").count("--case")
        self.assertEqual(after - before, 1)
        self.stage_green.unlink(missing_ok=True)
        self.repro_green.unlink(missing_ok=True)
        self.calls.write_text("", encoding="utf-8")
        parked = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "3", "--heartbeat", "30"],
            {"SMROS_LOOP_FIX": "0"},
        )
        self.assertEqual(parked.returncode, 10, parked.stdout + parked.stderr)
        self.assertNotIn("cli", self.calls.read_text(encoding="utf-8"))

    def test_heartbeat_is_printed(self):
        beat = self.loop(
            ["--mode", "auto", "--stage", "case:demo", "--max-iter", "1", "--heartbeat", "1"],
            {"SMROS_LOOP_FIX": "0", "SLEEP": "2.4"},
            timeout=15,
        )
        self.assertEqual(beat.returncode, 10, beat.stdout + beat.stderr)
        self.assertIn("[PTY-LOOP] [loop:case:demo]", beat.stdout)
        self.assertIn("Status: running", beat.stdout)


@unittest.skipUnless(os.environ.get("SMROS_PTY_REAL"), "set SMROS_PTY_REAL=1 to drive a real make run")
class RealRecorderTests(unittest.TestCase):
    def test_real_record_exports_a_green_replay(self):
        import pty
        import select
        import termios

        out = ROOT / "target" / "shell-sessions" / "real-record"
        subprocess.run(["rm", "-rf", str(out)], check=False)
        master, slave = pty.openpty()
        proc = subprocess.Popen(
            [sys.executable, str(ROOT / "scripts" / "smros-shell-record.py"), "--smp", "4", "--grade", "off", "--out", str(out)],
            stdin=slave,
            stdout=slave,
            stderr=subprocess.PIPE,
            cwd=ROOT,
        )
        buf = b""
        try:
            deadline = time.monotonic() + 900
            while b"smros:" not in buf and time.monotonic() < deadline:
                ready, _, _ = select.select([master], [], [], 1)
                if master in ready:
                    buf += os.read(master, 65536)
                if proc.poll() is not None:
                    break
            self.assertIn(b"smros:", buf)
            os.write(master, b"echo hi\r")
            time.sleep(0.5)
            os.write(master, b"sched status\r")
            time.sleep(0.5)
            os.write(master, b"\x01x")
            proc.wait(timeout=60)
        finally:
            if proc.poll() is None:
                proc.kill()
            os.close(master)
            os.close(slave)
        self.assertEqual(proc.returncode, 0)
        commands = json.loads((out / "commands.json").read_text(encoding="utf-8"))
        lines = [item["line"] for item in commands["commands"]]
        self.assertEqual(lines[:2], ["echo hi", "sched status"])
        name = "unit-real-export"
        exported = ROOT / "tests" / "pty" / "cases" / f"{name}.json"
        try:
            made = run(
                [sys.executable, str(ROOT / "scripts" / "smros-shell-record.py"), "--session", str(out), "--to-case", name, "--force"],
                timeout=30,
            )
            self.assertEqual(made.returncode, 0, made.stderr)
            played = run(
                [
                    sys.executable,
                    str(ROOT / "scripts" / "smros-shell-replay.py"),
                    "--case",
                    str(exported),
                    "--grade",
                    "off",
                    "--no-build",
                    "--quiet-ms",
                    "50",
                    "--char-delay-ms",
                    "5",
                ],
                timeout=900,
            )
            self.assertEqual(played.returncode, 0, played.stderr[-2000:])
        finally:
            if exported.exists():
                exported.unlink()


if __name__ == "__main__":
    unittest.main(verbosity=2)

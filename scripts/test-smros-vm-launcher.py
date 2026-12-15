#!/usr/bin/env python3

import importlib.util
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock


MODULE_PATH = Path(__file__).with_name("smros-vm-launcher.py")
os.environ["SMROS_VM_LAUNCHER_JOBS"] = str(
    Path(tempfile.gettempdir()) / f"smros-vm-launcher-jobs-{os.getpid()}.json"
)
SPEC = importlib.util.spec_from_file_location("smros_vm_launcher", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
LAUNCHER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(LAUNCHER)


class HermesHostTestProtocolTests(unittest.TestCase):
    def test_smp_from_argv_reads_qemu_cpu_count(self) -> None:
        self.assertEqual(LAUNCHER.smp_from_argv(["qemu-system-aarch64", "-smp", "8"]), "8")
        self.assertEqual(LAUNCHER.smp_from_argv(["qemu-system-aarch64", "-smp", "4"]), "4")
        self.assertEqual(LAUNCHER.smp_from_argv(["qemu-system-aarch64"]), "8")
        self.assertEqual(LAUNCHER.smp_from_argv(["qemu-system-aarch64", "-smp"]), "8")

    def test_launcher_protocol_version_covers_host_jobs(self) -> None:
        self.assertGreaterEqual(LAUNCHER.LAUNCHER_VERSION, 11)
        self.assertIn("async_test_jobs=1", LAUNCHER.launcher_status())
        self.assertIn("guest_reset=1", LAUNCHER.launcher_status())
        self.assertIn("reboot_cookie=1", LAUNCHER.launcher_status())
        self.assertIn("guest_session=0", LAUNCHER.launcher_status())
        self.assertIn("expect_reboot=0", LAUNCHER.launcher_status())

    def test_host_job_path_includes_local_qemu_user(self) -> None:
        env = LAUNCHER.test_job_environment()
        self.assertIn(str(LAUNCHER.ROOT / ".tools" / "qemu-user" / "current"), env["PATH"])

    def test_only_fixed_test_jobs_are_accepted(self) -> None:
        self.assertEqual(
            LAUNCHER.parse_test_job({"job": "ut"}),
            tuple(LAUNCHER.host_make_command("ut")),
        )
        self.assertEqual(
            LAUNCHER.parse_test_job({"job": "it"}),
            tuple(LAUNCHER.host_make_command("it")),
        )
        self.assertIn(str(LAUNCHER.ROOT), LAUNCHER.host_make_command("ut"))
        self.assertIn(str(LAUNCHER.ROOT / "Makefile"), LAUNCHER.host_make_command("it"))
        skt = LAUNCHER.parse_test_job({"job": "skt"})
        self.assertIn("skt", skt)
        self.assertIn("SMROS_HERMES_ISOLATED=1", skt)
        self.assertIn("verus", LAUNCHER.parse_test_job({"job": "verus"}))
        self.assertIn("signal-wake-model", LAUNCHER.parse_test_job({"job": "signal-wake-model"}))
        self.assertIn(
            "run_el0_cases.py",
            " ".join(LAUNCHER.parse_test_job({"job": "el0"})),
        )
        coverage = LAUNCHER.parse_test_job({"job": "sop-coverage"})
        self.assertEqual(
            coverage,
            (
                sys.executable,
                str(LAUNCHER.ROOT / "scripts" / "sop-coverage.py"),
                "--from-launcher-context",
            ),
        )
        with self.assertRaises(ValueError):
            LAUNCHER.parse_test_job({"job": "sop-coverage", "run_dir": "/tmp"})

        for values in (
            {"job": "verify"},
            {"job": "posixtest"},
            {"job": "posixtest all"},
            {"job": "posix-baseline"},
            {"job": "ut", "command": "make clean"},
            {"command": "make ut"},
            {"job": ""},
            {},
        ):
            with self.assertRaises(ValueError):
                LAUNCHER.parse_test_job(values)

    @mock.patch.object(LAUNCHER.subprocess, "run")
    def test_runner_uses_argv_without_a_shell(self, run: mock.Mock) -> None:
        run.return_value = subprocess.CompletedProcess(
            args=["make", "ut"], returncode=0, stdout="41 passed\n", stderr=""
        )

        response = LAUNCHER.run_test_job({"job": "ut"})

        run.assert_called_once()
        args, kwargs = run.call_args
        self.assertEqual(list(args[0]), LAUNCHER.host_make_command("ut"))
        self.assertEqual(kwargs.get("cwd"), str(LAUNCHER.ROOT))
        self.assertNotIn("shell", kwargs)
        self.assertEqual(kwargs["env"].get("LC_ALL"), "C")
        self.assertNotIn("MAKEFLAGS", kwargs["env"])
        self.assertNotIn("MAKELEVEL", kwargs["env"])
        self.assertTrue(kwargs.get("start_new_session"))
        self.assertIn("OK job=ut status=0", response)

    @mock.patch.object(LAUNCHER.subprocess, "run")
    def test_it_job_does_not_boot_qemu_smoke(self, run: mock.Mock) -> None:
        run.return_value = subprocess.CompletedProcess(
            args=["make", "it"], returncode=0, stdout="199 passed\n", stderr=""
        )

        response = LAUNCHER.run_test_job({"job": "it"})

        args, _ = run.call_args
        self.assertEqual(list(args[0]), LAUNCHER.host_make_command("it"))
        self.assertNotIn("skt", args[0])
        self.assertNotIn("st", args[0])
        self.assertIn("OK job=it status=0", response)

    def test_failed_it_summary_prefers_the_test_panic(self) -> None:
        output = (
            "test process_create_rolls_back_failed_init_slots ... FAILED\n"
            "make[1]: Leaving directory '/home/steven/workspace/SMROS'\n"
            "error: test failed, to rerun pass `--test integration_contracts`\n"
            "thread 'process_create_rolls_back_failed_init_slots' panicked at tests/integration_contracts.rs:8605:5:\n"
        )
        summary = LAUNCHER.bounded_test_summary(output)
        self.assertIn("panicked_at", summary)
        self.assertNotIn("Leaving_directory", summary)

    def test_failed_it_summary_ignores_make_leaving_directory_when_stdout_only(self) -> None:
        stdout = (
            "test process_create_rolls_back_failed_init_slots ... FAILED\n"
            "make[1]: Leaving directory '/home/steven/workspace/SMROS'\n"
        )
        stderr = (
            "thread 'process_create_rolls_back_failed_init_slots' panicked at tests/integration_contracts.rs:8605:5:\n"
        )
        summary = LAUNCHER.bounded_test_summary(stdout)
        self.assertNotIn("Leaving_directory", summary)
        self.assertIn("FAILED", summary)
        only_make = LAUNCHER.bounded_test_summary(
            "make[1]: Leaving directory '/home/steven/workspace/SMROS'\n"
        )
        self.assertNotIn("Leaving_directory", only_make)
        combined = LAUNCHER.bounded_test_summary(stdout + stderr)
        self.assertIn("panicked_at", combined)
        last_line = LAUNCHER.bounded_test_summary(
            "thread 'cli_contract' panicked at tests/integration_contracts.rs:1:1:\n"
            "assertion failed: host job\n"
            "make[1]: Leaving directory '/repo'\n"
        )
        self.assertIn("assertion", last_line)
        self.assertNotIn("Leaving", last_line)
        only_footer = LAUNCHER.bounded_test_summary(
            "ordinary status line\nmake: Leaving directory '/repo'\n"
        )
        self.assertEqual(only_footer, "ordinary_status_line")
        self.assertNotIn("Leaving", only_footer)
        english = LAUNCHER.bounded_test_summary(
            "make[1]: *** No rule to make target 'ut'. Stop.\n"
        )
        self.assertIn("make[1]", english)
        self.assertIn("No_rule_to_make_target", english)
        self.assertIn("'ut'", english)
        self.assertNotIn(" ", english)
        src = MODULE_PATH.read_text()
        run_start = src.index("def run_test_job")
        run_end = src.index("def write_test_log")
        self.assertIn("bounded_test_summary(output)", src[run_start:run_end])
        self.assertNotIn("bounded_test_summary(result.stdout or output)", src[run_start:run_end])

    def test_linux_boot_marker_matches_initramfs_banner(self) -> None:
        self.assertGreaterEqual(LAUNCHER.LAUNCHER_VERSION, 9)
        self.assertIn("linux_boot=1", LAUNCHER.launcher_status())
        self.assertTrue(
            LAUNCHER.linux_boot_seen_text("\nSMROS Linux VM initramfs\nKernel: Linux")
        )
        self.assertFalse(LAUNCHER.linux_boot_seen_text("qemu started"))

    def test_vc_serial_tees_console_to_logfile(self) -> None:
        args = LAUNCHER.qemu_serial_args("linux-demo", "vc")
        joined = " ".join(args)
        self.assertIn("logfile=", joined)
        self.assertIn("chardev:smros-serial", joined)
        self.assertNotEqual(args, ["-serial", "vc"])

    def test_wait_boot_request_is_accepted(self) -> None:
        header, values = LAUNCHER.parse_request(
            b"SMROS_VM_WAIT_BOOT 1\nname=linux-demo\nend\n"
        )
        self.assertEqual(header, "SMROS_VM_WAIT_BOOT 1")
        self.assertEqual(values["name"], "linux-demo")

    def test_handler_assembles_split_tcp_requests(self) -> None:
        src = MODULE_PATH.read_text()
        handle_start = src.index("class Handler")
        handle_end = src.index("class LauncherServer")
        body = src[handle_start:handle_end]
        self.assertIn('while b"\\nend\\n" not in data', body)
        self.assertIn("self.request.recv(MAX_REQUEST - len(data))", body)



    def test_host_job_targets_repo_makefile_from_a_hostile_directory(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            dummy = Path(tmp)
            (dummy / "Makefile").write_text("all:\n\t@echo dummy\n", encoding="utf-8")
            hostile = os.environ.copy()
            hostile["MAKEFLAGS"] = f"-C {dummy}"
            hostile["GNUMAKEFLAGS"] = f"--directory={dummy}"
            hostile["MAKELEVEL"] = "1"
            hostile["CURDIR"] = str(dummy)
            hostile["LANG"] = "zh_CN.UTF-8"
            hostile["LC_ALL"] = "zh_CN.UTF-8"
            with mock.patch.dict(os.environ, hostile, clear=True):
                env = LAUNCHER.test_job_environment()
                command = list(LAUNCHER.parse_test_job({"job": "ut"}))
            self.assertEqual(env.get("LC_ALL"), "C")
            self.assertEqual(env.get("LANG"), "C")
            for leaked in ("MAKEFLAGS", "GNUMAKEFLAGS", "MAKELEVEL", "CURDIR", "MFLAGS"):
                self.assertNotIn(leaked, env)
            self.assertEqual(command, LAUNCHER.host_make_command("ut"))
            self.assertIn(str(LAUNCHER.ROOT / "Makefile"), command)
            dry = subprocess.run(
                [*command, "-n"],
                cwd=dummy,
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(dry.returncode, 0, dry.stderr + dry.stdout)
            self.assertNotIn("No rule to make target", dry.stderr)
            bare = subprocess.run(
                ["make", "ut"],
                cwd=dummy,
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(bare.returncode, 0)
            self.assertIn("No rule to make target", bare.stderr)

    def test_version_11_and_fingerprint_mismatch_do_not_count_as_current(self) -> None:
        old = (
            "OK version=11 monitor_none=1 stale_qemu_cleanup=1 "
            "trace_sync=1 stable_launch=1 vm_log=1 hermes_test_jobs=1 linux_boot=1 "
            "launch_retry=1 async_test_jobs=1 guest_reset=1 reboot_cookie=1 guest_session=1 expect_reboot=0\n"
        )
        self.assertFalse(LAUNCHER.accept_running_launcher(old))
        self.assertEqual(LAUNCHER.classify_launcher(old), "replace")
        current = LAUNCHER.launcher_status()
        self.assertTrue(LAUNCHER.accept_running_launcher(current))
        self.assertEqual(LAUNCHER.classify_launcher(current), "keep")
        self.assertIn("guest_reset=1", current)
        self.assertIn("reboot_cookie=1", current)
        self.assertIn("expect_reboot=0", current)
        self.assertIn(LAUNCHER.FINGERPRINT, current)
        self.assertIn(LAUNCHER.script_sha256(), current)
        stale = current.replace(LAUNCHER.FINGERPRINT, "stale-fingerprint")
        self.assertFalse(LAUNCHER.accept_running_launcher(stale))
        busy = stale.replace("host_jobs_inflight=0", "host_jobs_inflight=1")
        self.assertEqual(LAUNCHER.classify_launcher(busy), "drain")
        self.assertNotEqual(LAUNCHER.classify_launcher(busy), "replace")

    def test_chinese_make_error_is_ascii_and_names_the_launcher(self) -> None:
        chinese = "make[1]: *** 没有规则可制作目标 'ut'。 停止。\n"
        summary = LAUNCHER.bounded_test_summary(chinese)
        self.assertIn("make[1]", summary)
        self.assertNotIn("没有", summary)
        self.assertNotIn("make_1_", summary)
        failed = subprocess.CompletedProcess(
            args=["make", "ut"], returncode=2, stdout="", stderr=chinese
        )
        with mock.patch.object(LAUNCHER.subprocess, "run", return_value=failed):
            with mock.patch.object(LAUNCHER, "test_job_attempts", return_value=1):
                response = LAUNCHER.run_test_job({"job": "ut"})
        self.assertIn("status=2", response)
        self.assertIn(f"@fingerprint={LAUNCHER.FINGERPRINT}", response)
        self.assertIn("@argv=", response)
        self.assertIn(",ut", response)
        self.assertNotIn("没有", response)

    def test_resume_after_reboot_reuses_an_unacked_host_job(self) -> None:
        LAUNCHER.reset_jobs_for_tests()
        started = threading.Event()
        release = threading.Event()

        def blocking(*_args, **_kwargs):
            started.set()
            release.wait(timeout=30)
            return subprocess.CompletedProcess(
                args=["make", "ut"], returncode=0, stdout="ut ok\n", stderr=""
            )

        with mock.patch.object(LAUNCHER.subprocess, "run", side_effect=blocking) as run:
            first = LAUNCHER.start_test_job({"job": "ut"})
            self.assertTrue(started.wait(timeout=30))
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                if "host_jobs_inflight=1" in LAUNCHER.launcher_status():
                    break
                time.sleep(0.01)
            else:
                self.fail(LAUNCHER.launcher_status())
            self.assertEqual(LAUNCHER.classify_launcher(LAUNCHER.launcher_status()), "keep")
            resumed = LAUNCHER.start_test_job({"job": "ut"})
            self.assertEqual(first, resumed)
            self.assertEqual(run.call_count, 1)
            release.set()
            token = [
                field.split("=", 1)[1]
                for field in first.split()
                if field.startswith("token=")
            ][0]
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                with LAUNCHER.JOBS_LOCK:
                    state = LAUNCHER.JOBS[token].get("state")
                if state == "done":
                    break
                time.sleep(0.01)
            else:
                self.fail("host job did not finish")
            replay = LAUNCHER.start_test_job({"job": "ut"})
            self.assertEqual(replay, first)
            self.assertEqual(run.call_count, 1)
            status = LAUNCHER.test_job_status({"job": "ut", "token": token})
            self.assertIn("status=0", status)
            self.assertIn("ut_ok", status)
            LAUNCHER.JOBS.clear()
            LAUNCHER.load_jobs()
            reloaded = LAUNCHER.test_job_status({"job": "ut", "token": token})
            self.assertEqual(reloaded, status)
            again = LAUNCHER.start_test_job({"job": "ut"})
            self.assertNotEqual(again, first)
            next_token = [
                field.split("=", 1)[1]
                for field in again.split()
                if field.startswith("token=")
            ][0]
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                with LAUNCHER.JOBS_LOCK:
                    state = LAUNCHER.JOBS[next_token].get("state")
                if state == "done":
                    break
                time.sleep(0.01)
            else:
                self.fail("follow-up host job did not finish")
        LAUNCHER.reset_jobs_for_tests()

    def test_guest_begin_bumps_session_and_drops_host_jobs(self) -> None:
        LAUNCHER.reset_jobs_for_tests()
        # start_test_job runs the host command on a daemon thread and records it
        # under a reused token. A real `make ut` still running after this test
        # can mark the next test's token done. Finish a fake command first.
        completed = subprocess.CompletedProcess(
            args=["make", "ut"], returncode=0, stdout="ut ok\n", stderr=""
        )
        with mock.patch.object(LAUNCHER.subprocess, "run", return_value=completed):
            first = LAUNCHER.start_test_job({"job": "ut"})
            token = [
                field.split("=", 1)[1]
                for field in first.split()
                if field.startswith("token=")
            ][0]
            self.assertEqual(LAUNCHER.current_guest_session(), 0)
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                with LAUNCHER.JOBS_LOCK:
                    state = LAUNCHER.JOBS.get(token, {}).get("state")
                if state == "done":
                    break
                time.sleep(0.01)
            else:
                self.fail("host job did not finish")
            begin = LAUNCHER.begin_guest_session()
        self.assertIn("guest_session=1", begin)
        self.assertIn("expect_reboot=0", begin)
        self.assertEqual(LAUNCHER.current_guest_session(), 1)
        self.assertIn("guest_session=1", LAUNCHER.launcher_status())
        self.assertIn("expect_reboot=0", LAUNCHER.launcher_status())
        with self.assertRaises(ValueError):
            LAUNCHER.test_job_status({"job": "ut", "token": token})
        again = LAUNCHER.begin_guest_session()
        self.assertIn("guest_session=2", again)
        self.assertEqual(LAUNCHER.current_guest_session(), 2)
        LAUNCHER.GUEST_SESSION = 0
        LAUNCHER.JOBS.clear()
        LAUNCHER.load_jobs()
        self.assertEqual(LAUNCHER.current_guest_session(), 2)
        LAUNCHER.reset_jobs_for_tests()
        self.assertEqual(LAUNCHER.current_guest_session(), 0)

    def test_expect_reboot_cookie_survives_only_until_resume_query_or_make_run(self) -> None:
        LAUNCHER.reset_jobs_for_tests()
        begin = LAUNCHER.begin_guest_session()
        self.assertIn("guest_session=1", begin)
        marked = LAUNCHER.mark_expect_guest_reboot()
        self.assertIn("expect_reboot=1", marked)
        self.assertIn("expect_reboot=1", LAUNCHER.launcher_status())
        hermes_reboot = LAUNCHER.consume_guest_resume()
        self.assertIn("expect_reboot=1", hermes_reboot)
        self.assertIn("expect_reboot=0", LAUNCHER.launcher_status())
        leftover = LAUNCHER.consume_guest_resume()
        self.assertIn("expect_reboot=0", leftover)
        marked_again = LAUNCHER.mark_expect_guest_reboot()
        self.assertIn("expect_reboot=1", marked_again)
        LAUNCHER.GUEST_SESSION = 0
        LAUNCHER.EXPECT_GUEST_REBOOT = False
        LAUNCHER.JOBS.clear()
        LAUNCHER.load_jobs()
        self.assertEqual(LAUNCHER.current_guest_session(), 1)
        self.assertFalse(LAUNCHER.EXPECT_GUEST_REBOOT)
        self.assertIn("expect_reboot=0", LAUNCHER.consume_guest_resume())
        host_rerun = LAUNCHER.begin_guest_session()
        self.assertIn("guest_session=2", host_rerun)
        self.assertIn("expect_reboot=0", host_rerun)
        self.assertIn("expect_reboot=0", LAUNCHER.consume_guest_resume())
        LAUNCHER.reset_jobs_for_tests()

    def test_git_dirty_ignores_bytecode_artifacts(self) -> None:
        captured: dict[str, list[str]] = {}

        def fake_run(cmd, **_kwargs):
            captured["cmd"] = list(cmd)
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        with mock.patch.object(LAUNCHER.subprocess, "run", side_effect=fake_run):
            dirty = LAUNCHER.git_dirty()
        self.assertIn(":(exclude,glob)**/__pycache__/**", captured["cmd"])
        self.assertIn(":(exclude,glob)**/*.pyc", captured["cmd"])
        self.assertFalse(dirty)

    def test_start_script_scrubs_make_env_and_restarts_only_from_the_host(self) -> None:
        starter = Path(__file__).with_name("start-smros-vm-launcher.sh").read_text()
        makefile = Path(__file__).resolve().parents[1].joinpath("Makefile").read_text()
        self.assertIn("REQUIRED_VERSION=16", starter)
        self.assertIn("-u MAKEFLAGS", starter)
        self.assertIn("-u MAKELEVEL", starter)
        self.assertIn("-u GNUMAKEFLAGS", starter)
        self.assertIn("LC_ALL=C", starter)
        self.assertIn("PYTHONDONTWRITEBYTECODE=1", starter)
        self.assertIn("sys.dont_write_bytecode = True", starter)
        self.assertIn("drain_host_jobs", starter)
        self.assertIn('launcher_action', starter)
        launcher = Path(__file__).with_name("smros-vm-launcher.py").read_text()
        self.assertIn("begin_guest_session", starter)
        self.assertIn("--guest-begin", starter)
        self.assertIn("--expect-reboot", launcher)
        self.assertIn("--resume-query", launcher)
        self.assertIn('fields.get("guest_reset") != "1"', starter)
        self.assertIn('fields.get("reboot_cookie") != "1"', starter)
        self.assertIn("probe_launcher_ready", starter)
        self.assertIn("vm-launcher-restart:", makefile)
        self.assertIn("SMROS_VM_LAUNCHER_RESTART=1", makefile)


class FakeQemuProc:
    def __init__(self, pid: int, returncode: int | None) -> None:
        self.pid = pid
        self._returncode = returncode

    def poll(self) -> int | None:
        return self._returncode


class LaunchRetryTests(unittest.TestCase):
    def test_launcher_retries_early_qemu_exit(self) -> None:
        self.assertGreaterEqual(LAUNCHER.LAUNCHER_VERSION, 10)
        self.assertIn("launch_retry=1", LAUNCHER.launcher_status())
        self.assertGreaterEqual(LAUNCHER.launch_attempts(), 3)

        src = MODULE_PATH.read_text()
        launch_start = src.index("def launch_qemu")
        launch_end = src.index("\ndef stop_qemu")
        body = src[launch_start:launch_end]
        self.assertIn("retrying_launch(", body)
        self.assertIn("launch_attempts()", body)
        self.assertIn("stdin=subprocess.DEVNULL", src)
        self.assertIn("start_new_session=True", src)

        calls = {"n": 0}

        def operation() -> str:
            calls["n"] += 1
            if calls["n"] < 3:
                raise RuntimeError("qemu exited during startup status=0")
            return "OK pid=9\n"

        sleeps: list[float] = []
        result = LAUNCHER.retrying_launch(
            operation, attempts=3, delay_seconds=0.4, sleep=sleeps.append
        )
        self.assertEqual(result, "OK pid=9\n")
        self.assertEqual(calls["n"], 3)
        self.assertEqual(sleeps, [0.4, 0.4])

    def test_wait_for_stable_launch_adopts_still_running_named_qemu(self) -> None:
        log_path = LAUNCHER.ROOT / "target" / "vm-launcher" / "linux-demo.log"
        proc = FakeQemuProc(pid=1, returncode=0)
        with mock.patch.object(LAUNCHER, "qemu_pids_by_name", return_value=[4242]):
            LAUNCHER.wait_for_stable_launch("linux-demo", proc, log_path)

    def test_wait_for_stable_launch_still_fails_when_named_qemu_is_gone(self) -> None:
        log_path = LAUNCHER.ROOT / "target" / "vm-launcher" / "linux-demo.log"
        proc = FakeQemuProc(pid=1, returncode=0)
        with mock.patch.object(LAUNCHER, "qemu_pids_by_name", return_value=[]):
            with self.assertRaises(RuntimeError) as ctx:
                LAUNCHER.wait_for_stable_launch("linux-demo", proc, log_path)
        self.assertIn("status=0", str(ctx.exception))


    def test_run_test_job_retries_nonzero_status(self) -> None:
        fail = subprocess.CompletedProcess(
            args=["make", "ut"], returncode=101, stdout="FAILED\n", stderr=""
        )
        ok = subprocess.CompletedProcess(
            args=["make", "ut"],
            returncode=0,
            stdout="test result: ok. 344 passed\n",
            stderr="",
        )
        with mock.patch.object(LAUNCHER.subprocess, "run", side_effect=[fail, ok]) as run:
            with mock.patch.object(LAUNCHER.time, "sleep"):
                response = LAUNCHER.run_test_job({"job": "ut"})
        self.assertIn("OK job=ut status=0", response)
        self.assertEqual(run.call_count, 2)
        src = MODULE_PATH.read_text()
        self.assertIn("TEST_JOB_LOCK", src)
        self.assertIn("job=", src)
        body_start = src.index("def run_test_job")
        body_end = src.index("\ndef write_test_log")
        body = src[body_start:body_end]
        self.assertNotIn("with LOCK:", body)
        self.assertIn("test_job_attempts()", body)
        self.assertIn("start_new_session=True", body)
        args, kwargs = run.call_args
        self.assertTrue(kwargs.get("start_new_session"))


    def test_start_test_job_accepts_immediately_and_status_polls(self) -> None:
        LAUNCHER.reset_jobs_for_tests()
        started = threading.Event()
        finished = threading.Event()

        def blocking(*args, **kwargs):
            started.set()
            finished.wait(timeout=30)
            return subprocess.CompletedProcess(
                args=["make", "ut"],
                returncode=0,
                stdout="test result: ok. 1 passed\n",
                stderr="",
            )

        with mock.patch.object(LAUNCHER.subprocess, "run", side_effect=blocking):
            response = LAUNCHER.start_test_job({"job": "ut"})
            self.assertIn("accepted=1", response)
            token = [
                field.split("=", 1)[1]
                for field in response.split()
                if field.startswith("token=")
            ][0]
            self.assertTrue(started.wait(timeout=30))
            status = LAUNCHER.test_job_status({"job": "ut", "token": token})
            self.assertIn("running=1", status)
            finished.set()
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                status = LAUNCHER.test_job_status({"job": "ut", "token": token})
                if "status=0" in status:
                    break
                time.sleep(0.01)
            else:
                self.fail(status)
            self.assertIn("OK job=ut status=0", status)

        with self.assertRaises(ValueError):
            LAUNCHER.test_job_status({"job": "it", "token": token})
        with self.assertRaises(ValueError):
            LAUNCHER.test_job_status({"job": "ut", "token": "999999"})
        with self.assertRaises(ValueError):
            LAUNCHER.test_job_status({"token": "not-a-token"})

        src = MODULE_PATH.read_text()
        self.assertIn("SMROS_TEST_STATUS 1", src)
        self.assertIn("response = start_test_job(values)", src)
        self.assertIn("response = test_job_status(values)", src)
        self.assertIn("terminate_process_group(exc.pid)", src)
        self.assertIn("def terminate_process_group(", src)

    def test_verus_missing_toolchain_is_a_failure_not_unavailable(self) -> None:
        with mock.patch.object(LAUNCHER, "verus_toolchain_present", return_value=False):
            response = LAUNCHER.run_test_job({"job": "verus"})
        self.assertIn("ERR job=verus", response)
        self.assertNotIn("status=unavailable", response)
        self.assertIn("VERUS_TOOLCHAIN_MISSING", response)
        self.assertIsNone(LAUNCHER.job_unavailable_reason("verus"))

    def test_summary_prefers_verus_summary_line(self) -> None:
        output = (
            "campaign summary self-test passed\n"
            "VERUS-SUMMARY verified=1 errors=0 harnesses=5/5 files=1 "
            "cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0 "
            "mutation=1/1 signed_off=0 status=PASS\n"
        )
        summary = LAUNCHER.bounded_test_summary(output)
        self.assertTrue(summary.startswith("VERUS-SUMMARY_"))
        self.assertIn("errors=0", summary)
        self.assertIn("uncovered:0", summary)
        self.assertIn("status=PASS", summary)

    def test_run_test_job_reports_timeout_without_passing(self) -> None:
        def expire(*_args, **kwargs):
            expired = subprocess.TimeoutExpired(
                cmd=["make", "it"], timeout=kwargs.get("timeout", 1)
            )
            expired.pid = 4321
            raise expired

        with mock.patch.object(LAUNCHER.subprocess, "run", side_effect=expire):
            with mock.patch.object(LAUNCHER, "terminate_process_group") as kill:
                with mock.patch.object(LAUNCHER.time, "sleep"):
                    with mock.patch.object(LAUNCHER, "test_job_attempts", return_value=1):
                        response = LAUNCHER.run_test_job({"job": "it"})
        self.assertIn("ERR job=it status=timeout", response)
        self.assertNotIn("status=0", response)
        kill.assert_called_once_with(4321)


    def test_truncated_log_keeps_formal_binding(self) -> None:
        tool_path = Path(__file__).with_name("sop-coverage.py")
        spec = importlib.util.spec_from_file_location("sop_coverage_log_binding", tool_path)
        assert spec is not None and spec.loader is not None
        tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool)
        head = "0123456789abcdef0123456789abcdef01234567"
        summary = (
            "VERUS-SUMMARY verified=1 errors=0 files=1 "
            "cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0 "
            "mutation=1/1 signed_off=0 status=PASS"
        )
        binding = f"git_head={head}\ngit_dirty=false\n{summary}\n"
        noise = ("n" * 80 + "\n") * 2600
        noise += "xgit_head=deadbeef\n  git_head=" + ("b" * 40) + "\n"
        large = binding + noise
        encoded = large.encode("utf-8")
        self.assertGreater(len(encoded), LAUNCHER.MAX_TEST_LOG_BYTES)
        tail = encoded[-LAUNCHER.MAX_TEST_LOG_BYTES:]
        self.assertNotIn(b"git_head=" + head.encode(), tail)
        self.assertNotIn(b"git_dirty=false", tail)
        self.assertNotIn(b"VERUS-SUMMARY ", tail)

        def counts(text: str) -> tuple[int, int, int]:
            git_heads = [
                line for line in text.splitlines() if re.fullmatch(r"git_head=[0-9a-fA-F]+", line)
            ]
            dirties = [
                line for line in text.splitlines() if re.fullmatch(r"git_dirty=(?:true|false)", line)
            ]
            summaries = [line for line in text.splitlines() if line.startswith("VERUS-SUMMARY ")]
            return len(git_heads), len(dirties), len(summaries)

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with mock.patch.object(LAUNCHER, "ROOT", root):
                small = "short line\n"
                LAUNCHER.write_test_log("small", small, failed=False)
                small_path = root / "target" / "hermes-tests" / "small.log"
                self.assertEqual(small_path.read_bytes(), small.encode("utf-8"))
                self.assertFalse((root / "target" / "hermes-tests" / "small.fail.log").exists())
                kept = binding
                LAUNCHER.write_test_log("kept", kept, failed=False)
                self.assertEqual(
                    (root / "target" / "hermes-tests" / "kept.log").read_bytes(),
                    kept.encode("utf-8"),
                )
                LAUNCHER.write_test_log("verus", large, failed=True)
            log_path = root / "target" / "hermes-tests" / "verus.log"
            data = log_path.read_bytes()
            self.assertLessEqual(len(data), LAUNCHER.MAX_TEST_LOG_BYTES + 1024)
            self.assertEqual((root / "target" / "hermes-tests" / "verus.fail.log").read_bytes(), data)
            text = data.decode("utf-8")
            self.assertEqual(counts(text), (1, 1, 1))
            self.assertIn("\n# truncated: tail follows\n", text)
            self.assertIn("xgit_head=deadbeef", text)
            matched_heads = [
                line for line in text.splitlines() if re.fullmatch(r"git_head=[0-9a-fA-F]+", line)
            ]
            self.assertNotIn("xgit_head=deadbeef", matched_heads)
            self.assertNotIn("  git_head=" + ("b" * 40), matched_heads)
            parsed = tool.formal_from_log(text, head)
            self.assertEqual(parsed.get("state"), "pass", parsed)
            self.assertNotEqual(parsed.get("reason"), "no-verus-summary")


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Regression tests for the local Hermes smoke/SOP gate scripts.

Synthetic serial logs only; no QEMU. Run: python3 scripts/test-hermes-campaign-gate.py
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CAMPAIGN = ROOT / "scripts" / "run-hermes-campaign.sh"


SUMMARIZER = ROOT / "scripts" / "summarize-hermes-campaign.py"
USAGE_LINE = (
    "       hermes test-all suite=smoke|sop [seed=<n>] [iterations=<positive-n>] "
    "[hostjobs_every=<n>] [vmc=on|off] [policy=rr|rotate] [place=rr|cpu0]"
)


def _load_summarizer():
    import importlib.util

    spec = importlib.util.spec_from_file_location("summarize_hermes_campaign", SUMMARIZER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def synthetic_log(
    suite: str,
    iterations: int,
    every: int,
    banner_suite: str | None = None,
    typed_suite: str | None = None,
    ping_rounds: int | None = None,
    verus: bool | None = None,
    extra: str = "",
) -> str:
    """A passing smp4 cpu0-placement log for `suite`, then one change."""
    summ = _load_summarizer()
    cases = summ.SECTEST_ALL_CASES
    banner_suite = banner_suite or suite
    typed_suite = typed_suite or suite
    policy = "rotate" if suite == "sop" else "rr"
    jobs = (iterations + every - 1) // every
    rounds = iterations if ping_rounds is None else ping_rounds
    lines = [
        "utc=2026-12-11T00:00:00Z",
        "git_head=abc",
        "git_dirty=false",
        "smros_commit=abc",
        "Online CPUs: 4/4",
        *[f"CPU{cpu}: Online" for cpu in range(4)],
        f"smros:/> hermes test-all suite={typed_suite} seed=1 iterations={iterations} "
        f"hostjobs_every={every} vmc=on policy={policy} place=cpu0",
        f"Hermes test-all suite={banner_suite} iterations={iterations} "
        f"hostjobs_every={every} vmc=on policy={policy} place=cpu0",
        "smp cores=4 round=64 threads=8 violations=0 result=PASS",
        "sigstress case=all cpus=4 iters=1000 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS",
        "sched sample workers=8 result=PASS",
        "ipi ping cpu=1 sent=1000 recv=1000 lost=0",
        "SMPSTRESS ok cpus_mask=0x1",
        summ.POSIX_FINAL,
        f"SECTEST SUMMARY pass={cases} fail=0 xfail=0 xpass=0",
        "NOTIFY-GATE SUMMARY attempts=1 late=0 values=1",
        "NOTIFY-GATE CAMPAIGN late=0 threshold=1",
    ]
    if suite == "sop":
        names = ("rr", "edf", "credit", "fair")
        lines += [
            f"Hermes test-all iteration {index + 1}/{iterations} policy={names[index % 4]} "
            "place=cpu0 op=x heap_used=4096"
            for index in range(iterations)
        ]
    lines.append(f"Hermes host-ping rounds={rounds} ok={rounds} fail=0")
    lines += [
        "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 unresolved=0 "
        "timeout=0 launch_errors=0",
        f"Hermes phase sectest phase=done pass={cases} fail=0 xfail=0 xpass=0 ids={cases}/{cases} "
        "undef_pass=1 undef_fail=0 one_pass=1 one_fail=0",
    ]
    if verus is None:
        verus = suite == "sop"
    if verus:
        lines += [
            "Hermes phase verus phase=done pass=1 fail=0 unavailable=0",
            "Host stage PASS VERUS-SUMMARY_verified=1_errors=0_harnesses=5/5_files=1_cov=proved:1,"
            "pending:0,tcb:0,assumed:0,oos:0,uncovered:0_mutation=1/1_signed_off=0_status=PASS",
        ]
    else:
        lines.append("Hermes phase verus phase=skip pass=0 fail=0 unavailable=0")
    if extra:
        lines.append(extra)
    lines += [
        f"Hermes test-all summary native=pass posixtest=1600/1600 fail=0 unresolved=0 timeout=0 "
        f"launch_errors=0 sectest={cases}/0/0/0 random={iterations}/{iterations} op_timeouts=0 "
        f"host-ut={jobs}/0 host-it={jobs}/0 shm-mode=pass overall=PASS",
        "Hermes test-all result: PASS",
    ]
    return "\n".join(lines) + "\n"


def run_summarizer(log_text: str, iterations: int, *extra: str) -> subprocess.CompletedProcess:
    with tempfile.TemporaryDirectory() as tmp:
        log = Path(tmp) / "serial.log"
        log.write_text(log_text, encoding="utf-8")
        # Host coverage lives in post-guest.log, never in the guest serial.
        # The run directory name must match the line's run= field.
        post = Path(tmp) / "post-guest.log"
        if "suite=sop" in log_text:
            post.write_text(
                "SOP-COVERAGE ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS "
                "log=target/coverage/sop/fixture/coverage.log "
                "report=target/coverage/sop/fixture/coverage.md "
                f"head=abc1234 dirty=false run={Path(tmp).name}\n",
                encoding="utf-8",
            )
            extra = ("--post-guest", str(post), *extra)
        return subprocess.run(
            [sys.executable, str(SUMMARIZER), "--profile", "smp4", "--iterations", str(iterations),
             "--allow-cpu0-only", *extra, str(log)],
            cwd=ROOT,
            env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"},
            capture_output=True,
            text=True,
            timeout=120,
        )


def run_check_log(log_text: str, *extra: str, env: dict | None = None) -> subprocess.CompletedProcess:
    with tempfile.TemporaryDirectory() as tmp:
        log = Path(tmp) / "serial.log"
        log.write_text(log_text, encoding="utf-8")
        run_env = dict(os.environ)
        for key in ("SMROS_HERMES_PROFILE", "SMROS_HERMES_ITERATIONS", "SMROS_HERMES_SEED", "SMROS_HERMES_SUITE"):
            run_env.pop(key, None)
        run_env["PYTHONDONTWRITEBYTECODE"] = "1"
        if env:
            run_env.update(env)
        return subprocess.run(
            ["bash", str(CAMPAIGN), "--check-log", "smp4", "10", "seed", str(log), *extra],
            cwd=ROOT,
            env=run_env,
            capture_output=True,
            text=True,
            timeout=120,
        )


class CheckLogTests(unittest.TestCase):
    def test_check_log_runs_the_summarizer(self):
        # M1: a lone PASS result line must not pass --check-log.
        done = run_check_log("Hermes test-all result: PASS\n")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("campaign summary rejected", done.stderr)

    def test_check_log_profile_survives_environment_defaults(self):
        done = run_check_log("Hermes test-all result: PASS\n", env={"SMROS_HERMES_ITERATIONS": "100"})
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)


class SuiteTests(unittest.TestCase):
    """B1 on 6362ced: the suite comes from the guest banner, must match the
    typed command and --suite, and pins iterations / hostjobs_every / pings."""

    def assert_pass(self, done):
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def assert_reject(self, done, problem):
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn(problem, done.stderr)

    def test_spec_smoke_and_sop_logs_pass(self):
        self.assert_pass(run_summarizer(synthetic_log("smoke", 10, 1), 10, "--suite", "smoke"))
        self.assert_pass(run_summarizer(synthetic_log("sop", 10000, 50), 10000, "--suite", "sop"))

    def test_usage_text_does_not_exempt_sop_from_verus(self):
        text = synthetic_log("sop", 10000, 50, verus=False, extra=USAGE_LINE)
        self.assert_reject(run_summarizer(text, 10000), "verus")

    def test_guest_banner_without_a_suite_is_rejected(self):
        text = synthetic_log("sop", 10000, 50, banner_suite="none")
        self.assert_reject(run_summarizer(text, 10000), "suite-unnamed")

    def test_guest_banner_must_match_typed_command(self):
        text = synthetic_log("sop", 10000, 50, banner_suite="smoke")
        self.assert_reject(run_summarizer(text, 10000), "suite-mismatch")

    def test_declared_suite_must_match_guest_banner(self):
        text = synthetic_log("smoke", 10, 1)
        self.assert_reject(run_summarizer(text, 10, "--suite", "sop"), "suite-mismatch")

    def test_smoke_is_exactly_ten_rounds(self):
        self.assert_reject(run_summarizer(synthetic_log("smoke", 1, 1), 1), "smoke-iterations")

    def test_sop_host_jobs_every_is_fifty(self):
        text = synthetic_log("sop", 10000, 10000)
        self.assert_reject(run_summarizer(text, 10000), "sop-hostjobs-every")

    def test_host_ping_rounds_equal_iterations(self):
        text = synthetic_log("sop", 10000, 50, ping_rounds=5)
        self.assert_reject(run_summarizer(text, 10000), "host-ping")

    def test_check_log_cross_checks_the_suite_argument(self):
        env = {"SMROS_HERMES_ALLOW_CPU0_ONLY": "1"}
        good = run_check_log(synthetic_log("smoke", 10, 1), "smoke", env=env)
        self.assertEqual(good.returncode, 0, good.stdout + good.stderr)
        bad = run_check_log(synthetic_log("smoke", 10, 1), "sop", env=env)
        self.assertNotEqual(bad.returncode, 0, bad.stdout + bad.stderr)
        self.assertIn("suite-mismatch", bad.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)

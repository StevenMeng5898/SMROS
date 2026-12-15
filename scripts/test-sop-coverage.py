#!/usr/bin/env python3
"""Host tests for make sop-coverage and the SOP summarizer coverage gate.

No llvm-cov and no QEMU. Fixtures live in scripts/testdata/sop-coverage/.
"""

from __future__ import annotations

import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
TOOL = ROOT / "scripts" / "sop-coverage.py"
SUMMARIZER = ROOT / "scripts" / "summarize-hermes-campaign.py"
FIXTURE = ROOT / "scripts" / "testdata" / "sop-coverage"
SUMMARY_RE = re.compile(
    r"^SOP-COVERAGE ut=(\S+) it=(\S+) st=(\S+) formal=(\S+) status=(PASS|FAIL) "
    r"log=(\S+) report=(\S+)$"
)
PASS_LINE = (
    "SOP-COVERAGE ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS "
    "log=target/coverage/sop/fixture/coverage.log "
    "report=target/coverage/sop/fixture/coverage.md"
)


def load_summarizer():
    spec = importlib.util.spec_from_file_location("summarize_hermes_campaign", SUMMARIZER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def run_tool(extra: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(TOOL), "--no-llvm", "--head", "abc", *extra],
        cwd=ROOT,
        env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1", "SMROS_SOP_COVERAGE_FORBID_QEMU": "1"},
        capture_output=True,
        text=True,
        timeout=60,
    )


def pass_args(out: Path, formal: Path | None = None, run: Path | None = None, ut: Path | None = None, it: Path | None = None) -> list[str]:
    formal = formal or (FIXTURE / "pass" / "formal.txt")
    run = run or (FIXTURE / "pass" / "run")
    ut = ut or (FIXTURE / "pass" / "ut.json")
    it = it or (FIXTURE / "pass" / "it.json")
    return [
        "--ut-json",
        str(ut),
        "--it-json",
        str(it),
        "--formal-log",
        str(formal),
        "--run-dir",
        str(run),
        "--out-dir",
        str(out),
    ]


def final_line(stdout: str) -> str:
    lines = [line for line in stdout.splitlines() if line.startswith("SOP-COVERAGE ut=")]
    if len(lines) != 1:
        raise AssertionError(f"expected one final SOP-COVERAGE line, got {lines!r}\n{stdout}")
    return lines[0]


class SopCoverageToolTests(unittest.TestCase):
    def test_gc_sopcov_1_all_four_pass(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_tool(pass_args(Path(tmp)))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            line = final_line(done.stdout)
            match = SUMMARY_RE.fullmatch(line)
            self.assertIsNotNone(match, line)
            self.assertEqual(match.group(1), "90.0%")
            self.assertEqual(match.group(2), "80.0%")
            self.assertEqual(match.group(3), "100.0%")
            self.assertEqual(match.group(4), "66.7%")
            self.assertEqual(match.group(5), "PASS")
            self.assertTrue(done.stdout.splitlines()[-1].startswith("SOP-COVERAGE ut="))
            for kind in ("UT", "IT", "ST", "FORMAL"):
                self.assertIn(f"SOP-COVERAGE-{kind} ", done.stdout)
            self.assertIn("note=not-guest-kernel-line-coverage", done.stdout)
            self.assertIn("st_cases=1725/1725", done.stdout)
            self.assertIn("st_syscalls=1/", done.stdout)
            self.assertIn("SOP coverage verus ", done.stdout)
            report = Path(match.group(7))
            log = Path(match.group(6))
            self.assertTrue(report.is_file(), report)
            self.assertTrue(log.is_file(), log)
            self.assertIn(line, log.read_text(encoding="utf-8"))
            self.assertTrue((report.parent / "coverage.json").is_file())

    def test_each_missing_class_fails(self):
        cases = {
            "ut": ["--it-json", str(FIXTURE / "pass" / "it.json")],
            "it": ["--ut-json", str(FIXTURE / "pass" / "ut.json")],
            "st": [
                "--ut-json",
                str(FIXTURE / "pass" / "ut.json"),
                "--it-json",
                str(FIXTURE / "pass" / "it.json"),
                "--formal-log",
                str(FIXTURE / "pass" / "formal.txt"),
            ],
            "formal": [
                "--ut-json",
                str(FIXTURE / "pass" / "ut.json"),
                "--it-json",
                str(FIXTURE / "pass" / "it.json"),
                "--run-dir",
                str(FIXTURE / "pass" / "run"),
            ],
        }
        for name, partial in cases.items():
            with tempfile.TemporaryDirectory() as tmp:
                done = run_tool([*partial, "--out-dir", tmp])
            self.assertNotEqual(done.returncode, 0, name + "\n" + done.stdout + done.stderr)
            line = final_line(done.stdout)
            self.assertIn("status=FAIL", line, name)
            self.assertIn(f"{name}=missing", line, name)

    def test_post_guest_absent_makes_st_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_tool(
                pass_args(Path(tmp), run=FIXTURE / "run-no-post")
            )
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("st=missing", final_line(done.stdout))

    def test_verus_fail_is_formal_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_tool(pass_args(Path(tmp), formal=FIXTURE / "formal-fail.txt"))
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        line = final_line(done.stdout)
        self.assertIn("formal=FAIL", line)
        self.assertNotIn("formal=missing", line)
        self.assertIn("status=FAIL", line)
        self.assertIn("SOP-COVERAGE-FORMAL formal=FAIL", done.stdout)

    def test_oos_is_outside_the_denominator(self):
        with tempfile.TemporaryDirectory() as high_dir, tempfile.TemporaryDirectory() as zero_dir:
            high = run_tool(pass_args(Path(high_dir), formal=FIXTURE / "formal-oos-high.txt"))
            zero = run_tool(pass_args(Path(zero_dir), formal=FIXTURE / "formal-oos-zero.txt"))
        self.assertEqual(high.returncode, 0, high.stdout + high.stderr)
        self.assertEqual(zero.returncode, 0, zero.stdout + zero.stderr)
        self.assertIn("formal=50.0%", final_line(high.stdout))
        self.assertIn("formal=50.0%", final_line(zero.stdout))
        self.assertIn("oos:9", high.stdout)
        self.assertIn("oos:0", zero.stdout)

    def test_formal_log_commit_mismatch_is_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_tool(pass_args(Path(tmp), formal=FIXTURE / "formal-stale.txt"))
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("formal=missing", final_line(done.stdout))
        self.assertIn("rerun make verus", done.stderr)

    def test_ut_below_floor_fails_without_hiding_the_number(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_tool(pass_args(Path(tmp), ut=FIXTURE / "low-ut.json"))
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        line = final_line(done.stdout)
        self.assertIn("ut=50.0%", line)
        self.assertIn("status=FAIL", line)
        self.assertIn("floor_status=FAIL", done.stdout)

    def test_st_parses_real_run_directory_lines(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_tool(pass_args(Path(tmp)))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertIn("posixtest=1600/1600", done.stdout)
            self.assertIn("sectest=106/106", done.stdout)
            self.assertIn("guest=16/16", done.stdout)
            self.assertIn("post_guest=el0:PASS,skt:PASS,st:PASS", done.stdout)
            payload = json.loads((Path(tmp) / "coverage.json").read_text(encoding="utf-8"))
        self.assertEqual(payload["st"]["cases_passed"], 1725)
        self.assertGreater(payload["st"]["syscalls_registered"], 0)
        self.assertEqual(payload["st"]["syscalls_hit"], 1)
        self.assertEqual(payload["st"]["note"], "not-guest-kernel-line-coverage")


class SummarizerCoverageTests(unittest.TestCase):
    def test_gc_sopcov_2_missing_coverage_rejects_sop_pass(self):
        summary = load_summarizer()
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        _rendered, problems = summary.summarize(text, text.encode())
        self.assertIn("coverage-missing", problems)
        failed = text + (
            "SOP-COVERAGE ut=90.0% it=90.0% st=90.0% formal=FAIL status=FAIL "
            "log=coverage.log report=coverage.md\n"
        )
        _rendered, fail_problems = summary.summarize(failed, failed.encode())
        self.assertIn("coverage-missing", fail_problems)

    def test_gc_sopcov_3_smoke_ignores_missing_coverage(self):
        summary = load_summarizer()
        text = (
            summary._passing_serial()
            + "Hermes test-all suite=smoke iterations=10 hostjobs_every=1 vmc=on policy=rr\n"
        )
        _rendered, problems = summary.summarize(text, text.encode())
        self.assertNotIn("coverage-missing", problems)
        self.assertEqual(problems, [])

    def test_sop_pass_line_is_printed_and_accepted(self):
        summary = load_summarizer()
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n" + PASS_LINE + "\n"
        rendered, problems = summary.summarize(text, text.encode())
        self.assertNotIn("coverage-missing", problems)
        self.assertIn(
            "Hermes test-all coverage ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS",
            rendered,
        )

    def test_sop_coverage_in_post_guest_log_counts(self):
        summary = load_summarizer()
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        _rendered, problems = summary.summarize(text, text.encode(), post_guest_text=PASS_LINE + "\n")
        self.assertNotIn("coverage-missing", problems)


if __name__ == "__main__":
    unittest.main(verbosity=2)

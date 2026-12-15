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
import time
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
TOOL = ROOT / "scripts" / "sop-coverage.py"
SUMMARIZER = ROOT / "scripts" / "summarize-hermes-campaign.py"
FIXTURE = ROOT / "scripts" / "testdata" / "sop-coverage"
SUMMARY_RE = re.compile(
    r"^SOP-COVERAGE ut=(\S+) it=(\S+) st=(\S+) formal=(\S+) status=(PASS|FAIL) "
    r"log=(\S+) report=(\S+) head=(\S+) dirty=(true|false) run=(\S+)$"
)
PASS_LINE = (
    "SOP-COVERAGE ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS "
    "log=target/coverage/sop/fixture/coverage.log "
    "report=target/coverage/sop/fixture/coverage.md "
    "head=abc1234 dirty=false run=fixture"
)


def load_summarizer():
    spec = importlib.util.spec_from_file_location("summarize_hermes_campaign", SUMMARIZER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def repo_head() -> str:
    done = subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    )
    return done.stdout.strip()


def bind_fixture(path: Path, head: str) -> str:
    """Rewrite fixture git_head=abc to the live HEAD. Other heads stay as mismatches."""
    text = path.read_text(encoding="utf-8")
    return text.replace("git_head=abc", f"git_head={head}").replace("head=abc", f"head={head}")


def stage_run(src: Path, dest: Path, head: str) -> None:
    """Copy the tracked .txt fixture into the serial.log name the tool reads.

    A directory that already has serial.log was staged by the caller (a
    functional-failure or tracker variant). Leave those bytes alone.
    """
    dest.mkdir(parents=True, exist_ok=True)
    if (src / "serial.log").is_file() or (src / "post-guest.log").is_file():
        for name in ("serial.log", "post-guest.log"):
            origin = src / name
            if origin.is_file():
                (dest / name).write_text(origin.read_text(encoding="utf-8"), encoding="utf-8")
        return
    for tracked, produced in (("serial.txt", "serial.log"), ("post-guest.txt", "post-guest.log")):
        origin = src / tracked
        if origin.is_file():
            (dest / produced).write_text(bind_fixture(origin, head), encoding="utf-8")


def stage_formal(src: Path, dest: Path, head: str) -> None:
    dest.write_text(bind_fixture(src, head), encoding="utf-8")


def run_tool(extra: list[str], tool: Path | None = None, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(tool or TOOL), "--no-llvm", *extra],
        cwd=cwd or ROOT,
        env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"},
        capture_output=True,
        text=True,
        timeout=60,
    )


def pass_args(out: Path, formal: Path | None = None, run: Path | None = None, ut: Path | None = None, it: Path | None = None) -> list[str]:
    """Stage fixtures bound to the live HEAD. `out` is the coverage directory."""
    head = repo_head()
    staged = out / "staged"
    staged.mkdir(parents=True, exist_ok=True)
    formal_src = formal or (FIXTURE / "pass" / "formal.txt")
    run_src = run or (FIXTURE / "pass" / "run")
    formal_path = staged / "formal.txt"
    run_path = staged / run_src.name
    stage_formal(formal_src, formal_path, head)
    stage_run(run_src, run_path, head)
    ut = ut or (FIXTURE / "pass" / "ut.json")
    it = it or (FIXTURE / "pass" / "it.json")
    return [
        "--ut-json",
        str(ut),
        "--it-json",
        str(it),
        "--formal-log",
        str(formal_path),
        "--run-dir",
        str(run_path),
        "--out-dir",
        str(out / "out"),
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
            # status stays PASS on a dirty development tree. The line still
            # records dirty=, and the summarizer refuses dirty=true.
            self.assertEqual(match.group(5), "PASS")
            porcelain = subprocess.run(
                ["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True, check=False
            ).stdout.strip()
            self.assertEqual(match.group(9), "false" if porcelain == "" else "true")
            self.assertTrue(match.group(10))
            self.assertTrue(any(line.startswith("SOP-COVERAGE ut=") for line in done.stdout.splitlines()))
            for kind in ("UT", "IT", "ST", "FORMAL"):
                self.assertIn(f"SOP-COVERAGE-{kind} ", done.stdout)
            self.assertIn("note=not-guest-kernel-line-coverage", done.stdout)
            self.assertIn("st_cases=1725/1725", done.stdout)
            self.assertIn("st_syscalls=unmeasured reason=no-syscall-trace", done.stdout)
            self.assertIn("suite=sop", done.stdout)
            self.assertIn("iterations=10000", done.stdout)
            self.assertIn("st_status=PASS", done.stdout)
            self.assertIn("formal_cbmc=missing reason=", done.stdout)
            self.assertIn("SOP coverage verus ", done.stdout)
            report = Path(match.group(7))
            log = Path(match.group(6))
            self.assertTrue(report.is_file(), report)
            self.assertTrue(log.is_file(), log)
            self.assertIn(line, log.read_text(encoding="utf-8"))
            self.assertTrue((report.parent / "coverage.json").is_file())
            self.assertEqual(match.group(8), repo_head())

    def test_each_missing_class_fails(self):
        head = repo_head()
        with tempfile.TemporaryDirectory() as base:
            base_path = Path(base)
            formal = base_path / "formal.txt"
            run = base_path / "run"
            stage_formal(FIXTURE / "pass" / "formal.txt", formal, head)
            stage_run(FIXTURE / "pass" / "run", run, head)
            cases = {
                "ut": ["--it-json", str(FIXTURE / "pass" / "it.json"), "--formal-log", str(formal), "--run-dir", str(run)],
                "it": ["--ut-json", str(FIXTURE / "pass" / "ut.json"), "--formal-log", str(formal), "--run-dir", str(run)],
                "st": [
                    "--ut-json",
                    str(FIXTURE / "pass" / "ut.json"),
                    "--it-json",
                    str(FIXTURE / "pass" / "it.json"),
                    "--formal-log",
                    str(formal),
                ],
                "formal": [
                    "--ut-json",
                    str(FIXTURE / "pass" / "ut.json"),
                    "--it-json",
                    str(FIXTURE / "pass" / "it.json"),
                    "--run-dir",
                    str(run),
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
        self.assertNotIn("formal=missing", final_line(high.stdout))
        self.assertNotIn("formal=missing", final_line(zero.stdout))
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
            payload = json.loads((Path(tmp) / "out" / "coverage.json").read_text(encoding="utf-8"))
        self.assertEqual(payload["st"]["cases_passed"], 1725)
        self.assertEqual(payload["st"]["st_syscalls"], "unmeasured")
        self.assertEqual(payload["st"]["note"], "not-guest-kernel-line-coverage")
        self.assertIn("git_dirty", payload)


    def test_gc_sopcov_4_source_reasons(self):
        spec = importlib.util.spec_from_file_location("sop_coverage_reasons", TOOL)
        tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool)
        sectest_n, posix_n, sop_iterations = tool.read_registered_counts()
        head = repo_head()
        base = bind_fixture(FIXTURE / "pass" / "run" / "serial.txt", head)
        post = bind_fixture(FIXTURE / "pass" / "run" / "post-guest.txt", head)

        def reason_of(serial: str, post_text: str = post) -> str:
            parsed = tool.parse_st(
                serial, post_text, set(), head, sectest_n, posix_n, sop_iterations
            )
            return parsed.get("reason") or ""

        self.assertEqual(reason_of(base.replace(f"git_head={head}", "git_head=deadbee")), "commit-mismatch")
        self.assertEqual(
            reason_of(base.replace(f"git_head={head}\ngit_dirty=false", f"git_head={head}-dirty\ngit_dirty=true")),
            "dirty",
        )
        self.assertEqual(
            reason_of(base.replace("suite=sop iterations=10000", "suite=smoke iterations=10")),
            "suite-not-sop",
        )
        self.assertEqual(reason_of(base.replace("iterations=10000", "iterations=10")), "iterations")
        self.assertEqual(
            reason_of(base.replace("pass=106", "pass=103").replace("ids=106/106", "ids=103/103")),
            "sectest-count",
        )
        self.assertEqual(
            reason_of(base.replace("selected=1600 pass=1600", "selected=1599 pass=1599")),
            "posix-count",
        )
        self.assertEqual(reason_of(""), "no-serial")
        self.assertEqual(reason_of(base, ""), "post-guest-missing")

    def test_gc_sopcov_4_functional_keeps_the_number(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            derived = base / "derived"
            stage_run(FIXTURE / "pass" / "run", derived, repo_head())
            post = (derived / "post-guest.log").read_text(encoding="utf-8")
            (derived / "post-guest.log").write_text(
                post.replace("Post-guest stage st PASS", "Post-guest stage st FAIL"),
                encoding="utf-8",
            )
            done = run_tool(pass_args(base, run=derived))
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("st_status=FAIL", done.stdout)
        self.assertNotIn("st=missing", final_line(done.stdout))
        self.assertIn("status=FAIL", final_line(done.stdout))

    def test_gc_sopcov_4_tracker_measures_syscalls(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            derived = base / "derived"
            stage_run(FIXTURE / "pass" / "run", derived, repo_head())
            serial = (derived / "serial.log").read_text(encoding="utf-8")
            (derived / "serial.log").write_text(
                serial + "PosixCoverageTracker tests=1/1 api=read\n",
                encoding="utf-8",
            )
            done = run_tool(pass_args(base, run=derived))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("st_syscalls=1/", done.stdout)
        self.assertNotIn("st_syscalls=unmeasured", done.stdout)

    def test_gc_sopcov_5_no_run_dir_and_no_fallback(self):
        done = run_tool(["--no-llvm"])
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("hermes test-all sop", done.stderr)
        source = TOOL.read_text(encoding="utf-8")
        self.assertNotIn("/home/" + "gr", source)
        self.assertNotIn("qemu_fallback", source)
        self.assertNotIn("REHEARSAL_DONE", source)
        self.assertNotIn('args["qemu_fallback"]', source)
        self.assertIn("--qemu-fallback was removed", source)
        rejected = run_tool(["--qemu-fallback"])
        self.assertNotEqual(rejected.returncode, 0)

    def test_gc_sopcov_6_launcher_stale_log(self):
        spec = importlib.util.spec_from_file_location("sop_coverage_tool", TOOL)
        tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool)
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "sop-coverage.log"
            log.write_text(
                "SOP-COVERAGE ut=90.0% it=80.0% st=100.0% formal=66.7% status=PASS "
                "log=old report=old head=abc dirty=false run=old\n"
            )
            tool.LAUNCHER_JOB_LOG = log
            # mtime older than the request, and the nonce will not match
            os.utime(log, (1, 1))
            self.assertFalse(
                tool.launcher_log_is_fresh(log.read_text(), "freshnonce", "abc", "run", time.time())
            )
            line = tool.explicit_fail_line("nonce", "abc", "run")
            self.assertIn("status=FAIL", line)
            self.assertNotIn("status=PASS", line)

    def test_gc_sopcov_6_replay_record_rc(self):
        replay = (ROOT / "scripts" / "smros-shell-replay.py").read_text(encoding="utf-8")
        record = (ROOT / "scripts" / "smros-shell-record.py").read_text(encoding="utf-8")
        campaign = (ROOT / "scripts" / "run-hermes-campaign.sh").read_text(encoding="utf-8")
        for name, text in (("replay", replay), ("record", record), ("campaign", campaign)):
            self.assertIn("reason=rc", text, name)
            self.assertIn("status=FAIL", text, name)

    def test_gc_sopcov_7_it_command(self):
        spec = importlib.util.spec_from_file_location("sop_coverage_it", TOOL)
        tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool)
        seen = {}

        def fake_run(cmd, **kwargs):
            seen["cmd"] = cmd
            class Done:
                returncode = 1
                stdout = ""
                stderr = "stopped"
            return Done()

        original = tool.subprocess.run
        tool.subprocess.run = fake_run
        try:
            with tempfile.TemporaryDirectory() as tmp:
                with open(os.devnull, "w", encoding="utf-8") as sink:
                    tool.run_llvm("it", Path(tmp) / "it.json", sink)
        finally:
            tool.subprocess.run = original
        cmd = seen["cmd"]
        joined = " ".join(cmd)
        self.assertIn("--test", cmd)
        self.assertIn("*", cmd)
        self.assertNotIn("--tests", cmd)
        self.assertNotIn("--lib", cmd)
        self.assertNotIn("--tests", joined)

    def test_gc_sopcov_8_formal_strict(self):
        with tempfile.TemporaryDirectory() as tmp:
            lied = run_tool(pass_args(Path(tmp), formal=FIXTURE / "formal-errors-lie.txt"))
            bare = run_tool(pass_args(Path(tmp), formal=FIXTURE / "formal-no-dirty.txt"))
            dirty = run_tool(pass_args(Path(tmp), formal=FIXTURE / "formal-dirty.txt"))
        self.assertNotEqual(lied.returncode, 0, lied.stdout + lied.stderr)
        self.assertIn("formal=FAIL", final_line(lied.stdout))
        self.assertNotEqual(bare.returncode, 0)
        self.assertIn("formal=missing reason=no-git-dirty", bare.stdout)
        self.assertNotEqual(dirty.returncode, 0)
        self.assertIn("formal=missing reason=dirty", dirty.stdout)
        spec = importlib.util.spec_from_file_location("sop_coverage_rows", TOOL)
        tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool)
        rows = tool.verus_file_rows(
            "- `target/generated.rs`\n  - 已证明\n"
            "- `third_party/foo.rs`\n  - 已证明\n"
            "- `src/syscall/a.rs`\n  - 已证明\n"
            "- `verification/syscall/b.rs`\n  - 待证明\n"
        )
        self.assertEqual(rows, [("src/syscall", 1, 1), ("verification/syscall", 0, 1)])


class SummarizerCoverageTests(unittest.TestCase):
    def test_gc_sopcov_2_missing_coverage_rejects_sop_pass(self):
        summary = load_summarizer()
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        _rendered, problems = summary.summarize(text, text.encode(), run_dir="runs/fixture")
        self.assertIn("coverage-missing", problems)
        failed = (
            "SOP-COVERAGE ut=90.0% it=90.0% st=90.0% formal=FAIL status=FAIL "
            "log=coverage.log report=coverage.md head=abc dirty=false run=fixture\n"
        )
        _rendered, fail_problems = summary.summarize(
            text, text.encode(), post_guest_text=failed, run_dir="runs/fixture"
        )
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
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        rendered, problems = summary.summarize(
            text, text.encode(), post_guest_text=PASS_LINE + "\n", run_dir="target/pty-runs/fixture"
        )
        self.assertNotIn("coverage-missing", problems)
        self.assertIn(
            "Hermes test-all coverage ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS",
            rendered,
        )

    def test_sop_coverage_in_post_guest_log_counts(self):
        summary = load_summarizer()
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        _rendered, problems = summary.summarize(
            text, text.encode(), post_guest_text=PASS_LINE + "\n", run_dir="target/pty-runs/fixture"
        )
        self.assertNotIn("coverage-missing", problems)

    def test_gc_sopcov_6_stale_and_forged_lines(self):
        summary = load_summarizer()
        text = summary._passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        forged = text + PASS_LINE + "\n"
        _rendered, problems = summary.summarize(forged, forged.encode(), run_dir="runs/fixture")
        self.assertIn("coverage-missing", problems)
        stale = PASS_LINE.replace("head=abc1234", "head=bbbbbbb")
        _rendered, stale_problems = summary.summarize(
            text, text.encode(), post_guest_text=stale + "\n", run_dir="runs/fixture"
        )
        self.assertIn("coverage-missing", stale_problems)
        wrong_run = PASS_LINE.replace("run=fixture", "run=other")
        _rendered, run_problems = summary.summarize(
            text, text.encode(), post_guest_text=wrong_run + "\n", run_dir="runs/fixture"
        )
        self.assertIn("coverage-missing", run_problems)
        dirty = PASS_LINE.replace("dirty=false", "dirty=true")
        _rendered, dirty_problems = summary.summarize(
            text, text.encode(), post_guest_text=dirty + "\n", run_dir="runs/fixture"
        )
        self.assertIn("coverage-missing", dirty_problems)


if __name__ == "__main__":
    unittest.main(verbosity=2)

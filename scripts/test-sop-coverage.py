#!/usr/bin/env python3
"""Host tests for make sop-coverage and the SOP summarizer coverage gate.

No llvm-cov and no QEMU. Fixtures live in scripts/testdata/sop-coverage/.
"""

from __future__ import annotations

import ast
import contextlib
import importlib.util
import io
import json
import os
import re
import shutil
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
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
_CHECKOUT_LOG = ROOT / "target" / "hermes-tests" / "sop-coverage.log"
_CHECKOUT_LOG_BEFORE: tuple | None = None


def setUpModule() -> None:
    global _CHECKOUT_LOG_BEFORE
    if _CHECKOUT_LOG.is_file():
        _CHECKOUT_LOG_BEFORE = (
            "file",
            _CHECKOUT_LOG.stat().st_mtime_ns,
            _CHECKOUT_LOG.read_bytes(),
        )
    else:
        _CHECKOUT_LOG_BEFORE = ("absent",)


def tearDownModule() -> None:
    assert _CHECKOUT_LOG_BEFORE is not None
    if _CHECKOUT_LOG_BEFORE[0] == "absent":
        if _CHECKOUT_LOG.exists():
            raise AssertionError("checkout sop-coverage.log was created")
        return
    _kind, mtime, data = _CHECKOUT_LOG_BEFORE
    if (not _CHECKOUT_LOG.is_file()) or _CHECKOUT_LOG.stat().st_mtime_ns != mtime or _CHECKOUT_LOG.read_bytes() != data:
        raise AssertionError("checkout sop-coverage.log changed")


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


class ToolResult:
    def __init__(self, returncode: int, stdout: str, stderr: str) -> None:
        self.returncode = returncode
        self.stdout = stdout
        self.stderr = stderr


def load_tool(path: Path = TOOL, name: str | None = None):
    module_name = name or f"sop_coverage_{time.time_ns()}"
    spec = importlib.util.spec_from_file_location(module_name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def run_bound(
    out: Path,
    formal: Path | None = None,
    run: Path | None = None,
    ut: Path | None = None,
    it: Path | None = None,
    omit: tuple[str, ...] = (),
) -> ToolResult:
    """Call execute() with parsed paths. The CLI no longer accepts coverage JSON."""
    head = repo_head()
    staged = out / "staged"
    staged.mkdir(parents=True, exist_ok=True)
    formal_src = formal or (FIXTURE / "pass" / "formal.txt")
    run_src = run or (FIXTURE / "pass" / "run")
    formal_path = staged / "formal.txt"
    run_path = staged / run_src.name
    stage_formal(formal_src, formal_path, head)
    stage_run(run_src, run_path, head)
    args = {
        "run_dir": str(run_path),
        "formal_log": str(formal_path),
        "ut_json": str(ut or (FIXTURE / "pass" / "ut.json")),
        "it_json": str(it or (FIXTURE / "pass" / "it.json")),
        "out_dir": str(out / "out"),
        "no_llvm": True,
    }
    for key in omit:
        args.pop(key, None)
    tool = load_tool()
    stdout = io.StringIO()
    stderr = io.StringIO()
    with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
        code = tool.execute(args)
    return ToolResult(code, stdout.getvalue(), stderr.getvalue())


def final_line(stdout: str) -> str:
    lines = [line for line in stdout.splitlines() if line.startswith("SOP-COVERAGE ut=")]
    if len(lines) != 1:
        raise AssertionError(f"expected one final SOP-COVERAGE line, got {lines!r}\n{stdout}")
    return lines[0]


class SopCoverageToolTests(unittest.TestCase):
    def test_gc_sopcov_1_all_four_pass(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_bound(Path(tmp))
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
        with tempfile.TemporaryDirectory() as base:
            base_path = Path(base)
            empty = base_path / "empty-run"
            empty.mkdir()
            cases = (
                ("ut", {"omit": ("ut_json",)}),
                ("it", {"omit": ("it_json",)}),
                ("st", {"run": empty}),
                ("formal", {"omit": ("formal_log",)}),
            )
            for name, kwargs in cases:
                done = run_bound(base_path / name, **kwargs)
                self.assertNotEqual(done.returncode, 0, name + "\n" + done.stdout + done.stderr)
                line = final_line(done.stdout)
                self.assertIn("status=FAIL", line, name)
                self.assertIn(f"{name}=missing", line, name)

    def test_post_guest_absent_makes_st_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_bound(Path(tmp), run=FIXTURE / "run-no-post")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("st=missing", final_line(done.stdout))

    def test_verus_fail_is_formal_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_bound(Path(tmp), formal=FIXTURE / "formal-fail.txt")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        line = final_line(done.stdout)
        self.assertIn("formal=FAIL", line)
        self.assertNotIn("formal=missing", line)
        self.assertIn("status=FAIL", line)
        self.assertIn("SOP-COVERAGE-FORMAL formal=FAIL", done.stdout)

    def test_oos_is_outside_the_denominator(self):
        with tempfile.TemporaryDirectory() as high_dir, tempfile.TemporaryDirectory() as zero_dir:
            high = run_bound(Path(high_dir), formal=FIXTURE / "formal-oos-high.txt")
            zero = run_bound(Path(zero_dir), formal=FIXTURE / "formal-oos-zero.txt")
        self.assertNotIn("formal=missing", final_line(high.stdout))
        self.assertNotIn("formal=missing", final_line(zero.stdout))
        self.assertIn("formal=50.0%", final_line(high.stdout))
        self.assertIn("formal=50.0%", final_line(zero.stdout))
        self.assertIn("oos:9", high.stdout)
        self.assertIn("oos:0", zero.stdout)

    def test_formal_log_commit_mismatch_is_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_bound(Path(tmp), formal=FIXTURE / "formal-stale.txt")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("formal=missing", final_line(done.stdout))
        self.assertIn("rerun make verus", done.stderr)

    def test_ut_below_floor_fails_without_hiding_the_number(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_bound(Path(tmp), ut=FIXTURE / "low-ut.json")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        line = final_line(done.stdout)
        self.assertIn("ut=50.0%", line)
        self.assertIn("status=FAIL", line)
        self.assertIn("floor_status=FAIL", done.stdout)

    def test_st_parses_real_run_directory_lines(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = run_bound(Path(tmp))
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
            done = run_bound(base, run=derived)
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("st_status=FAIL", done.stdout)
        self.assertNotIn("st=missing", final_line(done.stdout))
        self.assertIn("status=FAIL", final_line(done.stdout))

    def test_gc_sopcov_4_functional_counts_keep_the_number(self):
        tool = load_tool()
        sectest_n, posix_n, sop_iterations = tool.read_registered_counts()
        head = repo_head()
        base = bind_fixture(FIXTURE / "pass" / "run" / "serial.txt", head)
        post = bind_fixture(FIXTURE / "pass" / "run" / "post-guest.txt", head)
        short = base.replace("selected=1600 pass=1600", "selected=1600 pass=1599")
        parsed = tool.parse_st(short, post, set(), head, sectest_n, posix_n, sop_iterations)
        self.assertEqual(parsed.get("reason"), "sop-functional", parsed)
        self.assertEqual(parsed.get("st_status"), "FAIL")
        self.assertIn("%", parsed.get("percent") or "")
        self.assertEqual(
            tool.parse_st(
                base.replace("selected=1600 pass=1600", "selected=1599 pass=1599"),
                post,
                set(),
                head,
                sectest_n,
                posix_n,
                sop_iterations,
            ).get("reason"),
            "posix-count",
        )
        sect = base.replace("pass=106 fail=0", "pass=106 fail=1")
        parsed = tool.parse_st(sect, post, set(), head, sectest_n, posix_n, sop_iterations)
        self.assertEqual(parsed.get("reason"), "sop-functional", parsed)
        self.assertEqual(parsed.get("st_status"), "FAIL")
        self.assertIn("%", parsed.get("percent") or "")

    def test_gc_sopcov_4_resume_and_two_banners(self):
        tool = load_tool()
        sectest_n, posix_n, sop_iterations = tool.read_registered_counts()
        head = repo_head()
        base = bind_fixture(FIXTURE / "pass" / "run" / "serial.txt", head)
        post = bind_fixture(FIXTURE / "pass" / "run" / "post-guest.txt", head)
        resume = (FIXTURE / "resume-lines.txt").read_text(encoding="utf-8")
        self.assertIn("Hermes resume test-all seed=1 from iteration 17/10000", resume)
        self.assertIn("Hermes resume test-all seed=1 from iteration 68/10000", resume)
        parsed = tool.parse_st(base + resume, post, set(), head, sectest_n, posix_n, sop_iterations)
        self.assertFalse(parsed.get("reason"), parsed)
        self.assertEqual(parsed.get("st_status"), "PASS")
        banner = "Hermes test-all suite=sop iterations=10000 hostjobs_every=50\n"
        doubled = tool.parse_st(base.replace(banner, banner + banner, 1), post, set(), head, sectest_n, posix_n, sop_iterations)
        self.assertEqual(doubled.get("reason"), "suite-not-sop", doubled)

    def test_gc_sopcov_4_tracker_stays_unmeasured(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            derived = base / "derived"
            stage_run(FIXTURE / "pass" / "run", derived, repo_head())
            serial = (derived / "serial.log").read_text(encoding="utf-8")
            (derived / "serial.log").write_text(
                serial + "PosixCoverageTracker tests=1/1 api=read\n",
                encoding="utf-8",
            )
            done = run_bound(base, run=derived)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("st_syscalls=unmeasured reason=no-syscall-trace", done.stdout)
        self.assertNotIn("st_syscalls=1/", done.stdout)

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
        source = TOOL.read_text(encoding="utf-8")
        self.assertNotRegex(source, r"cmd \+= \[\s*\]")

    def test_gc_sopcov_8_formal_strict(self):
        with tempfile.TemporaryDirectory() as tmp:
            lied = run_bound(Path(tmp), formal=FIXTURE / "formal-errors-lie.txt")
            bare = run_bound(Path(tmp), formal=FIXTURE / "formal-no-dirty.txt")
            dirty = run_bound(Path(tmp), formal=FIXTURE / "formal-dirty.txt")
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

    def test_n4_cli_rejects_coverage_json(self):
        for flag in ("--ut-json", "--it-json"):
            done = subprocess.run(
                [
                    sys.executable,
                    str(TOOL),
                    "--no-llvm",
                    flag,
                    str(FIXTURE / "pass" / "ut.json"),
                    "--run-dir",
                    "does-not-exist",
                ],
                cwd=ROOT,
                capture_output=True,
                text=True,
                timeout=30,
                env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"},
            )
            self.assertNotEqual(done.returncode, 0, done.stderr)
            self.assertIn(
                f"{flag} was removed",
                done.stderr,
                f"n4 {flag} was accepted\n{done.stdout}\n{done.stderr}",
            )
            self.assertNotIn("Traceback", done.stderr + done.stdout)
            self.assertNotIn("KeyError", done.stderr + done.stdout)
        tool = load_tool()
        with self.assertRaises(SystemExit):
            tool.args_from_context({"run_dir": "smp8", "ut_json": "injected.json"})

    def test_main_argument_keys_are_parsed(self):
        source = TOOL.read_text(encoding="utf-8")
        main = source.split("def main(", 1)[1].split("\ndef ", 1)[0]
        keys = set(re.findall(r'args\["([A-Za-z0-9_]+)"\]', main))
        parsed = load_tool().parse_cli([])
        self.assertEqual(keys - set(parsed), set(), keys)

    def test_n1_campaign_records_real_rc(self):
        text = (ROOT / "scripts" / "run-hermes-campaign.sh").read_text(encoding="utf-8")
        function = _bash_function(text, "sop_coverage_after_post_guest")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            scripts = root / "scripts"
            scripts.mkdir()
            (scripts / "sop-coverage.py").write_text("import sys\nsys.exit(7)\n", encoding="utf-8")
            caller = root / "run.sh"
            caller.write_text(
                "#!/bin/bash\nset -euo pipefail\nnote() { :; }\n"
                + function
                + '\nROOT="$1"\nPROFILE=smp8\nSMROS_HERMES_SUITE=sop\nsop_coverage_after_post_guest\n',
                encoding="utf-8",
            )
            subprocess.run(["bash", str(caller), str(root)], capture_output=True, text=True, timeout=30)
            body = (root / "target" / "hermes-sop" / "smp8" / "post-guest.log").read_text(encoding="utf-8")
        self.assertIn("reason=rc7", body)
        self.assertNotIn("reason=rc0", body)

    def test_gc_sopcov_11_request_launcher_argv(self):
        sources = {
            "replay": _py_function(
                (ROOT / "scripts" / "smros-shell-replay.py").read_text(encoding="utf-8"),
                "_sop_coverage",
            ),
            "record": _py_function(
                (ROOT / "scripts" / "smros-shell-record.py").read_text(encoding="utf-8"),
                "_append_sop_coverage",
            ),
            "campaign": _bash_function(
                (ROOT / "scripts" / "run-hermes-campaign.sh").read_text(encoding="utf-8"),
                "sop_coverage_after_post_guest",
            ),
        }
        for name, body in sources.items():
            flags = _flags_after_request_launcher(body)
            self.assertIn("--request-launcher", flags, name)
            self.assertIn("--run-dir", flags, name)
            self.assertIn("--formal-log", flags, name)
        sentinel = ROOT / "target" / "hermes-tests" / "sop-coverage.log"
        existed = sentinel.is_file()
        before = sentinel.read_bytes() if existed else None
        before_mtime = sentinel.stat().st_mtime_ns if existed else None
        try:
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp).resolve()
                head = _temp_repo_with_tool(root)
                formal = root / "target" / "hermes-tests" / "verus.log"
                formal.parent.mkdir(parents=True)
                formal.write_text("not a verus log\n", encoding="utf-8")
                run = root / "target" / "hermes-sop" / "smp8"
                run.mkdir(parents=True)
                tool = root / "scripts" / "sop-coverage.py"
                with_formal = [
                    sys.executable,
                    str(tool),
                    "--request-launcher",
                    "--run-dir",
                    str(run),
                    "--formal-log",
                    str(formal),
                ]
                bare = [
                    sys.executable,
                    str(tool),
                    "--request-launcher",
                    "--run-dir",
                    str(run),
                ]
                with _FakeLauncher(mode="fail", root=root) as server:
                    for label, argv in (
                        ("replay", with_formal),
                        ("record", with_formal),
                        ("campaign", bare),
                    ):
                        done = _run_launcher(
                            argv, server.port, cwd=root, caller=f"request-launcher-{label}"
                        )
                        self._assert_direct_fail(done, head, label)
                with _FakeLauncher(mode="stale-pass", root=root) as server:
                    done = _run_launcher(bare, server.port, cwd=root, caller="request-launcher-stale")
                    self._assert_direct_fail(done, head, "stale")
                with _FakeLauncher(mode="fresh", root=root) as server:
                    done = _run_launcher(bare, server.port, cwd=root, caller="request-launcher-fresh")
                    self._assert_direct_fresh(done, head, "fresh")
                with _FakeLauncher(mode="rejected", root=root) as server:
                    done = _run_launcher(
                        with_formal, server.port, cwd=root, caller="request-launcher-rejected"
                    )
                    self._assert_direct_fail(done, head, "rejected", "reason=launcher-rejected")
                with _FakeLauncher(mode="status", root=root) as server:
                    done = _run_launcher(
                        with_formal, server.port, cwd=root, caller="request-launcher-status"
                    )
                    self._assert_direct_fail(done, head, "status", "reason=launcher-status")
                with _FakeLauncher(mode="fail", root=root) as server:
                    done = _run_launcher(
                        with_formal,
                        server.port,
                        cwd=root,
                        extra_env={"SMROS_SOP_COVERAGE_TIMEOUT": "0"},
                        caller="request-launcher-timeout",
                    )
                    self._assert_direct_fail(done, head, "timeout", "reason=launcher-timeout")
                # Callers run the same tool. Replay and record only write the log.
                replay = _load_module(ROOT / "scripts" / "smros-shell-replay.py", "replay_gc11")
                record = _load_module(ROOT / "scripts" / "smros-shell-record.py", "record_gc11")
                replay.ROOT = root
                record.ROOT = root
                with _FakeLauncher(mode="fail", root=root) as server:
                    with _launcher_env(server.port, root):
                        replay_text = _call_replay(replay, run, server.port)
                        record_text = _call_record(record, run, server.port)
                        campaign_text, campaign_rc = _call_campaign(
                            root, sources["campaign"], server.port
                        )
                    self._assert_caller_fail("replay", replay_text, head)
                    self._assert_caller_fail("record", record_text, head)
                    self._assert_caller_fail("campaign", campaign_text, head, campaign_rc)
                with _FakeLauncher(mode="stale-pass", root=root) as server:
                    with _launcher_env(server.port, root):
                        replay_text = _call_replay(replay, run, server.port)
                        record_text = _call_record(record, run, server.port)
                        campaign_text, campaign_rc = _call_campaign(
                            root, sources["campaign"], server.port
                        )
                    self._assert_caller_fail("replay-stale", replay_text, head)
                    self._assert_caller_fail("record-stale", record_text, head)
                    self._assert_caller_fail("campaign-stale", campaign_text, head, campaign_rc)
                with _FakeLauncher(mode="fresh", root=root) as server:
                    with _launcher_env(server.port, root):
                        replay_text = _call_replay(replay, run, server.port)
                        record_text = _call_record(record, run, server.port)
                        campaign_text, campaign_rc = _call_campaign(
                            root, sources["campaign"], server.port
                        )
                    self._assert_caller_fresh("replay-fresh", replay_text, head)
                    self._assert_caller_fresh("record-fresh", record_text, head)
                    self._assert_caller_fresh("campaign-fresh", campaign_text, head, campaign_rc)
        finally:
            if existed:
                self.assertEqual(sentinel.read_bytes(), before)
                self.assertEqual(sentinel.stat().st_mtime_ns, before_mtime)
            else:
                self.assertFalse(sentinel.exists())

    def _assert_direct_fail(
        self,
        done: subprocess.CompletedProcess[str],
        head: str,
        label: str,
        reason: str = "reason=launcher-",
    ) -> None:
        blob = done.stdout + done.stderr
        self.assertNotIn("Traceback", blob, label + "\n" + blob)
        self.assertNotIn("KeyError", blob, label + "\n" + blob)
        self.assertEqual(done.returncode, 1, label + "\n" + blob)
        self.assertNotIn("status=PASS", blob, label + "\n" + blob)
        lines = [line for line in done.stdout.splitlines() if line.strip()]
        self.assertTrue(lines, label + "\n" + blob)
        prefix = (
            "SOP-COVERAGE ut=missing it=missing st=missing formal=missing "
            "status=FAIL reason=launcher-"
        )
        self.assertTrue(lines[0].startswith(prefix), label + "\n" + lines[0])
        self.assertTrue(lines[-1].startswith(prefix), label + "\n" + lines[-1])
        self.assertIn(reason, lines[0], lines[0])
        self.assertIn(reason, lines[-1], lines[-1])
        self.assertIn(f"head={head}", lines[0], lines[0])
        self.assertIn(f"head={head}", lines[-1], lines[-1])
        self.assertIn("run=smp8", lines[0], lines[0])
        self.assertIn("run=smp8", lines[-1], lines[-1])

    def _assert_direct_fresh(
        self, done: subprocess.CompletedProcess[str], head: str, label: str
    ) -> None:
        blob = done.stdout + done.stderr
        self.assertNotIn("Traceback", blob, label + "\n" + blob)
        self.assertNotIn("KeyError", blob, label + "\n" + blob)
        self.assertEqual(done.returncode, 0, label + "\n" + blob)
        for line in blob.splitlines():
            self.assertNotIn("status=FAIL", line, label + "\n" + blob)
        lines = [line for line in done.stdout.splitlines() if line.strip()]
        self.assertTrue(lines, label + "\n" + blob)
        last = lines[-1]
        self.assertTrue(last.startswith("SOP-COVERAGE "), last)
        self.assertIn("status=PASS", last)
        self.assertIn(f"head={head}", last)
        self.assertIn("run=smp8", last)

    def _assert_caller_fail(
        self, name: str, text: str, head: str, rc: int | None = None
    ) -> None:
        self._assert_caller_line(name, text, head, passing=False)
        self.assertIn("reason=rc1", text, name + "\n" + text)
        self.assertNotIn("status=PASS", text, name + "\n" + text)
        if rc is not None:
            self.assertEqual(rc, 1, name + "\n" + text)

    def _assert_caller_fresh(
        self, name: str, text: str, head: str, rc: int | None = None
    ) -> None:
        self._assert_caller_line(name, text, head, passing=True)
        for line in text.splitlines():
            self.assertNotIn("status=FAIL", line, name + "\n" + text)
        if rc is not None:
            self.assertEqual(rc, 0, name + "\n" + text)

    def _assert_caller_line(self, name: str, text: str, head: str, passing: bool) -> None:
        self.assertNotIn("Traceback", text, name + "\n" + text)
        self.assertNotIn("KeyError", text, name + "\n" + text)
        lines = [line for line in text.splitlines() if line.startswith("SOP-COVERAGE ")]
        self.assertTrue(lines, name + "\n" + text)
        first = lines[0]
        self.assertTrue(first.startswith("SOP-COVERAGE "), name + "\n" + first)
        self.assertIn(f"head={head}", first)
        self.assertIn("run=smp8", first)
        if passing:
            self.assertIn("status=PASS", first)
        else:
            self.assertTrue(
                first.startswith(
                    "SOP-COVERAGE ut=missing it=missing st=missing formal=missing "
                    "status=FAIL reason=launcher-"
                ),
                first,
            )

    def test_gc_sopcov_12_verus_stdout_binds_formal(self):
        tool = load_tool()
        fixture = FIXTURE / "verus-real"
        stdout = (fixture / "make-verus-stdout.txt").read_text(encoding="utf-8")
        heads = re.findall(r"^git_head=([0-9a-fA-F]+)$", stdout, re.M)
        self.assertEqual(heads, ["1bc9af260977db554c1362da38786af300c729a8"])
        fixture_head = heads[0]
        parsed = tool.formal_from_log(stdout, fixture_head)
        self.assertEqual(parsed.get("state"), "pass", parsed)
        self.assertRegex(str(parsed["detail"]["percent"]), r"^[0-9]+(\.[0-9]+)?%$")
        other = tool.formal_from_log(stdout, "b" * 40)
        self.assertEqual(other.get("state"), "missing", other)
        self.assertEqual(other.get("reason"), "commit-mismatch", other)
        no_dirty = "".join(line + "\n" for line in stdout.splitlines() if not line.startswith("git_dirty="))
        missing_dirty = tool.formal_from_log(no_dirty, fixture_head)
        self.assertEqual(missing_dirty.get("state"), "missing", missing_dirty)
        no_head = "".join(line + "\n" for line in stdout.splitlines() if not line.startswith("git_head="))
        missing_head = tool.formal_from_log(no_head, fixture_head)
        self.assertEqual(missing_head.get("reason"), "no-git-head", missing_head)

        summary_src = (fixture / "make-verus-summary.txt").read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts").mkdir()
            (root / "verification" / "logs").mkdir(parents=True)
            (root / "docs").mkdir()
            script_src = ROOT / "scripts" / "verus-final-summary.py"
            (root / "scripts" / "verus-final-summary.py").write_bytes(script_src.read_bytes())
            (root / "docs" / "VERUS_COVERAGE.md").write_bytes((fixture / "VERUS_COVERAGE.md").read_bytes())
            (root / "verification" / "logs" / "verus-mutation-summary.txt").write_bytes(
                (fixture / "verus-mutation-summary.txt").read_bytes()
            )
            temp_head = _git_empty_commit(root)
            rewritten = []
            changed = []
            for index, line in enumerate(summary_src.splitlines()):
                if line.startswith("git_head="):
                    changed.append(index)
                    rewritten.append(f"git_head={temp_head}")
                else:
                    rewritten.append(line)
            self.assertEqual(changed, [2])
            original_lines = summary_src.splitlines()
            diffs = [i for i, (old, new) in enumerate(zip(original_lines, rewritten)) if old != new]
            self.assertEqual(diffs, changed)
            (root / "verification" / "logs" / "make-verus-summary.txt").write_text(
                "\n".join(rewritten) + "\n", encoding="utf-8"
            )
            env = os.environ.copy()
            env["PYTHONDONTWRITEBYTECODE"] = "1"
            done = subprocess.run(
                [sys.executable, str(root / "scripts" / "verus-final-summary.py")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
                timeout=60,
            )
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            rows = done.stdout.splitlines()
            self.assertGreaterEqual(len(rows), 3, done.stdout)
            stripped = done.stdout[:-1] if done.stdout.endswith("\n") else done.stdout
            exact_rows = stripped.split("\n") if stripped else []
            self.assertEqual(len(exact_rows), 3, done.stdout)
            self.assertEqual(sum(row.startswith("git_head=") for row in exact_rows), 1, done.stdout)
            self.assertEqual(sum(row.startswith("git_dirty=") for row in exact_rows), 1, done.stdout)
            summary_rows = [row for row in exact_rows if row.startswith("VERUS-SUMMARY ")]
            self.assertEqual(summary_rows, [exact_rows[-1]], done.stdout)
            self.assertEqual(rows[0], f"git_head={temp_head}")
            self.assertEqual(rows[1], "git_dirty=false")
            self.assertTrue(rows[-1].startswith("VERUS-SUMMARY "), rows[-1])
            self.assertIn("status=PASS", rows[-1])
            bound = tool.formal_from_log(done.stdout, temp_head)
            self.assertEqual(bound.get("state"), "pass", bound)
            self.assertRegex(str(bound["detail"]["percent"]), r"^[0-9]+(\.[0-9]+)?%$")
            mismatch = tool.formal_from_log(done.stdout, fixture_head)
            self.assertEqual(mismatch.get("reason"), "commit-mismatch", mismatch)
            final = (root / "verification" / "logs" / "verus-final-summary.txt").read_text(encoding="utf-8")
            self.assertEqual(final.splitlines(), [rows[-1]])
            self.assertTrue(final.endswith("\n"))


def _py_function(text: str, name: str) -> str:
    start = text.index(f"def {name}(")
    nxt = text.find("\ndef ", start + 1)
    return text[start:] if nxt < 0 else text[start:nxt]


def _string_constants(node: ast.AST) -> list[str]:
    found: list[str] = []
    for child in ast.walk(node):
        if isinstance(child, ast.Constant) and isinstance(child.value, str):
            found.append(child.value)
    return found


def _flag_constants(constants: list[str]) -> list[str]:
    return [item for item in constants if item.startswith("--")]


def _py_followup_flags(tree: ast.AST, name: str, after_line: int) -> list[str]:
    flags: list[str] = []
    for node in ast.walk(tree):
        lineno = getattr(node, "lineno", 0) or 0
        if lineno < after_line:
            continue
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute):
            owner = node.func.value
            if (
                isinstance(owner, ast.Name)
                and owner.id == name
                and node.func.attr in {"extend", "append"}
            ):
                for arg in node.args:
                    flags.extend(_flag_constants(_string_constants(arg)))
        elif isinstance(node, ast.AugAssign) and isinstance(node.target, ast.Name) and node.target.id == name:
            flags.extend(_flag_constants(_string_constants(node.value)))
    return flags


def _py_command_flags(text: str) -> list[str]:
    tree = ast.parse(text)
    for node in ast.walk(tree):
        if not isinstance(node, ast.Assign) or not isinstance(node.value, (ast.List, ast.Tuple)):
            continue
        constants = _string_constants(node.value)
        if "--request-launcher" not in constants:
            continue
        flags = _flag_constants(constants)
        names = [target.id for target in node.targets if isinstance(target, ast.Name)]
        if not names:
            return flags
        flags.extend(_py_followup_flags(tree, names[0], node.lineno))
        return flags
    return []


def _strip_bash_comment(line: str) -> str:
    out: list[str] = []
    quote = ""
    for index, char in enumerate(line):
        if quote:
            out.append(char)
            if char == quote and line[index - 1] != "\\":
                quote = ""
            continue
        if char in {"'", '"'}:
            quote = char
            out.append(char)
            continue
        if char == "#":
            break
        out.append(char)
    return "".join(out)


def _bash_joined_statement(lines: list[str], start: int) -> tuple[list[str], int]:
    chosen = [lines[start]]
    index = start
    while _strip_bash_comment(lines[index]).rstrip().endswith("\\"):
        index += 1
        if index >= len(lines):
            break
        chosen.append(lines[index])
    return chosen, index


def _bash_command_flags(text: str) -> list[str]:
    lines = text.splitlines()
    start = None
    for index, line in enumerate(lines):
        if "--request-launcher" in _strip_bash_comment(line):
            start = index
            break
    if start is None:
        return []
    chosen, end = _bash_joined_statement(lines, start)
    match = re.search(r"\b([A-Za-z_][A-Za-z0-9_]*)=\(", _strip_bash_comment(chosen[0]))
    if match:
        name = match.group(1)
        index = end + 1
        while index < len(lines):
            stripped = _strip_bash_comment(lines[index])
            assigns = re.search(rf"\b{re.escape(name)}\s*\+=\s*\(", stripped) or re.search(
                rf"\b{re.escape(name)}=\(", stripped
            )
            if assigns:
                extra, index = _bash_joined_statement(lines, index)
                chosen.extend(extra)
                index += 1
                continue
            if f"${{{name}[@]}}" in stripped or f"${{{name}}}" in stripped:
                break
            index += 1
    body = "\n".join(_strip_bash_comment(line) for line in chosen)
    return re.findall(r"--[A-Za-z0-9-]+", body)


def _flags_after_request_launcher(text: str) -> list[str]:
    """Flags that belong to the command, not to a later comment."""
    if text.lstrip().startswith("def "):
        return _py_command_flags(text)
    return _bash_command_flags(text)


def _git_empty_commit(root: Path) -> str:
    subprocess.run(["git", "init", "-q"], cwd=root, check=True, capture_output=True)
    subprocess.run(
        ["git", "-c", "commit.gpgsign=false", "commit", "--allow-empty", "-q", "-m", "empty"],
        cwd=root,
        check=True,
        capture_output=True,
        env={
            **os.environ,
            "GIT_AUTHOR_NAME": "sopcov",
            "GIT_AUTHOR_EMAIL": "sopcov@example.com",
            "GIT_COMMITTER_NAME": "sopcov",
            "GIT_COMMITTER_EMAIL": "sopcov@example.com",
        },
    )
    done = subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=root, check=True, capture_output=True, text=True
    )
    return done.stdout.strip()


def _temp_repo_with_tool(root: Path) -> str:
    scripts = root / "scripts"
    scripts.mkdir(parents=True, exist_ok=True)
    shutil.copy(TOOL, scripts / "sop-coverage.py")
    return _git_empty_commit(root)


def _load_module(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _assert_launcher_child_env(env: dict[str, str], port: int, caller: str) -> None:
    """The child must be pointed at this fake launcher, not the default port."""
    passed = str(env.get("SMROS_VM_LAUNCHER_PORT", "7070"))
    host = env.get("SMROS_VM_LAUNCHER_HOST")
    assert passed != "7070", f"{caller} SMROS_VM_LAUNCHER_PORT={passed} bound={port}"
    assert passed == str(port), f"{caller} SMROS_VM_LAUNCHER_PORT={passed} bound={port}"
    assert host == "127.0.0.1", f"{caller} SMROS_VM_LAUNCHER_HOST={host!r} bound={port}"


@contextlib.contextmanager
def _launcher_env(port: int, root: Path):
    keys = (
        "SMROS_VM_LAUNCHER_HOST",
        "SMROS_VM_LAUNCHER_PORT",
        "PYTHONDONTWRITEBYTECODE",
    )
    saved = {key: os.environ.get(key) for key in keys}
    os.environ["SMROS_VM_LAUNCHER_HOST"] = "127.0.0.1"
    os.environ["SMROS_VM_LAUNCHER_PORT"] = str(port)
    os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
    _assert_launcher_child_env(os.environ, port, "launcher-env")
    try:
        yield
    finally:
        for key, value in saved.items():
            if value is None:
                os.environ.pop(key, None)
            else:
                os.environ[key] = value


def _call_replay(module, run: Path, port: int) -> str:
    _assert_launcher_child_env(os.environ, port, "replay")
    log = run / "replay-post.log"
    log.write_text("", encoding="utf-8")
    module._sop_coverage(run, log)
    return log.read_text(encoding="utf-8")


def _call_record(module, run: Path, port: int) -> str:
    _assert_launcher_child_env(os.environ, port, "record")
    log = run / "record-post.log"
    log.write_text("", encoding="utf-8")
    module._append_sop_coverage(run, log)
    return log.read_text(encoding="utf-8")


def _call_campaign(root: Path, function: str, port: int) -> tuple[str, int]:
    previous = root / "target" / "hermes-sop" / "smp8" / "post-guest.log"
    if previous.exists():
        previous.unlink()
    caller = root / "call-campaign.sh"
    caller.write_text(
        "#!/bin/bash\nset -euo pipefail\nnote() { :; }\n"
        + function
        + '\nROOT="$1"\nPROFILE=smp8\nSMROS_HERMES_SUITE=sop\nsop_coverage_after_post_guest\n',
        encoding="utf-8",
    )
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    _assert_launcher_child_env(env, port, "campaign")
    done = subprocess.run(
        ["bash", str(caller), str(root)],
        capture_output=True,
        text=True,
        timeout=30,
        env=env,
    )
    body = (root / "target" / "hermes-sop" / "smp8" / "post-guest.log").read_text(encoding="utf-8")
    return body, done.returncode


def _bash_function(text: str, name: str) -> str:
    marker = f"{name}()"
    start = text.index(marker)
    depth = 0
    seen = False
    for index in range(start, len(text)):
        char = text[index]
        if char == "{":
            depth += 1
            seen = True
        elif char == "}":
            depth -= 1
            if seen and depth == 0:
                return text[start : index + 1]
    raise AssertionError(f"bash function {name} not closed")


def _run_launcher(
    argv: list[str],
    port: int,
    cwd: Path | None = None,
    extra_env: dict[str, str] | None = None,
    caller: str = "request-launcher",
) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["SMROS_VM_LAUNCHER_HOST"] = "127.0.0.1"
    env["SMROS_VM_LAUNCHER_PORT"] = str(port)
    if extra_env:
        env.update(extra_env)
    _assert_launcher_child_env(env, port, caller)
    return subprocess.run(
        argv,
        cwd=cwd or ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )


class _LauncherHandler(socketserver.BaseRequestHandler):
    def handle(self) -> None:
        data = b""
        self.request.settimeout(2)
        try:
            while b"\n" not in data:
                chunk = self.request.recv(65536)
                if not chunk:
                    break
                data += chunk
        except TimeoutError:
            return
        text = data.decode("utf-8", "replace")
        server = self.server
        if "SMROS_VM_PING" in text:
            self.request.sendall(f"OK root={server.root}\n".encode())
            return
        if "SMROS_TEST_RUN" in text:
            if server.mode == "rejected":
                self.request.sendall(b"ERR rejected\n")
                return
            self.request.sendall(b"OK token=7\n")
            return
        if "SMROS_TEST_STATUS" in text:
            if server.mode == "status":
                self.request.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
                self.request.close()
                return
            server.write_status_log()
            self.request.sendall(server.status_line)


class _FakeLauncher:
    def __init__(self, mode: str, root: Path) -> None:
        self.mode = mode
        self.root = Path(root).resolve()
        self.server = socketserver.ThreadingTCPServer(("127.0.0.1", 0), _LauncherHandler)
        self.server.daemon_threads = True
        self.server.root = str(self.root)
        self.server.mode = mode
        self.server.status_line = b"OK job=sop-coverage status=0 running=0\n"
        self.server.write_status_log = self._write_status_log
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def _write_status_log(self) -> None:
        log = self.root / "target" / "hermes-tests" / "sop-coverage.log"
        log.parent.mkdir(parents=True, exist_ok=True)
        if self.mode == "fail":
            self.server.status_line = b"OK job=sop-coverage status=1 running=0\n"
            return
        if self.mode == "stale-pass":
            log.write_text(
                "SOP-COVERAGE ut=90.0% it=80.0% st=100.0% formal=66.7% status=PASS "
                "log=old report=old head=abc dirty=false run=old\n",
                encoding="utf-8",
            )
            # The job reports success. The log is not this request, so freshness must reject it.
            self.server.status_line = b"OK job=sop-coverage status=0 running=0\n"
            return
        context_path = self.root / "target" / "hermes-tests" / "sop-coverage-context.json"
        context = json.loads(context_path.read_text(encoding="utf-8"))
        nonce = context["nonce"]
        head = context["head"]
        run = Path(context["run_dir"]).name
        log.write_text(
            f"# nonce={nonce}\n# head={head}\n# run={run}\n"
            "SOP-COVERAGE ut=90.0% it=80.0% st=100.0% formal=66.7% status=PASS "
            f"log=fixture report=fixture head={head} dirty=false run={run}\n",
            encoding="utf-8",
        )
        self.server.status_line = b"OK job=sop-coverage status=0 running=0\n"

    def __enter__(self) -> "_FakeLauncher":
        self.thread.start()
        return self

    def __exit__(self, *_args) -> None:
        self.server.shutdown()
        self.server.server_close()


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

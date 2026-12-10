#!/usr/bin/env python3
"""Fake-QEMU regression tests for scripts/smoke-qemu.sh with the `make st` contract.

The command list and required patterns are read from the Makefile `st` target,
so these tests follow that contract. No real QEMU or kernel is needed.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FAKE = ROOT / "scripts" / "testdata" / "fake-qemu-st.py"


def st_contract() -> tuple[str, str]:
    make = (ROOT / "Makefile").read_text(encoding="utf-8")
    block = make.split("\nst: ", 1)[1].split("\n\n", 1)[0]
    commands = re.search(r"printf '%s\\n' (.*?)\)\"", block).group(1)
    words = re.findall(r"'([^']*)'|(\S+)", commands)
    command_text = "\n".join(a or b for a, b in words)
    patterns = re.search(r"SMROS_ST_REQUIRED_PATTERNS='([^']*)'", block).group(1)
    return command_text, patterns


def run_st(mode: str, timeout: int = 20) -> subprocess.CompletedProcess:
    commands, patterns = st_contract()
    with tempfile.TemporaryDirectory() as tmp:
        tmpdir = Path(tmp)
        kernel = tmpdir / "kernel8.img"
        kernel.write_bytes(b"")
        env = {
            **os.environ,
            "ARCH": "aarch64-unknown-none",
            "QEMU_SYSTEM": str(FAKE),
            "KERNEL_IMAGE": str(kernel),
            "FXFS_DISK": str(tmpdir / "fxfs.img"),
            "SMROS_ST_LOG": str(tmpdir / "st.log"),
            "SMROS_ST_TIMEOUT": str(timeout),
            "SMROS_ST_COMMANDS": commands,
            "SMROS_ST_REQUIRED_PATTERNS": patterns,
            "FAKE_MODE": mode,
        }
        return subprocess.run(
            ["bash", str(ROOT / "scripts" / "smoke-qemu.sh")],
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout + 60,
        )


class StContractTests(unittest.TestCase):
    def test_contract_keeps_the_four_lines_and_prompt(self):
        _commands, patterns = st_contract()
        self.assertEqual(
            patterns.split("|"),
            [
                "=== Test Complete ===",
                "[OK] syscall and POSIX fuzz completed",
                "Hermes random campaign complete seed=1 iterations=1",
                "Hermes denied forbidden command: kill",
                "smros:/>",
            ],
        )

    def test_clean_run_passes(self):
        done = run_st("pass")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_testsc_early_return_failure_fails(self):
        # B3: '=== Test Complete ===' is printed by a Drop guard even on failure.
        done = run_st("testsc-fail-return")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_testsc_fail_line_fails(self):
        done = run_st("testsc-fail-continue")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_fatal_exception_after_all_lines_fails(self):
        done = run_st("fatal-after")
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_missing_required_line_fails(self):
        done = run_st("missing-kill", timeout=6)
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("Hermes denied forbidden command: kill", done.stderr)

    def test_panic_fails_without_waiting_for_timeout(self):
        start = time.monotonic()
        done = run_st("panic-early", timeout=40)
        elapsed = time.monotonic() - start
        self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("fatal guest output", done.stderr)
        self.assertLess(elapsed, 20, "panic must fail at once, not at the timeout")


if __name__ == "__main__":
    unittest.main(verbosity=2)

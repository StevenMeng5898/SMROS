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


if __name__ == "__main__":
    unittest.main(verbosity=2)

#!/usr/bin/env python3
"""Fake QEMU for scripts/test-smoke-qemu.py. Ignores QEMU arguments.

FAKE_MODE picks the guest behaviour for the `make st` command list.
"""
import os
import sys
import time

MODE = os.environ.get("FAKE_MODE", "pass")
PROMPT = "smros:/> "


def out(text):
    sys.stdout.write(text)
    sys.stdout.flush()


def testsc():
    out("\n=== Memory Syscall Test ===\n\n[MEM] before: linux_maps=0\n[TEST] Testing write... [OK]\n")
    if MODE == "testsc-fail-return":
        # Real early-return failure: TestCompleteGuard::drop prints the banner only.
        out("[TEST] Testing component bootstrap... [FAIL] component bootstrap failed\n")
        out("\n=== Test Complete ===\n\n")
        return
    if MODE == "testsc-fail-continue":
        out("[FAIL] Error -22\n")
    out("[MEM] after: linux_maps=0\n\n=== Test Complete ===\n\n")


out("[OK] Kernel initialized successfully!\nsmros_commit=abc\n" + PROMPT)
for raw in sys.stdin:
    line = raw.strip()
    if line == "testsc":
        if MODE == "panic-early":
            out("\n!!! KERNEL PANIC !!!\n[PANIC] In file src/x.rs at line 1\n")
            time.sleep(600)
        testsc()
    elif line.startswith("fuzzsc"):
        out("[OK] syscall and POSIX fuzz completed\n")
    elif line.startswith("hermes random"):
        out("Hermes random campaign complete seed=1 iterations=1 completed=1\n")
    elif line == "hermes exec kill":
        if MODE == "missing-kill":
            out("Hermes exec: unknown\n" + PROMPT)
            continue
        out("Hermes denied forbidden command: kill\n")
        if MODE == "fatal-after":
            out("\n[AARCH64] fatal synchronous exception ESR=0x96000045 FAR=0x0 ELR=0x0\n[ERROR] System halted\n")
            time.sleep(600)
    out(PROMPT)

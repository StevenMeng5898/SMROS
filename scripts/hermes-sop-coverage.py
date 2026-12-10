#!/usr/bin/env python3
"""Print module coverage for Verus, CBMC, IT, UT, and ST after a SOP run.

Verus modules come from docs/VERUS_COVERAGE.md. A module's rate is the share
of its files labeled 已证明. CBMC is the futex model plus the signal-wake
model. IT and UT are llvm-cov line coverage of host tests, grouped by the
first source directory. ST is the system-test serial milestones.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
LABELS = ("已证明", "待证明", "公理或可信计算基", "规范假设", "超出范围", "未覆盖")
FILE_RE = re.compile(r"^- `([^`]+)`\s*$")
LABEL_RE = re.compile(r"^  - (" + "|".join(LABELS) + r")\s*$")


def module_of(path: str) -> str:
    parts = path.split("/")
    if path.startswith("src/") and len(parts) >= 2:
        return "/".join(parts[:2])
    return parts[0]


def percent(hit: int, total: int) -> str:
    if total <= 0:
        return "n/a"
    return f"{hit * 100 / total:.1f}%"


def print_layer(name: str, rows: list[tuple[str, int, int]]) -> None:
    hit = sum(item[1] for item in rows)
    total = sum(item[2] for item in rows)
    print(f"SOP coverage {name} rate={percent(hit, total)} modules={len(rows)}")
    for module, module_hit, module_total in rows:
        print(
            f"SOP coverage {name} module={module} "
            f"covered={module_hit}/{module_total} rate={percent(module_hit, module_total)}"
        )


def verus_rows() -> list[tuple[str, int, int]]:
    text = (ROOT / "docs" / "VERUS_COVERAGE.md").read_text(encoding="utf-8")
    grouped: dict[str, list[str]] = defaultdict(list)
    pending = None
    for raw in text.splitlines():
        file_match = FILE_RE.match(raw)
        if file_match:
            pending = file_match.group(1)
            continue
        label_match = LABEL_RE.match(raw)
        if pending is not None and label_match:
            grouped[module_of(pending)].append(label_match.group(1))
            pending = None
    rows = []
    for module in sorted(grouped):
        labels = grouped[module]
        rows.append((module, sum(label == "已证明" for label in labels), len(labels)))
    return rows


def cbmc_rows() -> list[tuple[str, int, int]]:
    log = ROOT / "verification" / "logs" / "cbmc-futex.log"
    text = log.read_text(encoding="utf-8", errors="replace") if log.is_file() else ""
    covered = re.findall(r"\*\* (\d+) of (\d+) covered", text)
    hit = int(covered[-1][0]) if covered else 0
    total = int(covered[-1][1]) if covered else 0
    wake = ROOT / "verification" / "logs" / "signal-wake-model.log"
    wake_text = wake.read_text(encoding="utf-8", errors="replace") if wake.is_file() else ""
    wake_hit = len(re.findall(r"got=SUCCESSFUL", wake_text))
    wake_total = len(re.findall(r"^expect_", wake_text, re.M))
    return [("futex", hit, total), ("signal-wake", wake_hit, wake_total)]


def llvm_rows(mode: str) -> list[tuple[str, int, int]]:
    out = ROOT / "target" / "coverage" / f"{mode}-summary.json"
    env = os.environ.copy()
    env["PATH"] = f"{Path.home() / '.cargo' / 'bin'}:{env.get('PATH', '')}"
    target = ROOT / "target" / "llvm-cov" / mode
    cmd = [
        "cargo",
        "llvm-cov",
        "--manifest-path",
        str(ROOT / "tests" / "host" / "Cargo.toml"),
        "--ignore-filename-regex",
        r"(^|/)tests/host/src/lib\.rs$",
        "--json",
        "--summary-only",
        "--output-path",
        str(out),
        "--lib" if mode == "ut" else "--tests",
    ]
    out.parent.mkdir(parents=True, exist_ok=True)
    completed = subprocess.run(
        cmd,
        cwd="/",
        env={**env, "CARGO_TARGET_DIR": str(target)},
        check=False,
    )
    if completed.returncode != 0 or not out.is_file():
        raise SystemExit(f"{mode} coverage failed rc={completed.returncode}")
    data = json.loads(out.read_text(encoding="utf-8"))
    grouped: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    for item in data["data"][0]["files"]:
        filename = item["filename"]
        if "/src/" not in filename:
            continue
        relative = filename.split("/src/", 1)[1]
        module = module_of("src/" + relative)
        lines = item["summary"]["lines"]
        grouped[module][0] += int(lines["covered"])
        grouped[module][1] += int(lines["count"])
    return [(module, values[0], values[1]) for module, values in sorted(grouped.items()) if values[1]]


def st_rows() -> list[tuple[str, int, int]]:
    log = ROOT / "target" / "coverage" / "st" / "serial.log"
    text = log.read_text(encoding="utf-8", errors="replace") if log.is_file() else ""
    patterns = (
        "=== Test Complete ===",
        "[OK] syscall and POSIX fuzz completed",
        "Hermes random campaign complete seed=1 iterations=1",
        "Hermes denied forbidden command: kill",
        "smros:/>",
    )
    hit = sum(pattern in text for pattern in patterns)
    return [("system-test", hit, len(patterns))]


def main() -> int:
    if "--self-test" in sys.argv:
        rows = verus_rows()
        if not rows or any(total <= 0 for _module, _hit, total in rows):
            print("verus coverage produced no modules", file=sys.stderr)
            return 1
        print(f"sop coverage self-test verus-modules={len(rows)}")
        return 0
    print_layer("verus", verus_rows())
    print_layer("cbmc", cbmc_rows())
    print_layer("it", llvm_rows("it"))
    print_layer("ut", llvm_rows("ut"))
    print_layer("st", st_rows())
    return 0


if __name__ == "__main__":
    sys.exit(main())

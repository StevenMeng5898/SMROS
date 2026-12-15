#!/usr/bin/env python3
"""VERUS-SUMMARY after `make verus`.

Reads the coverage audit's harness totals, docs/VERUS_COVERAGE.md, and the
mutation-gate summary. Exit 1 unless every harness succeeded, the log matches
HEAD, every file has exactly one label, uncovered is 0, and every mutated
function was killed.

Stdout ends with the VERUS-SUMMARY line. The two lines immediately before it
are git_head and git_dirty copied from make-verus-summary.txt, so a truncated
launcher log still binds the formal result to this commit. The FINAL file
stays the single VERUS-SUMMARY line.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SUMMARY = ROOT / "verification" / "logs" / "make-verus-summary.txt"
COVERAGE = ROOT / "docs" / "VERUS_COVERAGE.md"
MUTATION = ROOT / "verification" / "logs" / "verus-mutation-summary.txt"
FINAL = ROOT / "verification" / "logs" / "verus-final-summary.txt"

HARNESSES = (
    "verus-syscall",
    "verus-kernel-objects",
    "verus-kernel-lowlevel",
    "verus-user-level",
    "verus-services",
)
LABELS = ("已证明", "待证明", "公理或可信计算基", "规范假设", "超出范围", "未覆盖")
LABEL_KEYS = {
    "已证明": "proved",
    "待证明": "pending",
    "公理或可信计算基": "tcb",
    "规范假设": "assumed",
    "超出范围": "oos",
    "未覆盖": "uncovered",
}
FILE_RE = re.compile(r"^- `([^`]+)`\s*$")
LABEL_RE = re.compile(r"^  - (" + "|".join(LABELS) + r")\s*$")
HARNESS_RE = re.compile(
    r"^(verus-[\w-]+): verified=(\d+) errors=(\d+) success=(True|False)\s*$"
)


def git_head() -> str:
    result = subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        return ""
    return result.stdout.strip()


def parse_harnesses(text: str) -> tuple[dict[str, tuple[int, int, str]], list[str]]:
    found: dict[str, tuple[int, int, str]] = {}
    problems = []
    for line in text.splitlines():
        match = HARNESS_RE.match(line.strip())
        if match:
            found[match.group(1)] = (int(match.group(2)), int(match.group(3)), match.group(4))
    for name in HARNESSES:
        if name not in found:
            problems.append(f"missing harness {name}")
            continue
        verified, errors, success = found[name]
        if verified <= 0 or errors != 0 or success != "True":
            problems.append(f"harness {name} verified={verified} errors={errors} success={success}")
    return found, problems


def parse_coverage(text: str) -> tuple[dict[str, int], int, list[str]]:
    counts = {label: 0 for label in LABELS}
    files = 0
    problems = []
    pending_file = None
    for raw in text.splitlines():
        file_match = FILE_RE.match(raw)
        if file_match:
            if pending_file is not None:
                problems.append(f"missing label for {pending_file}")
            pending_file = file_match.group(1)
            files += 1
            continue
        if pending_file is None:
            continue
        label_match = LABEL_RE.match(raw)
        if label_match:
            counts[label_match.group(1)] += 1
            pending_file = None
    if pending_file is not None:
        problems.append(f"missing label for {pending_file}")
    labelled = sum(counts.values())
    if labelled != files:
        problems.append(f"label counts do not add up to the file count ({labelled} != {files})")
    if counts["未覆盖"] != 0:
        problems.append(f"{counts['未覆盖']} files labelled 未覆盖")
    return counts, files, problems


def parse_mutation(text: str) -> tuple[dict[str, int], list[str]]:
    problems = []
    values = {"functions": 0, "killed": 0, "signed_off": 0, "vacuous": 0}
    for key in values:
        match = re.search(rf"^{key}=(\d+)\s*$", text, re.M)
        if not match:
            problems.append(f"mutation summary missing {key}")
            continue
        values[key] = int(match.group(1))
    if not problems:
        if values["functions"] <= 0:
            problems.append("mutation functions=0")
        if values["killed"] != values["functions"]:
            problems.append(
                f"mutation killed={values['killed']} functions={values['functions']}"
            )
        if values["signed_off"] != 0:
            problems.append(f"mutation signed_off={values['signed_off']}")
        if values["vacuous"] != 0:
            problems.append(f"mutation vacuous={values['vacuous']}")
    return values, problems


def summary_head(text: str) -> str:
    match = re.search(r"^git_head=([0-9a-f]+)\s*$", text, re.M)
    return match.group(1) if match else ""


def evaluate(summary: str, coverage: str, mutation: str, head: str) -> tuple[list[str], str]:
    problems: list[str] = []
    if summary_head(summary) != head or not head:
        problems.append("verus log git_head does not match HEAD")
    harnesses, harness_problems = parse_harnesses(summary)
    problems.extend(harness_problems)
    counts, files, coverage_problems = parse_coverage(coverage)
    problems.extend(coverage_problems)
    mutation_values, mutation_problems = parse_mutation(mutation)
    problems.extend(mutation_problems)
    verified = sum(item[0] for item in harnesses.values()) if not harness_problems else 0
    errors = sum(item[1] for item in harnesses.values()) if harnesses else 0
    cov = ",".join(f"{LABEL_KEYS[label]}:{counts[label]}" for label in LABELS)
    # The launcher keeps 160 characters. "harnesses=" is checked above and
    # omitted here so "_status=PASS" is not cut to "_status=PAS".
    def render(state: str) -> str:
        return (
            f"VERUS-SUMMARY verified={verified} errors={errors} "
            f"files={files} cov={cov} "
            f"mutation={mutation_values['killed']}/{mutation_values['functions']} "
            f"signed_off={mutation_values['signed_off']} status={state}"
        )

    status = "PASS" if not problems else "FAIL"
    line = render(status)
    if len(line.replace(" ", "_")) > 160:
        problems.append("summary longer than 160")
        line = render("FAIL")
    return problems, line


def binding_preamble(summary: str) -> list[str]:
    """git_head and git_dirty lines from the verus summary log, in file order."""
    lines = []
    for raw in summary.splitlines():
        text = raw.strip()
        if re.fullmatch(r"git_head=[0-9a-fA-F]+", text) or re.fullmatch(r"git_dirty=(?:true|false)", text):
            lines.append(text)
    return lines


def format_stdout(summary: str, line: str) -> str:
    """Binding lines, then VERUS-SUMMARY as the last line."""
    return "\n".join([*binding_preamble(summary), line]) + "\n"


def good_inputs(head: str = "abc") -> tuple[str, str, str]:
    summary = (
        "===== make verus summary =====\n"
        f"git_head={head}\n"
        "git_dirty=false\n"
        "verus-syscall: verified=1 errors=0 success=True\n"
        "verus-kernel-objects: verified=1 errors=0 success=True\n"
        "verus-kernel-lowlevel: verified=1 errors=0 success=True\n"
        "verus-user-level: verified=1 errors=0 success=True\n"
        "verus-services: verified=1 errors=0 success=True\n"
    )
    coverage = "- `src/a.rs`\n  - 已证明\n- `src/b.rs`\n  - 待证明\n"
    mutation = "functions=1\nkilled=1\nsigned_off=0\nvacuous=0\n"
    return summary, coverage, mutation


def _self_test_main_stdout() -> tuple[bool, object]:
    """Run this file's main() in a temp checkout and check stdout order."""
    import shutil

    summary, coverage, mutation = good_inputs("placeholder")
    script = Path(__file__).resolve()
    try:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts").mkdir()
            shutil.copy(script, root / "scripts" / "verus-final-summary.py")
            subprocess.run(["git", "init", "-q"], cwd=root, check=True, capture_output=True)
            subprocess.run(
                ["git", "-c", "commit.gpgsign=false", "commit", "--allow-empty", "-q", "-m", "empty"],
                cwd=root,
                check=True,
                capture_output=True,
                env={
                    **os.environ,
                    "GIT_AUTHOR_NAME": "self-test",
                    "GIT_AUTHOR_EMAIL": "self-test@example.com",
                    "GIT_COMMITTER_NAME": "self-test",
                    "GIT_COMMITTER_EMAIL": "self-test@example.com",
                },
            )
            head = subprocess.run(
                ["git", "rev-parse", "HEAD"], cwd=root, check=True, capture_output=True, text=True
            ).stdout.strip()
            summary = summary.replace("git_head=placeholder", f"git_head={head}")
            (root / "verification" / "logs").mkdir(parents=True)
            (root / "docs").mkdir()
            (root / "verification" / "logs" / "make-verus-summary.txt").write_text(summary, encoding="utf-8")
            (root / "docs" / "VERUS_COVERAGE.md").write_text(coverage, encoding="utf-8")
            (root / "verification" / "logs" / "verus-mutation-summary.txt").write_text(mutation, encoding="utf-8")
            env = os.environ.copy()
            env["PYTHONDONTWRITEBYTECODE"] = "1"
            done = subprocess.run(
                [sys.executable, str(root / "scripts" / "verus-final-summary.py")],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
            )
            rows = done.stdout.splitlines()
            final = (root / "verification" / "logs" / "verus-final-summary.txt").read_text(encoding="utf-8")
            ok = (
                done.returncode == 0
                and len(rows) >= 3
                and rows[0] == f"git_head={head}"
                and rows[1] == "git_dirty=false"
                and rows[-1].startswith("VERUS-SUMMARY ")
                and "status=PASS" in rows[-1]
                and final.count("\n") == 1
                and final.startswith("VERUS-SUMMARY ")
            )
            return ok, {"rc": done.returncode, "rows": rows, "stderr": done.stderr, "final": final}
    except (OSError, subprocess.SubprocessError) as exc:
        return False, str(exc)


def self_test() -> int:
    head = "abc"
    cases = []

    summary, coverage, mutation = good_inputs(head)
    problems, line = evaluate(summary, coverage, mutation, head)
    cases.append(("clean", problems == [] and "status=PASS" in line, problems))
    emitted = format_stdout(summary, line).splitlines()
    cases.append(
        (
            "stdout order",
            len(emitted) >= 3
            and emitted[0] == f"git_head={head}"
            and emitted[1] == "git_dirty=false"
            and emitted[-1].startswith("VERUS-SUMMARY ")
            and emitted[-1].endswith("status=PASS")
            and line == emitted[-1],
            emitted,
        )
    )

    bad = summary.replace("verus-syscall: verified=1 errors=0 success=True", "verus-syscall: verified=1 errors=1 success=False")
    problems, line = evaluate(bad, coverage, mutation, head)
    cases.append(("harness error", problems != [] and "status=FAIL" in line, problems))

    missing = "\n".join(line for line in summary.splitlines() if not line.startswith("verus-services"))
    problems, _line = evaluate(missing, coverage, mutation, head)
    cases.append(("missing harness", any("missing harness" in item for item in problems), problems))

    problems, _line = evaluate(summary.replace(f"git_head={head}", "git_head=stale"), coverage, mutation, head)
    cases.append(("stale log", any("git_head" in item for item in problems), problems))

    problems, _line = evaluate(summary, "- `src/a.rs`\n", mutation, head)
    cases.append(("deleted label", problems != [], problems))

    uncovered = coverage + "- `src/c.rs`\n  - 未覆盖\n"
    problems, line = evaluate(summary, uncovered, mutation, head)
    cases.append(("uncovered", any("未覆盖" in item for item in problems) and "uncovered:1" in line, problems))

    problems, _line = evaluate(summary, coverage, "functions=2\nkilled=1\nsigned_off=0\nvacuous=0\n", head)
    cases.append(("survivor", any("killed=" in item for item in problems), problems))

    problems, _line = evaluate(summary, coverage, "functions=1\nkilled=1\nsigned_off=1\nvacuous=0\n", head)
    cases.append(("signed-off", any("signed_off" in item for item in problems), problems))

    problems, _line = evaluate(summary, coverage, "", head)
    cases.append(("no mutation file body", any("missing" in item for item in problems), problems))

    problems, _line = evaluate(summary, coverage, "functions=1\nkilled=1\nsigned_off=0\nvacuous=2\n", head)
    cases.append(("vacuous", any("vacuous" in item for item in problems), problems))

    main_ok, main_detail = _self_test_main_stdout()
    cases.append(("main stdout", main_ok, main_detail))

    failed = [name for name, ok, _detail in cases if not ok]
    if failed or len(cases) != 12:
        print(f"verus-final-summary self-test failed: {failed}", file=sys.stderr)
        for name, ok, detail in cases:
            if not ok:
                print(f"  {name}: {detail}", file=sys.stderr)
        return 1
    print("verus-final-summary self-test passed")
    return 0


def main() -> int:
    if "--self-test" in sys.argv:
        return self_test()
    head = git_head()
    missing = [path for path in (SUMMARY, COVERAGE, MUTATION) if not path.is_file()]
    if missing:
        print("VERUS-SUMMARY status=FAIL", file=sys.stderr)
        for path in missing:
            print(f"missing {path}", file=sys.stderr)
        return 1
    problems, line = evaluate(
        SUMMARY.read_text(encoding="utf-8", errors="replace"),
        COVERAGE.read_text(encoding="utf-8", errors="replace"),
        MUTATION.read_text(encoding="utf-8", errors="replace"),
        head,
    )
    FINAL.write_text(line + "\n", encoding="utf-8")
    sys.stdout.write(format_stdout(SUMMARY.read_text(encoding="utf-8", errors="replace"), line))
    if problems:
        for problem in problems:
            print(problem, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""One SOP command for UT, IT, ST, and formal coverage.

`make sop-coverage` prints one SOP-COVERAGE-<class> line per class and a final
`SOP-COVERAGE ut=… it=… st=… formal=… status=PASS|FAIL log=… report=…` line.
A missing class is `missing`, status is FAIL, and the process exits non-zero.

ST's main figure is guest case coverage, not guest kernel line coverage.
`st_syscalls` is printed beside it. Formal coverage is
proved / (proved+pending+tcb+assumed+uncovered); `oos` is not in the denominator.
"""

from __future__ import annotations

import json
import os
import re
import secrets
import socket
import subprocess
import sys
import time
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
CONTEXT_PATH = ROOT / "target" / "hermes-tests" / "sop-coverage-context.json"
LAUNCHER_JOB_LOG = ROOT / "target" / "hermes-tests" / "sop-coverage.log"
UT_FLOOR = float(os.environ.get("SMROS_LLVM_COV_FAIL_UNDER", "87"))
LAUNCHER_HOST = os.environ.get("SMROS_VM_LAUNCHER_HOST", "127.0.0.1")
LAUNCHER_PORT = int(os.environ.get("SMROS_VM_LAUNCHER_PORT", "7070"))
POSIX_SELECTED = 1600
HERMES_SHARED = ROOT / "src" / "user_level" / "services" / "hermes_shell_logic_shared.rs"
SUMMARIZER_PATH = ROOT / "scripts" / "summarize-hermes-campaign.py"

LABELS = ("已证明", "待证明", "公理或可信计算基", "规范假设", "超出范围", "未覆盖")
FILE_RE = re.compile(r"^- `([^`]+)`\s*$")
LABEL_RE = re.compile(r"^  - (" + "|".join(LABELS) + r")\s*$")
VERUS_LINE_RE = re.compile(r"^VERUS-SUMMARY\b.*$", re.M)
COV_RE = re.compile(
    r"cov=proved:(\d+),pending:(\d+),tcb:(\d+),assumed:(\d+),oos:(\d+),uncovered:(\d+)"
)
GIT_HEAD_RE = re.compile(r"^git_head=([0-9a-fA-F]+)(-dirty)?\s*$", re.M)
GIT_DIRTY_RE = re.compile(r"^git_dirty=(true|false)\s*$", re.M)
SOP_BANNER_RE = re.compile(
    r"^Hermes test-all suite=(\S+)\b.*?iterations=(\d+)\b",
    re.M,
)
NONCE_RE = re.compile(r"^# nonce=([0-9a-f]+)\s*$", re.M)
LOG_HEAD_RE = re.compile(r"^# head=([0-9a-fA-F]+)\s*$", re.M)
LOG_RUN_RE = re.compile(r"^# run=(\S+)\s*$", re.M)
FINAL_FIELD_RE = re.compile(r"\b(head|dirty|run|nonce)=(\S+)")
ERRORS_RE = re.compile(r"\berrors=(\d+)\b")
SECTEST_CONST_RE = re.compile(r"pub const HERMES_SECTEST_ALL_CASES:\s*usize\s*=\s*(\d+)\s*;")
SUMMARIZER_SECTEST_RE = re.compile(r"^SECTEST_ALL_CASES\s*=\s*(\d+)\s*$", re.M)
SOP_DEFAULT_RE = re.compile(
    r"suite_kind == HERMES_SUITE_SOP \{.*?"
    r"if !iterations_seen \{\s*iterations = (\d+);",
    re.S,
)
CONST_RE = re.compile(r"^const (ARM64_SYS_[A-Z0-9_]+): u32 = (\d+);\s*$", re.M)
ENUM_ARM_RE = re.compile(r"^\s+([A-Za-z0-9]+)\s*=\s*(\d+)\s*,", re.M)
STUB_ARM_RE = re.compile(r"((?:\d+\s*\|\s*)*\d+)\s*=>")
PHASE_POSIX_RE = re.compile(
    r"^Hermes phase posixtest phase=\S+ selected=(\d+) pass=(\d+)\b",
    re.M,
)
PHASE_SECTEST_RE = re.compile(
    r"^Hermes phase sectest phase=\S+ pass=(\d+) fail=(\d+) xfail=(\d+) xpass=(\d+)"
    r"(?:.*\bids=(\d+)/(\d+))?",
    re.M,
)
PHASE_GUEST_RE = re.compile(
    r"^Hermes phase guest phase=\S+ pass=(\d+) fail=(\d+) unavailable=(\d+)",
    re.M,
)
POST_GUEST_RE = re.compile(r"^Post-guest stage (el0|skt|st) (PASS|FAIL|not-run)\s*$", re.M)
SUMMARY_RE = re.compile(
    r"^SOP-COVERAGE ut=(\S+) it=(\S+) st=(\S+) formal=(\S+) status=(PASS|FAIL) "
    r"log=(\S+) report=(\S+)\s*$"
)


def _strip_host_stamp(line: str) -> str:
    return re.sub(r"^\[[0-9T:Z+-]+\]\s+", "", line)


def percent(hit: int, total: int) -> str | None:
    if total <= 0:
        return None
    return f"{hit * 100 / total:.1f}%"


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


def git_dirty_now() -> bool:
    """True when tracked files differ from HEAD. `target/` is gitignored."""
    result = subprocess.run(
        ["git", "status", "--porcelain"],
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        return True
    return bool(result.stdout.strip())


def git_short() -> str:
    result = subprocess.run(
        ["git", "rev-parse", "--short=12", "HEAD"],
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        return "unknown"
    return result.stdout.strip() or "unknown"


def commits_match(logged: str, head: str) -> bool:
    logged = logged.strip().lower()
    head = head.strip().lower()
    if not logged or not head or not re.fullmatch(r"[0-9a-f]+", logged):
        return False
    if not re.fullmatch(r"[0-9a-f]+", head):
        return False
    if logged == head:
        return True
    if len(logged) >= 7 and head.startswith(logged):
        return True
    if len(head) >= 7 and logged.startswith(head):
        return True
    return False


def module_of(path: str) -> str | None:
    """File-level Verus rows count only src/ and verification/. Not target or third_party."""
    parts = path.split("/")
    if path.startswith("src/") and len(parts) >= 2:
        return "/".join(parts[:2])
    if path.startswith("verification/") and len(parts) >= 2:
        return "/".join(parts[:2])
    return None


def read_registered_counts() -> tuple[int, int, int]:
    """(sectest, posix, sop default iterations) from source, not a frozen 106.

    Sectest must be the same number in the guest constant and the summarizer.
    Posix selected is the summarizer's `selected=1600` requirement. SOP
    iterations is the default assigned when the guest command omits the word.
    """
    shared = HERMES_SHARED.read_text(encoding="utf-8", errors="replace")
    summarizer = SUMMARIZER_PATH.read_text(encoding="utf-8", errors="replace")
    sectest_match = SECTEST_CONST_RE.search(shared)
    summarizer_match = SUMMARIZER_SECTEST_RE.search(summarizer)
    iterations_match = SOP_DEFAULT_RE.search(shared)
    if sectest_match is None or summarizer_match is None:
        raise RuntimeError("sectest registration missing from source")
    guest_sectest = int(sectest_match.group(1))
    summarizer_sectest = int(summarizer_match.group(1))
    if guest_sectest != summarizer_sectest:
        raise RuntimeError(
            f"sectest registration mismatch guest={guest_sectest} summarizer={summarizer_sectest}"
        )
    if iterations_match is None:
        raise RuntimeError("sop default iterations missing from hermes_shell_logic_shared.rs")
    if not re.search(r"selected=1600 pass=1600", summarizer):
        raise RuntimeError("summarizer no longer requires posixtest selected=1600")
    return guest_sectest, POSIX_SELECTED, int(iterations_match.group(1))


def verus_file_rows(text: str) -> list[tuple[str, int, int]]:
    grouped: dict[str, list[str]] = defaultdict(list)
    pending = None
    for raw in text.splitlines():
        file_match = FILE_RE.match(raw)
        if file_match:
            pending = file_match.group(1)
            continue
        label_match = LABEL_RE.match(raw)
        if pending is not None and label_match:
            module = module_of(pending)
            if module is not None:
                grouped[module].append(label_match.group(1))
            pending = None
    rows = []
    for module in sorted(grouped):
        labels = grouped[module]
        rows.append((module, sum(label == "已证明" for label in labels), len(labels)))
    return rows


def file_proved_ratio(text: str) -> tuple[int, int]:
    rows = verus_file_rows(text)
    return sum(item[1] for item in rows), sum(item[2] for item in rows)


def _counter(summary: dict, key: str) -> tuple[int, int]:
    block = summary.get(key) or {}
    return int(block.get("covered") or 0), int(block.get("count") or 0)


def parse_llvm_summary(data: dict) -> dict | None:
    """Line/region/function totals for files under src/, ignoring host lib.rs."""
    try:
        files = data["data"][0]["files"]
    except (KeyError, IndexError, TypeError):
        return None
    line_hit = line_total = region_hit = region_total = func_hit = func_total = 0
    seen = 0
    for item in files:
        filename = str(item.get("filename") or "")
        if "/src/" not in filename:
            continue
        if filename.endswith("tests/host/src/lib.rs"):
            continue
        summary = item.get("summary") or {}
        covered, count = _counter(summary, "lines")
        if count <= 0:
            continue
        seen += 1
        line_hit += covered
        line_total += count
        region_covered, region_count = _counter(summary, "regions")
        func_covered, func_count = _counter(summary, "functions")
        region_hit += region_covered
        region_total += region_count
        func_hit += func_covered
        func_total += func_count
    if seen == 0 or line_total <= 0:
        return None
    return {
        "lines_covered": line_hit,
        "lines_total": line_total,
        "regions_covered": region_hit,
        "regions_total": region_total,
        "functions_covered": func_hit,
        "functions_total": func_total,
        "percent": percent(line_hit, line_total),
    }


def load_json(path: Path) -> dict | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None


def run_llvm(mode: str, dest: Path, log) -> dict | None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["PATH"] = f"{Path.home() / '.cargo' / 'bin'}:{env.get('PATH', '')}"
    target = ROOT / "target" / "llvm-cov" / f"sop-{mode}"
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
        str(dest),
        "--lib" if mode == "ut" else "--test",
    ]
    if mode == "it":
        cmd.append("*")
    host = subprocess.run(
        ["rustc", "-vV"],
        check=False,
        capture_output=True,
        text=True,
    )
    host_target = ""
    for line in (host.stdout or "").splitlines():
        if line.startswith("host: "):
            host_target = line.split(":", 1)[1].strip()
    if host_target:
        cmd.extend(["--target", host_target])
    jobs = os.environ.get("CARGO_BUILD_JOBS", "")
    if jobs.isdecimal() and int(jobs) > 0:
        cmd.extend(["-j", jobs])
    log.write("$ " + " ".join(cmd) + "\n")
    log.flush()
    completed = subprocess.run(
        cmd,
        cwd="/",
        env={**env, "CARGO_TARGET_DIR": str(target)},
        check=False,
        capture_output=True,
        text=True,
    )
    log.write(completed.stdout or "")
    log.write(completed.stderr or "")
    log.write(f"\n# llvm {mode} rc={completed.returncode}\n")
    log.flush()
    if completed.returncode != 0 or not dest.is_file():
        return None
    data = load_json(dest)
    if data is None:
        return None
    return parse_llvm_summary(data)


def parse_formal_line(line: str) -> dict | None:
    cov = COV_RE.search(line)
    if not cov or not line.startswith("VERUS-SUMMARY"):
        return None
    counts = {
        "proved": int(cov.group(1)),
        "pending": int(cov.group(2)),
        "tcb": int(cov.group(3)),
        "assumed": int(cov.group(4)),
        "oos": int(cov.group(5)),
        "uncovered": int(cov.group(6)),
    }
    status = "FAIL"
    status_match = re.search(r"\bstatus=(PASS|FAIL)\b", line)
    if status_match:
        status = status_match.group(1)
    denominator = (
        counts["proved"]
        + counts["pending"]
        + counts["tcb"]
        + counts["assumed"]
        + counts["uncovered"]
    )
    return {
        "counts": counts,
        "status": status,
        "denominator": denominator,
        "percent": percent(counts["proved"], denominator),
        "line": line.strip(),
    }


def _git_head_tokens(text: str) -> list[tuple[str, bool]]:
    """(sha, dirty-suffix) for each git_head= line. The suffix is not part of the sha."""
    found = []
    for match in GIT_HEAD_RE.finditer(text):
        found.append((match.group(1), bool(match.group(2))))
    return found


def formal_from_log(text: str, head: str, formal_log_path: Path | None = None) -> dict:
    """Return a formal measurement, or a missing reason.

    The log itself must carry `git_head=` and `git_dirty=false` for this HEAD.
    A sibling summary file is not a substitute. `errors` must be 0 and
    `status` must be PASS. `oos` is never part of the denominator.
    """
    del formal_log_path
    lines = VERUS_LINE_RE.findall(text)
    if not lines:
        return {"state": "missing", "reason": "no-verus-summary"}
    parsed = parse_formal_line(lines[-1])
    if parsed is None:
        return {"state": "missing", "reason": "bad-verus-summary"}
    heads = _git_head_tokens(text)
    dirties = GIT_DIRTY_RE.findall(text)
    if not heads:
        return {"state": "missing", "reason": "no-git-head", "hint": "rerun make verus"}
    logged, logged_suffix = heads[-1]
    if logged_suffix:
        return {"state": "missing", "reason": "dirty", "logged": logged, "head": head}
    if not dirties or dirties[-1] != "false":
        return {"state": "missing", "reason": "no-git-dirty" if not dirties else "dirty"}
    if not commits_match(logged, head):
        return {
            "state": "missing",
            "reason": "commit-mismatch",
            "hint": "rerun make verus",
            "logged": logged,
            "head": head,
        }
    if parsed["percent"] is None:
        return {"state": "missing", "reason": "empty-denominator", "detail": parsed}
    errors_match = ERRORS_RE.search(parsed["line"])
    errors = int(errors_match.group(1)) if errors_match else None
    if errors != 0 or parsed["status"] != "PASS":
        return {"state": "fail", "detail": parsed, "errors": errors}
    return {"state": "pass", "detail": parsed}


def cbmc_pair(log_name: str, kind: str) -> tuple[str, str]:
    """(figure, reason). A missing log is `missing`, not a silent n/a."""
    path = ROOT / "verification" / "logs" / log_name
    if not path.is_file():
        return "missing", f"no-{kind}-log"
    text = path.read_text(encoding="utf-8", errors="replace")
    if kind == "futex":
        covered = re.findall(r"\*\* (\d+) of (\d+) covered", text)
        if not covered:
            return "missing", "no-futex-figure"
        return f"{int(covered[-1][0])}/{int(covered[-1][1])}", ""
    hit = len(re.findall(r"got=SUCCESSFUL", text))
    total = len(re.findall(r"^expect_", text, re.M))
    if total <= 0:
        return "missing", "no-signal-wake-figure"
    return f"{hit}/{total}", ""


def _strip_rust_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//.*?$", "", text, flags=re.M)


def _balanced_block(text: str, signature: str) -> str:
    start = text.find(signature)
    if start < 0:
        return ""
    brace = text.find("{", start)
    if brace < 0:
        return ""
    depth = 0
    for index in range(brace, len(text)):
        char = text[index]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return text[start : index + 1]
    return text[start:]


def registered_linux_syscalls(syscall_rs: str, logic_rs: str) -> set[int]:
    """Syscall numbers the Linux dispatcher actually handles.

    Explicit `ARM64_SYS_*` arms, `LinuxSyscall::Name` arms, and audited stubs.
    Numbers only known as ENOSYS interfaces are not registered handlers.
    """
    consts = {name: int(value) for name, value in CONST_RE.findall(syscall_rs)}
    enum_body = _strip_rust_comments(_balanced_block(syscall_rs, "pub enum LinuxSyscall"))
    enum_values = {name: int(value) for name, value in ENUM_ARM_RE.findall(enum_body)}
    dispatch = _strip_rust_comments(_balanced_block(syscall_rs, "pub fn dispatch_linux_syscall"))
    numbers: set[int] = set()
    for name in re.findall(r"\bARM64_SYS_[A-Z0-9_]+\b", dispatch):
        if name in consts:
            numbers.add(consts[name])
    for name in re.findall(r"LinuxSyscall::([A-Za-z0-9]+)", dispatch):
        if name in enum_values:
            numbers.add(enum_values[name])
    stub = _strip_rust_comments(_balanced_block(logic_rs, "pub(crate) fn linux_audited_stub"))
    for arm in STUB_ARM_RE.findall(stub):
        for piece in arm.split("|"):
            piece = piece.strip()
            if piece.isdecimal():
                numbers.add(int(piece))
    return numbers


def _last_match(pattern: re.Pattern[str], text: str) -> re.Match[str] | None:
    found = None
    for match in pattern.finditer(text):
        found = match
    return found


def _serial_commit_reason(serial: str, post_guest: str, head: str) -> str | None:
    """None when serial and post-guest commits match HEAD and are clean."""
    heads = _git_head_tokens(serial)
    if not heads:
        return "commit-mismatch"
    logged, suffix = heads[-1]
    dirties = GIT_DIRTY_RE.findall(serial)
    if suffix or (dirties and dirties[-1] != "false"):
        return "dirty"
    if not commits_match(logged, head):
        return "commit-mismatch"
    post_heads = _git_head_tokens(post_guest)
    post_dirties = GIT_DIRTY_RE.findall(post_guest)
    if post_heads:
        post_logged, post_suffix = post_heads[-1]
        if post_suffix or (post_dirties and post_dirties[-1] != "false"):
            return "dirty"
        if not commits_match(post_logged, head):
            return "commit-mismatch"
    return None


def _suite_reason(serial: str, sop_iterations: int) -> str | None:
    banners = list(SOP_BANNER_RE.finditer(serial))
    sop = [item for item in banners if item.group(1) == "sop"]
    if len(sop) != 1:
        if any(item.group(1) == "smoke" for item in banners):
            return "suite-not-sop"
        return "suite-not-sop"
    if int(sop[0].group(2)) != sop_iterations:
        return "iterations"
    return None


def parse_st(
    serial: str,
    post_guest: str,
    registered: set[int],
    head: str,
    sectest_registered_expected: int,
    posix_expected: int,
    sop_iterations: int,
) -> dict:
    """Case coverage, or `{"reason": ...}` when the run is not this SOP.

    The serial must belong to this HEAD, be clean, be suite=sop, and use the
    SOP default iteration count. Sectest and posixtest registration counts come
    from source. A wrong registration is `missing`. A functional failure
    (stage FAIL, guest fail>0, posix pass!=selected, or sectest
    fail/xfail/xpass>0) keeps the numbers and sets `sop-functional`.
    Syscall ratios are not read from err_list or PosixCoverageTracker text.
    """
    if not serial.strip():
        return {"reason": "no-serial"}
    commit_reason = _serial_commit_reason(serial, post_guest, head)
    if commit_reason:
        return {"reason": commit_reason}
    suite_reason = _suite_reason(serial, sop_iterations)
    if suite_reason:
        return {"reason": suite_reason}
    posix = _last_match(PHASE_POSIX_RE, serial)
    sectest = _last_match(PHASE_SECTEST_RE, serial)
    guest = _last_match(PHASE_GUEST_RE, serial)
    if posix is None or sectest is None or guest is None:
        return {"reason": "run-dir-unparsed"}
    stages = {}
    for match in POST_GUEST_RE.finditer(post_guest):
        stages[match.group(1)] = match.group(2)
    if any(name not in stages for name in ("el0", "skt", "st")):
        return {"reason": "post-guest-missing"}
    posix_selected = int(posix.group(1))
    posix_pass = int(posix.group(2))
    if posix_selected != posix_expected:
        return {"reason": "posix-count"}
    if not sectest.group(6):
        return {"reason": "sectest-count"}
    sectest_registered = int(sectest.group(6))
    sectest_ids = int(sectest.group(5))
    sectest_pass = int(sectest.group(1))
    sectest_fail = int(sectest.group(2))
    sectest_xfail = int(sectest.group(3))
    sectest_xpass = int(sectest.group(4))
    if sectest_registered != sectest_registered_expected or sectest_ids != sectest_registered:
        return {"reason": "sectest-count"}
    guest_pass = int(guest.group(1))
    guest_fail = int(guest.group(2))
    guest_unavailable = int(guest.group(3))
    guest_registered = guest_pass + guest_fail + guest_unavailable
    if guest_registered <= 0:
        return {"reason": "run-dir-unparsed"}
    post_pass = sum(1 for name in ("el0", "skt", "st") if stages[name] == "PASS")
    post_fail = any(stages[name] == "FAIL" for name in ("el0", "skt", "st"))
    functional = (
        post_fail
        or guest_fail > 0
        or posix_pass != posix_selected
        or sectest_pass != sectest_registered
        or sectest_fail != 0
        or sectest_xfail != 0
        or sectest_xpass != 0
    )
    passed = posix_pass + sectest_pass + guest_pass + post_pass
    registered_cases = posix_selected + sectest_registered + guest_registered + 3
    # err_list buckets and PosixCoverageTracker ratios are not syscall ids.
    del registered
    syscall_figure = "unmeasured"
    syscall_reason = "no-syscall-trace"
    result = {
        "percent": percent(passed, registered_cases),
        "cases_passed": passed,
        "cases_registered": registered_cases,
        "posixtest": f"{posix_pass}/{posix_selected}",
        "sectest": f"{sectest_pass}/{sectest_registered}",
        "guest": f"{guest_pass}/{guest_registered}",
        "post_guest": ",".join(f"{name}:{stages[name]}" for name in ("el0", "skt", "st")),
        "st_syscalls": syscall_figure,
        "st_syscalls_reason": syscall_reason,
        "suite": "sop",
        "iterations": str(sop_iterations),
        "note": "not-guest-kernel-line-coverage",
        "st_status": "FAIL" if functional else "PASS",
    }
    if functional:
        result["reason"] = "sop-functional"
    return result


def legacy_lines(verus_text: str, ut: dict | None, it: dict | None, st: dict | None) -> list[str]:
    """Old `SOP coverage <layer>` lines. Kept so hermes-sop logs stay readable."""
    rows = verus_file_rows(verus_text) if verus_text else []
    lines = []

    def emit(name: str, pairs: list[tuple[str, int, int]]) -> None:
        hit = sum(item[1] for item in pairs)
        total = sum(item[2] for item in pairs)
        rate = percent(hit, total) or "n/a"
        lines.append(f"SOP coverage {name} rate={rate} modules={len(pairs)}")
        for module, module_hit, module_total in pairs:
            lines.append(
                f"SOP coverage {name} module={module} "
                f"covered={module_hit}/{module_total} rate={percent(module_hit, module_total) or 'n/a'}"
            )

    emit("verus", rows)
    # CBMC stays a side figure, same as the previous script.
    futex, _futex_reason = cbmc_pair("cbmc-futex.log", "futex")
    wake, _wake_reason = cbmc_pair("signal-wake-model.log", "signal-wake")
    lines.append(f"SOP coverage cbmc futex={futex} signal-wake={wake}")
    for name, measured in (("it", it), ("ut", ut)):
        if measured is None:
            lines.append(f"SOP coverage {name} rate=n/a modules=0")
        else:
            lines.append(
                f"SOP coverage {name} rate={measured['percent']} modules=1 "
                f"lines={measured['lines_covered']}/{measured['lines_total']}"
            )
    if st is None:
        lines.append("SOP coverage st rate=n/a modules=0")
    else:
        lines.append(
            f"SOP coverage st rate={st['percent']} "
            f"cases={st['cases_passed']}/{st['cases_registered']} "
            f"syscalls={st.get('st_syscalls', 'unmeasured')}"
        )
    return lines


def class_line(kind: str, body: str) -> str:
    return f"SOP-COVERAGE-{kind} {body}"


def render(measured: dict, log_path: Path, report_path: Path) -> tuple[list[str], int]:
    lines: list[str] = []
    failed = False

    def missing(kind: str, reason: str) -> None:
        nonlocal failed
        failed = True
        extra = f" hint={measured.get(kind, {}).get('hint')}" if measured.get(kind, {}).get("hint") else ""
        lines.append(class_line(kind, f"{kind.lower()}=missing reason={reason}{extra}".rstrip()))

    ut = measured.get("ut")
    if not ut or not ut.get("percent"):
        missing("UT", (ut or {}).get("reason", "no-llvm-summary"))
        ut_field = "missing"
    else:
        floor_ok = float(ut["percent"].rstrip("%")) + 1e-9 >= UT_FLOOR
        if not floor_ok:
            failed = True
        lines.append(
            class_line(
                "UT",
                "ut={percent} ut_lines={lines_covered}/{lines_total} "
                "regions={regions_covered}/{regions_total} "
                "functions={functions_covered}/{functions_total} "
                "floor={floor}% floor_status={floor_status} source=cargo-llvm-cov --lib".format(
                    floor=f"{UT_FLOOR:.0f}",
                    floor_status="PASS" if floor_ok else "FAIL",
                    **ut,
                ),
            )
        )
        ut_field = ut["percent"]

    it = measured.get("it")
    if not it or not it.get("percent"):
        missing("IT", (it or {}).get("reason", "no-llvm-summary"))
        it_field = "missing"
    else:
        lines.append(
            class_line(
                "IT",
                "it={percent} it_lines={lines_covered}/{lines_total} "
                "regions={regions_covered}/{regions_total} "
                "functions={functions_covered}/{functions_total} "
                "source=cargo-llvm-cov --test '*'".format(**it),
            )
        )
        it_field = it["percent"]

    st = measured.get("st")
    if not st or not st.get("percent"):
        missing("ST", (st or {}).get("reason", "no-run-dir"))
        st_field = "missing"
    else:
        fields = dict(st)
        fields.setdefault("source", "SOP_RUN_DIR")
        syscall = fields.get("st_syscalls", "unmeasured")
        syscall_reason = fields.get("st_syscalls_reason") or ""
        syscall_text = f"st_syscalls={syscall}"
        if syscall == "unmeasured":
            syscall_text += f" reason={syscall_reason or 'no-syscall-trace'}"
        lines.append(
            class_line(
                "ST",
                "st={percent} st_cases={cases_passed}/{cases_registered} "
                "{syscall_text} "
                "posixtest={posixtest} sectest={sectest} guest={guest} "
                "post_guest={post_guest} suite={suite} iterations={iterations} "
                "st_status={st_status} note={note} source={source}".format(
                    syscall_text=syscall_text, **fields
                ),
            )
        )
        st_field = st["percent"]
        if st.get("st_status") == "FAIL":
            failed = True

    formal = measured.get("formal") or {"state": "missing", "reason": "no-formal-log"}
    cbmc_side = measured.get("formal_cbmc", "missing")
    if formal.get("state") == "missing":
        failed = True
        hint = f" hint={formal['hint']}" if formal.get("hint") else ""
        lines.append(
            class_line(
                "FORMAL",
                f"formal=missing reason={formal.get('reason', 'missing')}{hint} "
                f"formal_cbmc={cbmc_side}",
            )
        )
        formal_field = "missing"
    elif formal.get("state") == "fail":
        failed = True
        detail = formal["detail"]
        counts = detail["counts"]
        cov = ",".join(f"{key}:{counts[key]}" for key in ("proved", "pending", "tcb", "assumed", "oos", "uncovered"))
        lines.append(
            class_line(
                "FORMAL",
                f"formal=FAIL formal_rate={detail['percent']} formal_cov={cov} "
                f"formal_files={measured.get('formal_files', 'n/a')} "
                f"formal_cbmc={cbmc_side} "
                "source=VERUS-SUMMARY errors-or-status",
            )
        )
        formal_field = "FAIL"
    else:
        detail = formal["detail"]
        counts = detail["counts"]
        cov = ",".join(f"{key}:{counts[key]}" for key in ("proved", "pending", "tcb", "assumed", "oos", "uncovered"))
        lines.append(
            class_line(
                "FORMAL",
                f"formal={detail['percent']} formal_cov={cov} "
                f"formal_files={measured.get('formal_files', 'n/a')} "
                f"formal_cbmc={cbmc_side} "
                "source=VERUS-SUMMARY errors=0 status=PASS",
            )
        )
        formal_field = detail["percent"]

    status = "FAIL" if failed else "PASS"
    dirty = "true" if measured.get("dirty") else "false"
    head = measured.get("head") or ""
    run = measured.get("run") or "-"
    lines.append(
        "SOP-COVERAGE "
        f"ut={ut_field} it={it_field} st={st_field} formal={formal_field} "
        f"status={status} log={log_path} report={report_path} "
        f"head={head} dirty={dirty} run={run}"
    )
    cbmc_reason = measured.get("formal_cbmc_reason") or ""
    if cbmc_side == "missing" or "missing" in cbmc_side:
        reason = cbmc_reason or "no-cbmc-log"
        lines.append(f"formal_cbmc=missing reason={reason}")
    return lines, (1 if failed else 0)


def _unstamped(text: str) -> str:
    """Drop the host `[timestamp]` prefix the campaign logger adds."""
    return "\n".join(_strip_host_stamp(line) for line in text.splitlines())


def read_run(run_dir: Path) -> tuple[str, str]:
    """Serial comes only from serial.log. Another *.log is not a substitute."""
    serial = ""
    post = ""
    serial_path = run_dir / "serial.log"
    if serial_path.is_file():
        serial = serial_path.read_text(encoding="utf-8", errors="replace")
    for name in ("post-guest.log", "post-guest.txt"):
        post_path = run_dir / name
        if post_path.is_file():
            post = post_path.read_text(encoding="utf-8", errors="replace")
            break
    return _unstamped(serial), _unstamped(post)


def coverage_fragment(lines: list[str], measured: dict) -> str:
    final = lines[-1]
    ut = measured.get("ut") or {}
    it = measured.get("it") or {}
    st = measured.get("st") or {}
    formal = measured.get("formal") or {}
    detail = formal.get("detail") or {}
    counts = detail.get("counts") or {}

    def cell(value, fallback="缺失"):
        return value if value else fallback

    rows = [
        ("UT", cell(ut.get("percent")), f"{ut.get('lines_covered', '—')}/{ut.get('lines_total', '—')}", "cargo llvm-cov --lib，src/ 行覆盖，忽略 tests/host/src/lib.rs"),
        ("IT", cell(it.get("percent")), f"{it.get('lines_covered', '—')}/{it.get('lines_total', '—')}", "cargo llvm-cov --test '*'，只含集成测试目标，不含 lib 单测；不设下限"),
        (
            "ST",
            cell(st.get("percent")),
            f"cases {st.get('cases_passed', '—')}/{st.get('cases_registered', '—')}; syscalls {st.get('syscalls_hit', '—')}/{st.get('syscalls_registered', '—')}",
            "用例覆盖，不是客人内核行覆盖",
        ),
        (
            "形式化",
            cell(detail.get("percent") if formal.get("state") == "pass" else ("FAIL" if formal.get("state") == "fail" else None)),
            "proved/(proved+pending+tcb+assumed+uncovered)，oos 不计入",
            f"cov={counts}" if counts else formal.get("reason", "缺失"),
        ),
    ]
    table = ["| 类 | 覆盖率 | 分子/分母 | 口径 |", "| --- | --- | --- | --- |"]
    for row in rows:
        table.append("| " + " | ".join(row) + " |")
    return (
        "## 覆盖率（UT/IT/ST/形式化）\n\n"
        + "\n".join(table)
        + "\n\nSOP-COVERAGE 原文：\n\n```\n"
        + "\n".join(lines)
        + "\n```\n\n"
        + f"命令行日志原文：`{measured.get('log')}`\n"
    )


def new_out_dir(explicit: str | None) -> Path:
    if explicit:
        path = Path(explicit)
        if not path.is_absolute():
            path = ROOT / path
        path.mkdir(parents=True, exist_ok=True)
        return path
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    path = ROOT / "target" / "coverage" / "sop" / f"{stamp}-{git_short()}"
    path.mkdir(parents=True, exist_ok=True)
    return path


def measure(args: dict, log) -> dict:
    head = git_head()
    # In-process callers may pass parsed paths. The CLI and launcher context reject them.
    ut_json = args.get("ut_json")
    it_json = args.get("it_json")
    out_dir: Path = args["out_dir"]
    if ut_json:
        ut = parse_llvm_summary(load_json(Path(ut_json)) or {})
    elif args.get("no_llvm"):
        ut = None
    else:
        ut = run_llvm("ut", out_dir / "ut-summary.json", log)
    if ut is None:
        ut = {"reason": "no-llvm-summary"}
    if it_json:
        it = parse_llvm_summary(load_json(Path(it_json)) or {})
    elif args.get("no_llvm"):
        it = None
    else:
        it = run_llvm("it", out_dir / "it-summary.json", log)
    if it is None:
        it = {"reason": "no-llvm-summary"}

    run_dir = args.get("run_dir")
    st: dict | None
    run_name = ""
    if run_dir:
        run_path = Path(run_dir)
        run_name = run_path.name
        serial, post = read_run(run_path)
        log.write(f"# ST run_dir={run_dir} serial_bytes={len(serial)} post_bytes={len(post)}\n")
        registered = load_registered_syscalls()
        sectest_n, posix_n, sop_iterations = read_registered_counts()
        st = parse_st(serial, post, registered, head, sectest_n, posix_n, sop_iterations)
        st["source"] = str(run_dir)
    else:
        st = {"reason": "no-run-dir"}

    formal_log = args.get("formal_log")
    formal_text = ""
    if formal_log and Path(formal_log).is_file():
        formal_text = Path(formal_log).read_text(encoding="utf-8", errors="replace")
        log.write(f"# FORMAL_LOG={formal_log} bytes={len(formal_text)}\n")
        formal = formal_from_log(formal_text, head, Path(formal_log))
    else:
        formal = {"state": "missing", "reason": "no-formal-log", "hint": "rerun make verus"}
    coverage_doc = ROOT / "docs" / "VERUS_COVERAGE.md"
    coverage_text = coverage_doc.read_text(encoding="utf-8") if coverage_doc.is_file() else ""
    proved, files = file_proved_ratio(coverage_text)
    formal_files = f"{proved}/{files}" if files else "n/a"
    futex, futex_reason = cbmc_pair("cbmc-futex.log", "futex")
    wake, wake_reason = cbmc_pair("signal-wake-model.log", "signal-wake")
    if futex == "missing" or wake == "missing":
        formal_cbmc = "missing"
        reasons = [item for item in (futex_reason, wake_reason) if item]
        formal_cbmc_reason = "+".join(reasons) or "no-cbmc-log"
    else:
        formal_cbmc = f"futex={futex},signal-wake={wake}"
        formal_cbmc_reason = ""
    legacy = legacy_lines(coverage_text, ut if ut.get("percent") else None, it if it.get("percent") else None, st if st and st.get("percent") else None)
    return {
        "head": head,
        "dirty": git_dirty_now(),
        "run": run_name,
        "ut": ut,
        "it": it,
        "st": st,
        "formal": formal,
        "formal_files": formal_files,
        "formal_cbmc": formal_cbmc,
        "formal_cbmc_reason": formal_cbmc_reason,
        "legacy": legacy,
    }


def load_registered_syscalls() -> set[int]:
    syscall_rs = (ROOT / "src" / "syscall" / "syscall.rs").read_text(encoding="utf-8", errors="replace")
    logic_rs = (ROOT / "src" / "syscall" / "syscall_logic_shared.rs").read_text(encoding="utf-8", errors="replace")
    return registered_linux_syscalls(syscall_rs, logic_rs)


def write_outputs(out_dir: Path, measured: dict, lines: list[str], log_handle) -> tuple[Path, Path]:
    log_path = out_dir / "coverage.log"
    report_path = out_dir / "coverage.md"
    # The handle is already this file. Flush before the fragment records the path.
    measured["log"] = str(log_path)
    fragment = coverage_fragment(lines, measured)
    report_path.write_text(fragment, encoding="utf-8")
    payload = {
        "head": measured.get("head"),
        "git_dirty": bool(measured.get("dirty")),
        "run": measured.get("run"),
        "status": "PASS" if any(line.startswith("SOP-COVERAGE ut=") and " status=PASS " in f" {line} " for line in lines) else "FAIL",
        "lines": lines,
        "ut": measured.get("ut"),
        "it": measured.get("it"),
        "st": measured.get("st"),
        "formal": {
            "state": (measured.get("formal") or {}).get("state"),
            "reason": (measured.get("formal") or {}).get("reason"),
            "hint": (measured.get("formal") or {}).get("hint"),
            "detail": (measured.get("formal") or {}).get("detail"),
        },
        "formal_files": measured.get("formal_files"),
        "formal_cbmc": measured.get("formal_cbmc"),
        "log": str(log_path),
        "report": str(report_path),
    }
    (out_dir / "coverage.json").write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    log_handle.write("\n".join(measured.get("legacy") or []) + "\n")
    log_handle.write("\n".join(lines) + "\n")
    log_handle.flush()
    return log_path, report_path


def execute(args: dict) -> int:
    if not args.get("run_dir"):
        print(
            "sop-coverage: SOP_RUN_DIR is required. "
            "Type `hermes test-all sop` in the guest shell, then rerun with SOP_RUN_DIR=<that run directory>.",
            file=sys.stderr,
        )
        return 2
    out_dir = new_out_dir(args.get("out_dir"))
    args["out_dir"] = out_dir
    log_path = out_dir / "coverage.log"
    head = git_head()
    dirty = git_dirty_now()
    with log_path.open("w", encoding="utf-8") as log:
        log.write(
            f"# sop-coverage head={head} git_dirty={'true' if dirty else 'false'} "
            f"utc={datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')}\n"
        )
        measured = measure(args, log)
        # Paths are known now; render embeds them. Rewrite once so the file matches stdout.
        report_path = out_dir / "coverage.md"
        lines, code = render(measured, log_path, report_path)
        write_outputs(out_dir, measured, lines, log)
    for line in (measured.get("legacy") or []):
        print(line)
    for line in lines:
        print(line)
    if code != 0:
        formal = measured.get("formal") or {}
        if formal.get("reason") == "commit-mismatch":
            print("formal log commit does not match HEAD; rerun make verus", file=sys.stderr)
    return code


def load_context(path: Path | None = None) -> dict:
    target = path or CONTEXT_PATH
    data = json.loads(target.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError("sop-coverage context must be an object")
    return data


def args_from_context(data: dict) -> dict:
    if data.get("ut_json") or data.get("it_json"):
        raise SystemExit("--ut-json/--it-json were removed; coverage JSON is not accepted from the launcher context")
    args = {
        "run_dir": data.get("run_dir") or "",
        "formal_log": data.get("formal_log") or "",
        "out_dir": data.get("out_dir") or "",
        "nonce": data.get("nonce") or "",
    }
    return {key: value for key, value in args.items() if value}


def launcher_exchange(payload: bytes) -> str:
    with socket.create_connection((LAUNCHER_HOST, LAUNCHER_PORT), timeout=3) as sock:
        sock.sendall(payload)
        chunks = []
        sock.settimeout(3)
        while True:
            try:
                chunk = sock.recv(65536)
            except socket.timeout:
                break
            if not chunk:
                break
            chunks.append(chunk)
            if b"\n" in chunk:
                break
    return b"".join(chunks).decode("utf-8", errors="replace")


def launcher_is_this_repo() -> bool:
    try:
        status = launcher_exchange(b"SMROS_VM_PING 1\nname=sop-coverage\nend\n")
    except OSError:
        return False
    fields = {}
    for part in status.split():
        if "=" in part:
            key, value = part.split("=", 1)
            fields[key] = value
    return fields.get("root") == str(ROOT)


def explicit_fail_line(reason: str, head: str, run: str) -> str:
    return (
        "SOP-COVERAGE ut=missing it=missing st=missing formal=missing "
        f"status=FAIL reason=launcher-{reason} head={head or 'missing'} run={run or '-'}"
    )


def launcher_log_is_fresh(text: str, nonce: str, head: str, run: str, submitted_at: float) -> bool:
    """The job log must be this request: nonce, head, run, and not an older file."""
    if not LAUNCHER_JOB_LOG.is_file():
        return False
    if LAUNCHER_JOB_LOG.stat().st_mtime + 1 < submitted_at:
        return False
    nonces = NONCE_RE.findall(text)
    heads = LOG_HEAD_RE.findall(text)
    runs = LOG_RUN_RE.findall(text)
    if not nonces or nonces[-1] != nonce:
        return False
    if not heads or not commits_match(heads[-1], head):
        return False
    if not runs or runs[-1] != run:
        return False
    return True


def request_launcher(run_dir: str, formal_log: str, passthrough: dict) -> int:
    CONTEXT_PATH.parent.mkdir(parents=True, exist_ok=True)
    if LAUNCHER_JOB_LOG.is_file():
        LAUNCHER_JOB_LOG.unlink()
    nonce = secrets.token_hex(8)
    head = git_head()
    run = Path(run_dir).name
    context = {"run_dir": run_dir, "formal_log": formal_log, "nonce": nonce, "head": head}
    context.update({key: value for key, value in passthrough.items() if value and key not in {"head"}})
    CONTEXT_PATH.write_text(json.dumps(context), encoding="utf-8")
    submitted_at = time.time()
    if launcher_is_this_repo():
        try:
            accepted = launcher_exchange(b"SMROS_TEST_RUN 1\njob=sop-coverage\nend\n")
        except OSError as exc:
            print(f"sop-coverage launcher rpc failed: {exc}; running the closed command", file=sys.stderr)
            return execute(args_from_context(context))
        token_match = re.search(r"\btoken=(\d+)", accepted)
        if token_match is None or not accepted.startswith("OK "):
            print(explicit_fail_line("rejected", head, run))
            print(accepted.strip(), file=sys.stderr)
            return 1
        token = token_match.group(1)
        deadline = datetime.now(timezone.utc).timestamp() + float(os.environ.get("SMROS_SOP_COVERAGE_TIMEOUT", "21600"))
        response = ""
        while datetime.now(timezone.utc).timestamp() < deadline:
            try:
                response = launcher_exchange(
                    f"SMROS_TEST_STATUS 1\njob=sop-coverage\ntoken={token}\nend\n".encode()
                )
            except OSError as exc:
                print(explicit_fail_line("status", head, run))
                print(f"sop-coverage launcher status failed: {exc}", file=sys.stderr)
                return 1
            if "running=1" not in response:
                break
            time.sleep(2)
        else:
            print(explicit_fail_line("timeout", head, run))
            return 1
        text = ""
        if LAUNCHER_JOB_LOG.is_file():
            text = LAUNCHER_JOB_LOG.read_text(encoding="utf-8", errors="replace")
        ok = response.startswith("OK ") and "status=0" in response and launcher_log_is_fresh(
            text, nonce, head, run, submitted_at
        )
        if ok:
            for line in text.splitlines():
                if line.startswith("SOP coverage ") or line.startswith("SOP-COVERAGE") or line.startswith("formal_cbmc="):
                    print(line)
            return 0
        if not LAUNCHER_JOB_LOG.is_file():
            reason = "no-log"
        elif not launcher_log_is_fresh(text, nonce, head, run, submitted_at):
            reason = "nonce"
        else:
            reason = "ERR"
        print(explicit_fail_line(reason, head, run))
        return 1
    print(
        "sop-coverage launcher is down or bound to another checkout; running the closed command directly",
        file=sys.stderr,
    )
    return execute(args_from_context(context))


def parse_cli(argv: list[str]) -> dict:
    args = {
        "run_dir": "",
        "formal_log": "",
        "out_dir": "",
        "from_launcher_context": False,
        "request_launcher": False,
        "legacy_lines": False,
        "self_test": False,
        "no_llvm": False,
    }
    index = 0
    while index < len(argv):
        item = argv[index]
        if item == "--head":
            raise SystemExit("--head was removed; head is always git rev-parse HEAD")
        if item in {"--ut-json", "--it-json"}:
            raise SystemExit(f"{item} was removed; coverage JSON cannot be injected on the command line")
        if item == "--qemu-fallback":
            raise SystemExit("--qemu-fallback was removed; pass --run-dir from a hermes test-all sop run")
        if item in {"--run-dir", "--formal-log", "--out-dir"}:
            if index + 1 >= len(argv):
                raise SystemExit(f"missing value for {item}")
            args[item[2:].replace("-", "_")] = argv[index + 1]
            index += 2
            continue
        if item == "--from-launcher-context":
            args["from_launcher_context"] = True
            index += 1
            continue
        if item == "--request-launcher":
            args["request_launcher"] = True
            index += 1
            continue
        if item == "--legacy-lines":
            args["legacy_lines"] = True
            index += 1
            continue
        if item == "--no-llvm":
            args["no_llvm"] = True
            index += 1
            continue
        if item == "--self-test":
            args["self_test"] = True
            index += 1
            continue
        raise SystemExit(f"unknown argument {item}")
    return args


def self_test() -> int:
    """Pure checks that do not run llvm-cov or QEMU."""
    sample = {
        "data": [
            {
                "files": [
                    {
                        "filename": "/repo/src/kernel/foo.rs",
                        "summary": {
                            "lines": {"covered": 90, "count": 100},
                            "regions": {"covered": 8, "count": 10},
                            "functions": {"covered": 3, "count": 4},
                        },
                    },
                    {
                        "filename": "/repo/tests/host/src/lib.rs",
                        "summary": {"lines": {"covered": 0, "count": 1000}},
                    },
                ]
            }
        ]
    }
    parsed = parse_llvm_summary(sample)
    if not parsed or parsed["lines_covered"] != 90 or parsed["lines_total"] != 100:
        print("llvm summary counted host lib.rs or dropped src", file=sys.stderr)
        return 1
    formal = parse_formal_line(
        "VERUS-SUMMARY verified=1 errors=0 files=2 "
        "cov=proved:1,pending:0,tcb:0,assumed:0,oos:9,uncovered:1 "
        "mutation=1/1 signed_off=0 status=PASS"
    )
    if formal is None or formal["denominator"] != 2 or formal["percent"] != "50.0%":
        print(f"oos leaked into the formal denominator: {formal}", file=sys.stderr)
        return 1
    sectest_n, posix_n, sop_iterations = read_registered_counts()
    bound = (
        "git_head=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"
        "git_dirty=false\n" + formal["line"] + "\n"
    )
    mismatched = formal_from_log(bound, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
    if mismatched.get("state") != "missing" or mismatched.get("reason") != "commit-mismatch":
        print(f"stale formal log was accepted: {mismatched}", file=sys.stderr)
        return 1
    no_dirty = formal_from_log(
        "git_head=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n" + formal["line"] + "\n",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    )
    if no_dirty.get("reason") != "no-git-dirty":
        print(f"formal log without git_dirty was accepted: {no_dirty}", file=sys.stderr)
        return 1
    dirty_formal = formal_from_log(
        "git_head=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\ngit_dirty=true\n" + formal["line"] + "\n",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    )
    if dirty_formal.get("reason") != "dirty":
        print(f"dirty formal log was accepted: {dirty_formal}", file=sys.stderr)
        return 1
    errors_lie = formal_from_log(
        "git_head=abc\ngit_dirty=false\n"
        "VERUS-SUMMARY verified=1 errors=5 files=1 "
        "cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:1 "
        "mutation=1/1 signed_off=0 status=PASS\n",
        "abc",
    )
    if errors_lie.get("state") != "fail":
        print(f"errors=5 status=PASS was accepted: {errors_lie}", file=sys.stderr)
        return 1
    failed = formal_from_log(
        "git_head=abc\ngit_dirty=false\nVERUS-SUMMARY verified=1 errors=1 files=1 "
        "cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0 "
        "mutation=1/1 signed_off=0 status=FAIL\n",
        "abc",
    )
    if failed.get("state") != "fail":
        print(f"VERUS-SUMMARY FAIL was not formal=FAIL: {failed}", file=sys.stderr)
        return 1
    serial = (
        "git_head=abc\n"
        "git_dirty=false\n"
        "Hermes test-all suite=sop iterations=" + str(sop_iterations) + " hostjobs_every=50\n"
        "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 unresolved=0 timeout=0 launch_errors=0\n"
        f"Hermes phase sectest phase=done pass={sectest_n} fail=0 xfail=0 xpass=0 ids={sectest_n}/{sectest_n} undef_pass=1 undef_fail=0 one_pass=1 one_fail=0\n"
        "Hermes phase guest phase=done pass=16 fail=0 unavailable=0\n"
        "Linux: calls=1 ok=1 err=1 enosys=0 err_list=172x1\n"
    )
    post = "Post-guest stage el0 PASS\nPost-guest stage skt PASS\nPost-guest stage st PASS\n"
    st = parse_st(serial, post, {172, 98}, "abc", sectest_n, posix_n, sop_iterations)
    if st.get("reason") or st["cases_passed"] != 1600 + sectest_n + 16 + 3:
        print(f"ST case parse failed: {st}", file=sys.stderr)
        return 1
    if st.get("st_syscalls") != "unmeasured":
        print(f"err_list alone was counted as syscall coverage: {st}", file=sys.stderr)
        return 1
    traced = serial + "PosixCoverageTracker tests=1/1\n"
    traced_st = parse_st(traced, post, {172, 98}, "abc", sectest_n, posix_n, sop_iterations)
    if traced_st.get("st_syscalls") != "unmeasured" or traced_st.get("st_syscalls_reason") != "no-syscall-trace":
        print(f"PosixCoverageTracker was counted as syscall coverage: {traced_st}", file=sys.stderr)
        return 1
    short_posix = serial.replace("selected=1600 pass=1600", "selected=1600 pass=1599")
    short_st = parse_st(short_posix, post, {172, 98}, "abc", sectest_n, posix_n, sop_iterations)
    if short_st.get("reason") != "sop-functional" or short_st.get("st_status") != "FAIL" or not short_st.get("percent"):
        print(f"posix pass<selected was not sop-functional: {short_st}", file=sys.stderr)
        return 1
    low_selected = serial.replace("selected=1600 pass=1600", "selected=1599 pass=1599")
    if parse_st(low_selected, post, {172}, "abc", sectest_n, posix_n, sop_iterations).get("reason") != "posix-count":
        print("selected=1599 was not posix-count", file=sys.stderr)
        return 1
    sect_fail = serial.replace(
        f"pass={sectest_n} fail=0 xfail=0 xpass=0",
        f"pass={sectest_n} fail=1 xfail=0 xpass=0",
    )
    sect_st = parse_st(sect_fail, post, {172, 98}, "abc", sectest_n, posix_n, sop_iterations)
    if sect_st.get("reason") != "sop-functional" or sect_st.get("st_status") != "FAIL" or not sect_st.get("percent"):
        print(f"sectest fail=1 was not sop-functional: {sect_st}", file=sys.stderr)
        return 1
    resumed = parse_st(
        serial
        + "Hermes resume test-all seed=1 from iteration 17/10000\n"
        + "Hermes resume test-all seed=1 from iteration 68/10000\n",
        post,
        {172, 98},
        "abc",
        sectest_n,
        posix_n,
        sop_iterations,
    )
    if resumed.get("reason") or resumed.get("st_status") != "PASS":
        print(f"one banner plus resume lines was rejected: {resumed}", file=sys.stderr)
        return 1
    banner = f"Hermes test-all suite=sop iterations={sop_iterations} hostjobs_every=50\n"
    doubled = parse_st(
        serial.replace(banner, banner + banner, 1),
        post,
        {172},
        "abc",
        sectest_n,
        posix_n,
        sop_iterations,
    )
    if doubled.get("reason") != "suite-not-sop":
        print(f"two banners were accepted: {doubled}", file=sys.stderr)
        return 1
    if parse_st(serial, "", {172}, "abc", sectest_n, posix_n, sop_iterations).get("reason") != "post-guest-missing":
        print("ST without post-guest was accepted", file=sys.stderr)
        return 1
    smoke = serial.replace("suite=sop", "suite=smoke").replace(f"iterations={sop_iterations}", "iterations=10")
    if parse_st(smoke, post, {172}, "abc", sectest_n, posix_n, sop_iterations).get("reason") != "suite-not-sop":
        print("suite=smoke was accepted as SOP ST", file=sys.stderr)
        return 1
    rows = verus_file_rows("- `target/foo.rs`\n  - 已证明\n- `src/kernel/a.rs`\n  - 已证明\n")
    if rows != [("src/kernel", 1, 1)]:
        print(f"target leaked into verus file rows: {rows}", file=sys.stderr)
        return 1
    print("sop-coverage self-test passed")
    return 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    args = parse_cli(argv)
    if args["from_launcher_context"]:
        if not CONTEXT_PATH.is_file():
            print(explicit_fail_line("no-context", git_head(), "-"))
            return 1
        merged = args_from_context(load_context())
        nonce = str(merged.get("nonce") or "")
        code = execute(merged)
        # The launcher copies this process's stdout into sop-coverage.log.
        # The stamp has to be on that stdout, not only inside coverage.log.
        if nonce:
            print(f"# nonce={nonce}")
            print(f"# head={git_head()}")
            print(f"# run={Path(merged.get('run_dir') or '-').name}")
        return code
    if args["request_launcher"]:
        if not args["run_dir"]:
            print("sop-coverage --request-launcher requires --run-dir", file=sys.stderr)
            return 2
        return request_launcher(
            args["run_dir"],
            args["formal_log"],
            {"out_dir": args["out_dir"]},
        )
    return execute(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

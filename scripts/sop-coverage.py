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
import socket
import subprocess
import sys
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
CONTEXT_PATH = ROOT / "target" / "hermes-tests" / "sop-coverage-context.json"
LAUNCHER_JOB_LOG = ROOT / "target" / "hermes-tests" / "sop-coverage.log"
UT_FLOOR = float(os.environ.get("SMROS_LLVM_COV_FAIL_UNDER", "87"))
LAUNCHER_HOST = os.environ.get("SMROS_VM_LAUNCHER_HOST", "127.0.0.1")
LAUNCHER_PORT = int(os.environ.get("SMROS_VM_LAUNCHER_PORT", "7070"))
REHEARSAL_DONE = Path("/home/gr/.smros-sop-rehearsal/outbox/DONE")
GATE_LOCK = Path("/tmp/smros-gate.lock")

LABELS = ("已证明", "待证明", "公理或可信计算基", "规范假设", "超出范围", "未覆盖")
FILE_RE = re.compile(r"^- `([^`]+)`\s*$")
LABEL_RE = re.compile(r"^  - (" + "|".join(LABELS) + r")\s*$")
VERUS_LINE_RE = re.compile(r"^VERUS-SUMMARY\b.*$", re.M)
COV_RE = re.compile(
    r"cov=proved:(\d+),pending:(\d+),tcb:(\d+),assumed:(\d+),oos:(\d+),uncovered:(\d+)"
)
GIT_HEAD_RE = re.compile(r"^git_head=([0-9a-fA-F]+)\s*$", re.M)
CONST_RE = re.compile(r"^const (ARM64_SYS_[A-Z0-9_]+): u32 = (\d+);\s*$", re.M)
ENUM_ARM_RE = re.compile(r"^\s+([A-Za-z0-9]+)\s*=\s*(\d+)\s*,", re.M)
STUB_ARM_RE = re.compile(r"((?:\d+\s*\|\s*)*\d+)\s*=>")
ERR_LIST_RE = re.compile(r"\berr_list=((?:\d+x\d+,?)+)")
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


def module_of(path: str) -> str:
    parts = path.split("/")
    if path.startswith("src/") and len(parts) >= 2:
        return "/".join(parts[:2])
    return parts[0]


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
            grouped[module_of(pending)].append(label_match.group(1))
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
        "--lib" if mode == "ut" else "--tests",
    ]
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


def formal_from_log(text: str, head: str, formal_log_path: Path | None = None) -> dict:
    """Return a formal measurement, or a missing reason.

    A VERUS-SUMMARY whose git commit is not HEAD is missing. The caller must
    rerun `make verus`. `oos` is never part of the denominator.
    """
    lines = VERUS_LINE_RE.findall(text)
    if not lines:
        return {"state": "missing", "reason": "no-verus-summary"}
    parsed = parse_formal_line(lines[-1])
    if parsed is None:
        return {"state": "missing", "reason": "bad-verus-summary"}
    logged = ""
    heads = GIT_HEAD_RE.findall(text)
    if heads:
        logged = heads[-1]
    else:
        summary_path = ROOT / "verification" / "logs" / "make-verus-summary.txt"
        final_path = ROOT / "verification" / "logs" / "verus-final-summary.txt"
        if summary_path.is_file() and final_path.is_file():
            summary_text = summary_path.read_text(encoding="utf-8", errors="replace")
            final_text = final_path.read_text(encoding="utf-8", errors="replace").strip()
            summary_heads = GIT_HEAD_RE.findall(summary_text)
            # `make verus` prints VERUS-SUMMARY from the summary file. A log that
            # is exactly that line belongs to the same run when the summary's
            # git_head matches HEAD.
            if summary_heads and final_text == parsed["line"]:
                logged = summary_heads[-1]
        if not logged and formal_log_path is not None:
            sibling = Path(formal_log_path).parent / "make-verus-summary.txt"
            if sibling.is_file():
                sibling_heads = GIT_HEAD_RE.findall(
                    sibling.read_text(encoding="utf-8", errors="replace")
                )
                if sibling_heads:
                    logged = sibling_heads[-1]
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
    if parsed["status"] != "PASS":
        return {"state": "fail", "detail": parsed}
    return {"state": "pass", "detail": parsed}


def cbmc_pair(log_name: str, kind: str) -> str:
    path = ROOT / "verification" / "logs" / log_name
    if not path.is_file():
        return f"{kind}=n/a"
    text = path.read_text(encoding="utf-8", errors="replace")
    if kind == "futex":
        covered = re.findall(r"\*\* (\d+) of (\d+) covered", text)
        if not covered:
            return "futex=n/a"
        return f"futex={int(covered[-1][0])}/{int(covered[-1][1])}"
    hit = len(re.findall(r"got=SUCCESSFUL", text))
    total = len(re.findall(r"^expect_", text, re.M))
    if total <= 0:
        return "signal-wake=n/a"
    return f"signal-wake={hit}/{total}"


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


def observed_syscall_ids(serial: str, registered: set[int]) -> set[int]:
    """Syscall numbers the serial actually names. Error buckets only.

    PosixCoverageTracker prints test/api/group ratios, not syscall ids. A hit
    is counted only when an `err_list=<n>x<count>` token is one of the
    registered dispatch numbers. Static fuzz success counts are not hits.
    """
    found: set[int] = set()
    for match in ERR_LIST_RE.finditer(serial):
        for piece in match.group(1).split(","):
            if not piece:
                continue
            number = piece.split("x", 1)[0]
            if number.isdecimal():
                value = int(number)
                if value in registered:
                    found.add(value)
    return found


def _last_match(pattern: re.Pattern[str], text: str) -> re.Match[str] | None:
    found = None
    for match in pattern.finditer(text):
        found = match
    return found


def parse_st(serial: str, post_guest: str, registered: set[int]) -> dict | None:
    """Case coverage across posixtest, sectest, guest cases, and post-guest.

    Returns None when any of the four parts is absent. That is `st=missing`,
    not a zero. Post-guest `not-run` stays in the denominator and is not a pass.
    """
    posix = _last_match(PHASE_POSIX_RE, serial)
    sectest = _last_match(PHASE_SECTEST_RE, serial)
    guest = _last_match(PHASE_GUEST_RE, serial)
    if posix is None or sectest is None or guest is None:
        return None
    stages = {}
    for match in POST_GUEST_RE.finditer(post_guest):
        stages[match.group(1)] = match.group(2)
    if any(name not in stages for name in ("el0", "skt", "st")):
        return None
    posix_selected = int(posix.group(1))
    posix_pass = int(posix.group(2))
    if posix_selected <= 0:
        return None
    if sectest.group(6):
        sectest_registered = int(sectest.group(6))
    else:
        sectest_registered = sum(int(sectest.group(index)) for index in range(1, 5))
    sectest_pass = int(sectest.group(1))
    if sectest_registered <= 0:
        return None
    guest_pass = int(guest.group(1))
    guest_registered = sum(int(guest.group(index)) for index in range(1, 4))
    if guest_registered <= 0:
        return None
    post_pass = sum(1 for name in ("el0", "skt", "st") if stages[name] == "PASS")
    passed = posix_pass + sectest_pass + guest_pass + post_pass
    registered_cases = posix_selected + sectest_registered + guest_registered + 3
    hits = observed_syscall_ids(serial, registered)
    return {
        "percent": percent(passed, registered_cases),
        "cases_passed": passed,
        "cases_registered": registered_cases,
        "posixtest": f"{posix_pass}/{posix_selected}",
        "sectest": f"{sectest_pass}/{sectest_registered}",
        "guest": f"{guest_pass}/{guest_registered}",
        "post_guest": ",".join(f"{name}:{stages[name]}" for name in ("el0", "skt", "st")),
        "syscalls_hit": len(hits),
        "syscalls_registered": len(registered),
        "note": "not-guest-kernel-line-coverage",
        "syscalls_source": "dispatch-table+serial-err-list",
    }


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
    futex = cbmc_pair("cbmc-futex.log", "futex")
    wake = cbmc_pair("signal-wake-model.log", "signal-wake")
    lines.append(f"SOP coverage cbmc {futex} {wake}")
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
            f"syscalls={st['syscalls_hit']}/{st['syscalls_registered']}"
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
                "source=cargo-llvm-cov --tests".format(**it),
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
        lines.append(
            class_line(
                "ST",
                "st={percent} st_cases={cases_passed}/{cases_registered} "
                "st_syscalls={syscalls_hit}/{syscalls_registered} "
                "posixtest={posixtest} sectest={sectest} guest={guest} "
                "post_guest={post_guest} note={note} source={source}".format(**fields),
            )
        )
        st_field = st["percent"]

    formal = measured.get("formal") or {"state": "missing", "reason": "no-formal-log"}
    if formal.get("state") == "missing":
        failed = True
        hint = f" hint={formal['hint']}" if formal.get("hint") else ""
        lines.append(
            class_line(
                "FORMAL",
                f"formal=missing reason={formal.get('reason', 'missing')}{hint} "
                f"formal_cbmc={measured.get('formal_cbmc', 'n/a')}",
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
                f"formal_cbmc={measured.get('formal_cbmc', 'n/a')} "
                "source=VERUS-SUMMARY status=FAIL",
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
                f"formal_cbmc={measured.get('formal_cbmc', 'n/a')} "
                "source=VERUS-SUMMARY status=PASS",
            )
        )
        formal_field = detail["percent"]

    status = "FAIL" if failed else "PASS"
    lines.append(
        "SOP-COVERAGE "
        f"ut={ut_field} it={it_field} st={st_field} formal={formal_field} "
        f"status={status} log={log_path} report={report_path}"
    )
    return lines, (1 if failed else 0)


def _unstamped(text: str) -> str:
    """Drop the host `[timestamp]` prefix the campaign logger adds."""
    return re.sub(r"(?m)^\[[0-9T:Z+-]+\]\s+", "", text)


def read_run(run_dir: Path) -> tuple[str, str]:
    serial = ""
    post = ""
    for name in ("serial.log", "serial.txt", "transcript.log", "smros.log"):
        path = run_dir / name
        if path.is_file():
            serial = path.read_text(encoding="utf-8", errors="replace")
            break
    if not serial:
        logs = sorted(run_dir.glob("*.log"))
        if logs:
            serial = logs[0].read_text(encoding="utf-8", errors="replace")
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
        ("IT", cell(it.get("percent")), f"{it.get('lines_covered', '—')}/{it.get('lines_total', '—')}", "cargo llvm-cov --tests，同一口径"),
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
    head = args.get("head") or git_head()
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
    if run_dir:
        serial, post = read_run(Path(run_dir))
        log.write(f"# ST run_dir={run_dir} serial_bytes={len(serial)} post_bytes={len(post)}\n")
        registered = load_registered_syscalls()
        st = parse_st(serial, post, registered)
        if st is None:
            st = {"reason": "run-dir-unparsed", "source": str(run_dir)}
        else:
            st["source"] = str(run_dir)
    elif args.get("qemu_fallback"):
        st = qemu_fallback(log)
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
    formal_cbmc = cbmc_pair("cbmc-futex.log", "futex") + "," + cbmc_pair("signal-wake-model.log", "signal-wake")
    legacy = legacy_lines(coverage_text, ut if ut.get("percent") else None, it if it.get("percent") else None, st if st and st.get("percent") else None)
    return {
        "head": head,
        "ut": ut,
        "it": it,
        "st": st,
        "formal": formal,
        "formal_files": formal_files,
        "formal_cbmc": formal_cbmc,
        "legacy": legacy,
    }


def load_registered_syscalls() -> set[int]:
    syscall_rs = (ROOT / "src" / "syscall" / "syscall.rs").read_text(encoding="utf-8", errors="replace")
    logic_rs = (ROOT / "src" / "syscall" / "syscall_logic_shared.rs").read_text(encoding="utf-8", errors="replace")
    return registered_linux_syscalls(syscall_rs, logic_rs)


def qemu_fallback(log) -> dict:
    """Locked skt+st fallback. Refuses to start QEMU while rehearsal is active."""
    if os.environ.get("SMROS_SOP_COVERAGE_FORBID_QEMU") == "1":
        log.write("# qemu fallback forbidden by SMROS_SOP_COVERAGE_FORBID_QEMU\n")
        return {"reason": "qemu-forbidden"}
    if not REHEARSAL_DONE.is_file():
        log.write("# qemu fallback skipped: rehearsal outbox/DONE is absent\n")
        return {"reason": "rehearsal-not-done"}
    fallback = ROOT / "target" / "coverage" / "sop-fallback"
    fallback.mkdir(parents=True, exist_ok=True)
    skt_log = fallback / "skt-serial.log"
    st_log = fallback / "st-serial.log"
    script = (
        f"cd {ROOT} && "
        f"make skt SMROS_HERMES_ISOLATED=1 FXFS_DISK={fallback / 'skt-fxfs.img'} SMROS_ST_LOG={skt_log} && "
        f"make st SMROS_HERMES_ISOLATED=1 FXFS_DISK={fallback / 'st-fxfs.img'} SMROS_ST_LOG={st_log}"
    )
    log.write(f"$ flock -o -w 60 {GATE_LOCK} {script}\n")
    log.flush()
    completed = subprocess.run(
        ["flock", "-o", "-w", "60", str(GATE_LOCK), "bash", "-c", script],
        check=False,
        capture_output=True,
        text=True,
    )
    log.write(completed.stdout or "")
    log.write(completed.stderr or "")
    log.write(f"\n# qemu fallback rc={completed.returncode}\n")
    if completed.returncode != 0:
        return {"reason": "qemu-fallback-failed"}
    serial = ""
    post = ""
    if st_log.is_file():
        serial = st_log.read_text(encoding="utf-8", errors="replace")
    registered = load_registered_syscalls()
    parsed = parse_st(serial, post, registered)
    if parsed is None:
        return {"reason": "qemu-fallback-unparsed", "source": "make-skt+make-st"}
    parsed["source"] = "make-skt+make-st"
    return parsed


def write_outputs(out_dir: Path, measured: dict, lines: list[str], log_handle) -> tuple[Path, Path]:
    log_path = out_dir / "coverage.log"
    report_path = out_dir / "coverage.md"
    # The handle is already this file. Flush before the fragment records the path.
    measured["log"] = str(log_path)
    fragment = coverage_fragment(lines, measured)
    report_path.write_text(fragment, encoding="utf-8")
    payload = {
        "head": measured.get("head"),
        "status": "PASS" if lines[-1].split("status=", 1)[1].startswith("PASS") else "FAIL",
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
    out_dir = new_out_dir(args.get("out_dir"))
    args["out_dir"] = out_dir
    log_path = out_dir / "coverage.log"
    with log_path.open("w", encoding="utf-8") as log:
        log.write(f"# sop-coverage head={args.get('head') or git_head()} utc={datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')}\n")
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
    args = {
        "run_dir": data.get("run_dir") or "",
        "formal_log": data.get("formal_log") or "",
        "ut_json": data.get("ut_json") or "",
        "it_json": data.get("it_json") or "",
        "head": data.get("head") or "",
        "out_dir": data.get("out_dir") or "",
        "qemu_fallback": False,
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


def request_launcher(run_dir: str, formal_log: str, passthrough: dict) -> int:
    CONTEXT_PATH.parent.mkdir(parents=True, exist_ok=True)
    context = {"run_dir": run_dir, "formal_log": formal_log}
    context.update({key: value for key, value in passthrough.items() if value})
    CONTEXT_PATH.write_text(json.dumps(context), encoding="utf-8")
    if launcher_is_this_repo():
        try:
            accepted = launcher_exchange(b"SMROS_TEST_RUN 1\njob=sop-coverage\nend\n")
        except OSError as exc:
            print(f"sop-coverage launcher rpc failed: {exc}; running the closed command", file=sys.stderr)
            return execute(args_from_context(context))
        token_match = re.search(r"\btoken=(\d+)", accepted)
        if token_match is None or not accepted.startswith("OK "):
            print(accepted.strip(), file=sys.stderr)
            print("sop-coverage launcher rejected the closed job; running it directly", file=sys.stderr)
            return execute(args_from_context(context))
        token = token_match.group(1)
        deadline = datetime.now(timezone.utc).timestamp() + float(os.environ.get("SMROS_SOP_COVERAGE_TIMEOUT", "21600"))
        response = ""
        while datetime.now(timezone.utc).timestamp() < deadline:
            try:
                response = launcher_exchange(
                    f"SMROS_TEST_STATUS 1\njob=sop-coverage\ntoken={token}\nend\n".encode()
                )
            except OSError as exc:
                print(f"sop-coverage launcher status failed: {exc}", file=sys.stderr)
                return 1
            if "running=1" not in response:
                break
            try:
                import time

                time.sleep(2)
            except KeyboardInterrupt:
                return 1
        else:
            print("sop-coverage launcher job timed out", file=sys.stderr)
            return 1
        if LAUNCHER_JOB_LOG.is_file():
            text = LAUNCHER_JOB_LOG.read_text(encoding="utf-8", errors="replace")
            for line in text.splitlines():
                if line.startswith("SOP coverage ") or line.startswith("SOP-COVERAGE"):
                    print(line)
        else:
            print(response.strip())
        if response.startswith("OK ") and "status=0" in response:
            return 0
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
        "ut_json": "",
        "it_json": "",
        "head": "",
        "out_dir": "",
        "qemu_fallback": False,
        "from_launcher_context": False,
        "request_launcher": False,
        "legacy_lines": False,
        "self_test": False,
        "no_llvm": False,
    }
    index = 0
    while index < len(argv):
        item = argv[index]
        if item in {"--run-dir", "--formal-log", "--ut-json", "--it-json", "--head", "--out-dir"}:
            if index + 1 >= len(argv):
                raise SystemExit(f"missing value for {item}")
            args[item[2:].replace("-", "_")] = argv[index + 1]
            index += 2
            continue
        if item == "--qemu-fallback":
            args["qemu_fallback"] = True
            index += 1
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
    mismatched = formal_from_log(
        "git_head=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n" + formal["line"] + "\n",
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    )
    if mismatched.get("state") != "missing" or mismatched.get("reason") != "commit-mismatch":
        print(f"stale formal log was accepted: {mismatched}", file=sys.stderr)
        return 1
    failed = formal_from_log(
        "git_head=abc\nVERUS-SUMMARY verified=1 errors=1 files=1 "
        "cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0 "
        "mutation=1/1 signed_off=0 status=FAIL\n",
        "abc",
    )
    if failed.get("state") != "fail":
        print(f"VERUS-SUMMARY FAIL was not formal=FAIL: {failed}", file=sys.stderr)
        return 1
    serial = (
        "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 unresolved=0 timeout=0 launch_errors=0\n"
        "Hermes phase sectest phase=done pass=106 fail=0 xfail=0 xpass=0 ids=106/106 undef_pass=1 undef_fail=0 one_pass=1 one_fail=0\n"
        "Hermes phase guest phase=done pass=16 fail=0 unavailable=0\n"
        "Linux: calls=1 ok=1 err=1 enosys=0 err_list=172x1\n"
    )
    post = "Post-guest stage el0 PASS\nPost-guest stage skt PASS\nPost-guest stage st PASS\n"
    st = parse_st(serial, post, {172, 98})
    if st is None or st["cases_passed"] != 1725 or st["cases_registered"] != 1725:
        print(f"ST case parse failed: {st}", file=sys.stderr)
        return 1
    if st["syscalls_hit"] != 1 or st["syscalls_registered"] != 2:
        print(f"ST syscall parse failed: {st}", file=sys.stderr)
        return 1
    if parse_st(serial, "", {172}) is not None:
        print("ST without post-guest was accepted", file=sys.stderr)
        return 1
    print("sop-coverage self-test passed")
    return 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    args = parse_cli(argv)
    if args["from_launcher_context"]:
        if not CONTEXT_PATH.is_file():
            print("SOP-COVERAGE-UT ut=missing reason=no-launcher-context", file=sys.stderr)
            print(
                "SOP-COVERAGE ut=missing it=missing st=missing formal=missing "
                "status=FAIL log=missing report=missing"
            )
            return 1
        merged = args_from_context(load_context())
        merged["qemu_fallback"] = False
        return execute(merged)
    if args["request_launcher"]:
        if not args["run_dir"]:
            print("sop-coverage --request-launcher requires --run-dir", file=sys.stderr)
            return 2
        return request_launcher(
            args["run_dir"],
            args["formal_log"],
            {
                "ut_json": args["ut_json"],
                "it_json": args["it_json"],
                "head": args["head"],
                "out_dir": args["out_dir"],
            },
        )
    return execute(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

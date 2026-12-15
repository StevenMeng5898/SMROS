#!/usr/bin/env python3
"""Build verification/logs/campaign-summary.txt from a hermes serial log.

Every count line is kept verbatim, including failures. The posixtest 1600
line and `SECTEST SUMMARY pass=<HERMES_SECTEST_ALL_CASES> fail=0 xfail=0 xpass=0` are required
exactly. A missing final, a failing count, a PASS/FAIL contradiction, or
notify-gate lates above 1 makes the process exit 1. The header is taken from
the serial log itself plus the sha256 of the file bytes, including when the
file is gzip. Running the script again on the same file is byte-identical.
"""

import gzip
import hashlib
import pathlib
import re
import subprocess
import sys
from pathlib import Path

ROOT = pathlib.Path(__file__).resolve().parents[1]
COUNT_PREFIXES = (
    "NOTIFY-GATE SUMMARY ",
    "NOTIFY-GATE CAMPAIGN ",
    "posixtest: ",
    "SECTEST SUMMARY ",
    "Hermes phase ",
    "Hermes test-all summary ",
    "Hermes test-all result:",
    "Host stage ",
    "CASE notify-gate-sleep ",
)
POSIX_FINAL = (
    "posixtest: progress tests=1600/1600 (100.00%) "
    "apis-complete=185/185 (100.00%) apis-pass=185/185 (100.00%) "
    "groups-complete=9/9 (100.00%) groups-pass=9/9 (100.00%) "
    "pass=1600 fail=0 unresolved=0 unsupported=0 untested=0 "
    "launch-errors=0 timeout=0 scope=selected"
)
# Keep this equal to hermes_shell_logic_shared.rs HERMES_SECTEST_ALL_CASES.
# 97 listed probes plus heap-fork, elf-memsz, vmo-physical-guard,
# process-memory-guard, resource-create-guard, and bti-pin-guard.
SECTEST_ALL_CASES = 106
SECTEST_FINAL = f"SECTEST SUMMARY pass={SECTEST_ALL_CASES} fail=0 xfail=0 xpass=0"
# One late sample may be retried. A larger total fails the campaign.
NOTIFY_GATE_LATE_MAX = 1


# A later boot may keep an older POSIX stage only when the commits differ by
# ignored logs, published evidence, docs, or the baseline host runners. The
# QEMU boot scripts are not in this set: a lag that touches them is rejected
# unless the preamble records their blob sha256 at git_head.
_LAG_ALLOW_EXACT = {
    "scripts/posix/baseline.py",
    "scripts/posix/cli.py",
}
_LAG_ALLOW_PREFIX = (
    "verification/logs/",
    "verification/evidence/",
    "docs/",
)
# Committed qemu-user reference for the 751b308 campaign. Runs write a fresh
# ndjson under target/posix/ and never this directory.
PUBLISHED_BASELINE = (
    ROOT
    / "verification/evidence/751b308560119ceb3de3571cfaf90787cd8de44d"
)
_BOOT_SCRIPTS = (
    "scripts/smros-vm-launcher.py",
    "scripts/run-hermes-campaign.sh",
    "scripts/measure-notify-gate-sleep.sh",
)


def _git_ok(args):
    try:
        completed = subprocess.run(
            ["git", *args],
            cwd=ROOT,
            check=False,
            capture_output=True,
            text=True,
            timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if completed.returncode != 0:
        return None
    return completed.stdout


def _boot_script_sha_ok(text, git_head, path):
    """Preamble hash must be the blob of this path at git_head."""
    head = git_head[: -len("-dirty")] if git_head.endswith("-dirty") else git_head
    if not head or head == "missing":
        return False
    try:
        completed = subprocess.run(
            ["git", "show", f"{head}:{path}"],
            cwd=ROOT,
            check=False,
            capture_output=True,
            timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    if completed.returncode != 0:
        return False
    digest = hashlib.sha256(completed.stdout).hexdigest()
    lines = re.findall(rf"^script_sha256 {re.escape(path)}=(.*)$", text, re.M)
    return len(lines) == 1 and lines[0] == digest


def _paths_allow_lag(paths, text, git_head):
    """True when every lagged path is logs, evidence, docs, baseline/cli, or a re-run boot script."""
    for path in paths:
        if not path:
            continue
        if path.startswith(_LAG_ALLOW_PREFIX) or path in _LAG_ALLOW_EXACT:
            continue
        if path in _BOOT_SCRIPTS and _boot_script_sha_ok(text, git_head, path):
            continue
        return False
    return True


def _event_commit_allowed(event_sha, git_head, text):
    """Prefer an equal commit. Other ancestors must stay inside the lag whitelist."""
    head = git_head[: -len("-dirty")] if git_head.endswith("-dirty") else git_head
    if not head or head == "missing":
        return False
    event_full = _git_ok(["rev-parse", "--verify", event_sha + "^{commit}"])
    head_full = _git_ok(["rev-parse", "--verify", head + "^{commit}"])
    if not event_full or not head_full:
        return False
    if event_full.strip() == head_full.strip():
        return True
    if _git_ok(["merge-base", "--is-ancestor", event_sha, head]) is None:
        return False
    names = _git_ok(["diff", "--name-only", event_sha, head])
    if names is None:
        return False
    return _paths_allow_lag(names.splitlines(), text, head)


def _published_results_sha256():
    """Raw ndjson hash, and the hash recorded in cases.txt when that file exists.

    Both live under verification/evidence/ and are optional. A checkout
    without them skips the comparison instead of failing the summary.
    """
    found = []
    archive = PUBLISHED_BASELINE / "posix-baseline-results.ndjson.gz"
    if archive.is_file():
        found.append(hashlib.sha256(gzip.decompress(archive.read_bytes())).hexdigest())
    cases = PUBLISHED_BASELINE / "posix-baseline-cases.txt"
    if cases.is_file():
        match = re.search(r"^results_sha256=([0-9a-f]{64})$", cases.read_text(), re.M)
        if match:
            found.append(match.group(1))
    return found


def _meta(text, key):
    match = re.search(rf"^{key}=(.*)$", text, re.M)
    return match.group(1) if match else "missing"


FAIL_VALUE = re.compile(r"\bfail=(\d+)")
LATE_VALUE = re.compile(r"\blate=(\d+)")


def _fail_values(line):
    """Word-bounded fail= counts. `xfail=0` does not match."""
    return [int(match.group(1)) for match in FAIL_VALUE.finditer(line)]


def _late_total(lines):
    total = 0
    for line in lines:
        if not line.startswith("NOTIFY-GATE SUMMARY "):
            continue
        for match in LATE_VALUE.finditer(line):
            total += int(match.group(1))
    return total


def _campaign_late(lines):
    for line in lines:
        if not line.startswith("NOTIFY-GATE CAMPAIGN "):
            continue
        match = LATE_VALUE.search(line)
        if match:
            return int(match.group(1))
    return None


def _strip_host_stamp(line):
    if len(line) > 22 and line.startswith("[") and "] " in line[:40]:
        stamp, _, rest = line.partition("] ")
        if stamp.endswith("Z") or "+" in stamp or stamp.endswith("09:00"):
            return rest
    return line


def _load_profile(name):
    path = ROOT / "scripts" / "hermes-profiles" / f"{name}.env"
    if not path.is_file():
        raise ValueError(f"unknown hermes profile: {name}")
    values = {}
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        values[key.strip()] = value.strip()
    return values


# Spec values per suite: (random rounds, host ut/it cadence).
SUITE_SPEC = {"smoke": (10, 1), "sop": (10000, 50)}
# Guest banner printed by `hermes test-all` after it parsed its arguments.
SUITE_BANNER = re.compile(r"^Hermes test-all suite=(\S+)(.*)$", re.M)
# The command the runner typed, echoed by the guest shell. `smoke|sop` in the
# usage text is not a typed suite.
TYPED_SUITE = re.compile(r"(?:^|[\s>])hermes test-all (?:suite=)?(smoke|sop)(?=\s|$)", re.M)


def resolve_suite(text, declared=None):
    """Return (suite, problems). The guest banner names the suite; the typed
    command and an explicit --suite must agree with it."""
    banners = SUITE_BANNER.findall(text)
    if not banners:
        return None, ["missing-suite"]
    names = {name for name, _rest in banners}
    if len(names) != 1:
        return None, ["suite-mismatch"]
    suite = names.pop()
    if suite not in SUITE_SPEC:
        return None, ["suite-unnamed"]
    typed = set(TYPED_SUITE.findall(text))
    if typed and typed != {suite}:
        return None, ["suite-mismatch"]
    if declared and declared != suite:
        return None, ["suite-mismatch"]
    return suite, []


def _suite_problems(text, iterations, declared=None):
    """Smoke is 10 rounds, every host job. SOP is 10000 rounds, host jobs
    every 50, rotate coverage, and every ping."""
    suite, problems = resolve_suite(text, declared)
    if suite is None:
        return problems
    want_iterations, want_every = SUITE_SPEC[suite]
    if iterations != want_iterations:
        problems.append(f"{suite}-iterations")
    for _name, rest in SUITE_BANNER.findall(text):
        found_iterations = re.search(r"\biterations=(\d+)", rest)
        found_every = re.search(r"\bhostjobs_every=(\d+)", rest)
        if found_iterations is None or int(found_iterations.group(1)) != want_iterations:
            problems.append(f"{suite}-iterations")
        if found_every is None or int(found_every.group(1)) != want_every:
            problems.append(f"{suite}-hostjobs-every")
    if suite == "smoke":
        posix = re.search(
            r"Hermes phase posixtest phase=done selected=1600 pass=1600 "
            r"fail=0 unresolved=0 timeout=0 launch_errors=0",
            text,
        )
        if posix is None:
            problems.append("smoke-posix")
    ping = re.search(r"Hermes host-ping rounds=(\d+) ok=(\d+) fail=(\d+)", text)
    if (
        ping is None
        or int(ping.group(1)) != iterations
        or ping.group(1) != ping.group(2)
        or ping.group(3) != "0"
    ):
        problems.append("host-ping")
    if suite == "sop":
        counts = {}
        for found in re.finditer(
            r"Hermes test-all iteration \d+/\d+ policy=(\w+) place=(\w+)", text
        ):
            pair = (found.group(1), found.group(2))
            counts[pair] = counts.get(pair, 0) + 1
        policies = ("rr", "edf", "credit", "fair")
        # Placement stays cpu0 until EL0 scheduling is SMP-safe. place=rr
        # on a rotate round is a failure, not a coverage requirement.
        if any(place != "cpu0" for _policy, place in counts):
            problems.append("policy-coverage")
        short = [policy for policy in policies if counts.get((policy, "cpu0"), 0) < 1000]
        if short:
            problems.append("policy-coverage")
    return problems


def _profile_problems(text, profile, iterations, allow_cpu0_only):
    """Core count, requested random rounds, and heap growth. Empty means pass."""
    problems = []
    expect_online = int(profile["EXPECT_ONLINE"])
    expect_cores = profile["EXPECT_SMP_CORES"]
    online = re.search(r"Online CPUs:\s*(\d+)/", text)
    if online is None or int(online.group(1)) != expect_online:
        problems.append("online-cpus")
    for cpu in range(expect_online):
        if not re.search(rf"^CPU{cpu}: Online\b", text, re.M):
            problems.append("cpu-not-online")
            break
    cores = [match.group(1) for match in re.finditer(r"^smp cores=(\d+)", text, re.M)]
    if not cores or any(core != expect_cores for core in cores):
        problems.append("smp-cores")
    summaries = [line for line in text.splitlines() if line.startswith("Hermes test-all summary ")]
    for line in summaries:
        match = re.search(r"\brandom=(\d+)/(\d+)", line)
        if match is None or int(match.group(1)) != iterations or int(match.group(2)) != iterations:
            problems.append("random-count")
            break
        every = 1
        every_match = re.search(r"\bhostjobs_every=(\d+)", text)
        if every_match:
            every = max(1, int(every_match.group(1)))
        expected_jobs = (iterations + every - 1) // every
        for name in ("host-ut", "host-it"):
            host = re.search(rf"\b{name}=(\d+)/(\d+)", line)
            if host is None or int(host.group(1)) != expected_jobs or int(host.group(2)) != 0:
                problems.append("host-job-count")
                break
    if "SMPSTRESS ok" not in text:
        problems.append("missing-smpstress")
    if allow_cpu0_only:
        # Default EL0 placement is cpu0, so the place guest prints 0x1.
        if not re.search(r"cpus_mask=0x1\b", text):
            problems.append("cpus-mask")
    else:
        mask = profile["EXPECT_CPUS_MASK"]
        if not re.search(rf"cpus_mask={re.escape(mask)}\b", text):
            problems.append("cpus-mask")
    samples = [
        (int(match.group(1)), int(match.group(2)))
        for match in re.finditer(
            r"Hermes test-all iteration (\d+)/\d+ .*heap_used=(\d+)", text
        )
    ]
    baseline = next((used for round_no, used in samples if round_no == 100), None)
    if baseline is not None and samples and samples[-1][1] - baseline > 16 * 1024 * 1024:
        problems.append("heap-growth")
    return problems


def _smp_problems(text):
    """ipi lost, sigstress FAIL/lost, smp FAIL, or a missing sigstress/smp line."""
    problems = []
    saw_sigstress_all = False
    saw_smp = False
    for line in text.splitlines():
        match = re.search(r"ipi ping .* lost=(\d+)", line)
        if match and int(match.group(1)) != 0:
            problems.append("ipi-lost")
        if line.startswith("sigstress "):
            if "case=all" in line:
                saw_sigstress_all = True
            if "result=FAIL" in line:
                problems.append("sigstress-fail")
            lost = re.search(r"lost=(\d+)", line)
            if lost and int(lost.group(1)) != 0:
                problems.append("sigstress-fail")
            # case=all is a rollup and prints zeros. A real case that only
            # posts a pending token, with no wakeup, is not a pass.
            if "case=all" not in line and "result=PASS" in line:
                recv = re.search(r"recv=(\d+)", line)
                if recv is None or int(recv.group(1)) == 0:
                    problems.append("sigstress-fail")
        if line.startswith("smp cores="):
            saw_smp = True
            if "result=FAIL" in line:
                problems.append("smp-fail")
            viol = re.search(r"violations=(\d+)", line)
            if viol and int(viol.group(1)) != 0:
                problems.append("smp-fail")
        if line.startswith("sched sample workers="):
            if "result=FAIL" in line:
                problems.append("sched-sample-fail")
    if not saw_sigstress_all:
        problems.append("missing-sigstress")
    if not saw_smp:
        problems.append("missing-smp")
    return problems


def _posix_event_problems(text, diff_paths=None):
    shas = sorted(set(re.findall(r'"smros_commit":"([0-9a-f]{40})"', text)))
    if diff_paths is not None:
        if not shas or not _paths_allow_lag(diff_paths, text, _meta(text, "git_head")):
            return ["posix-event-commit"]
        return []
    problems = []
    for sha in shas:
        if not _event_commit_allowed(sha, _meta(text, "git_head"), text):
            problems.append("posix-event-commit")
            break
    return problems


def _commit_prefix7(git_head):
    """First 7 of the resolved commit, or the original text when rev-parse fails."""
    original = git_head or ""
    head = original[: -len("-dirty")] if original.endswith("-dirty") else original
    if head and head != "missing":
        full = _git_ok(["rev-parse", "--verify", f"{head}^{{commit}}"])
        if full and full.strip():
            return full.strip()[:7]
    return original[:7]


def _blocked_lag_paths(paths, text, git_head):
    blocked = []
    for path in paths:
        if path and not _paths_allow_lag([path], text, git_head):
            blocked.append(path)
    return blocked


def _format_blocked_paths(blocked):
    if blocked is None:
        return "unknown"
    if not blocked:
        return "none"
    shown = blocked[:5]
    extra = len(blocked) - len(shown)
    body = ",".join(shown)
    if extra:
        body += f",+{extra}"
    return body


def _disallowed_posix_event(text, diff_paths=None):
    """Event SHA that _posix_event_problems rejects, or None when the log has none."""
    shas = sorted(set(re.findall(r'"smros_commit":"([0-9a-f]{40})"', text)))
    git_head = _meta(text, "git_head")
    if diff_paths is not None:
        if not shas or not _paths_allow_lag(diff_paths, text, git_head):
            return shas[0] if shas else None
        return None
    for sha in shas:
        if not _event_commit_allowed(sha, git_head, text):
            return sha
    return None


def _posix_event_detail(text, diff_paths=None):
    """One stderr line. The problem token itself stays bare posix-event-commit."""
    git_head = _meta(text, "git_head")
    head = git_head[: -len("-dirty")] if git_head.endswith("-dirty") else git_head
    event_sha = _disallowed_posix_event(text, diff_paths)
    event7 = event_sha[:7] if event_sha else "none"
    head7 = _commit_prefix7(git_head)
    if diff_paths is not None:
        blocked = _format_blocked_paths(_blocked_lag_paths(diff_paths, text, git_head))
    elif event_sha is None or not head or head == "missing":
        blocked = "unknown"
    else:
        names = _git_ok(["diff", "--name-only", event_sha, head])
        if names is None:
            blocked = "unknown"
        else:
            blocked = _format_blocked_paths(
                _blocked_lag_paths(names.splitlines(), text, head)
            )
    return (
        "posix-event-commit detail: "
        f"event={event7} head={head7} blocked-paths={blocked} "
        'fix="make posix-build && make build"'
    )


def _verus_stage_problems(text, summaries, suite=None):
    """A passing campaign must show a finished Verus stage and a PASS summary.

    `phase=skip` is not accepted: a full `hermes test-all` runs Verus, and a
    missing toolchain must not look like a skip.
    """
    if not any("overall=PASS" in line for line in summaries):
        return []
    if suite is None:
        suite, _problems = resolve_suite(text)
    if suite == "smoke":
        return []
    phases = [line for line in text.splitlines() if line.startswith("Hermes phase verus ")]
    if not phases:
        return ["missing-verus-phase"]
    problems = []
    for line in phases:
        if (
            "phase=done" not in line
            or "pass=0" in line
            or re.search(r"\bfail=[1-9]", line)
            or re.search(r"\bunavailable=[1-9]", line)
        ):
            problems.append("verus-phase-bad")
            break
    summary_ok = any(
        line.startswith("Host stage PASS VERUS-SUMMARY_")
        and "_errors=0_" in line
        and "uncovered:0" in line
        and line.rstrip().endswith("_status=PASS")
        for line in text.splitlines()
    )
    if not summary_ok:
        problems.append("missing-verus-summary")
    return problems


def _nested_qemu_problems(text):
    """A second QEMU is allowed only as a vm -c demo, and only when vmc=on."""
    blocked = "NESTED_QEMU_BLOCKED" in text
    allowed = "PARALLEL_QEMU_ALLOWED" in text or "parallel-qemu kind=vm-c-demo" in text
    vmc_off = "vmc=off" in text
    # A line carrying the skip token is one skip, even if it also contains
    # `op=vm -c`. Do not count that line again as a launch.
    vm_ops = 0
    for line in text.splitlines():
        if "op=vm -c skipped vmc=off" in line:
            continue
        if re.search(r"op=vm -c(?:\s|$)", line):
            vm_ops += 1
    problems = []
    if blocked:
        problems.append("nested-qemu-blocked")
    if vmc_off and (allowed or vm_ops > 0):
        problems.append("nested-qemu-seen")
    if allowed and vm_ops == 0:
        problems.append("nested-qemu-seen")
    return problems


SOP_COVERAGE_RE = re.compile(
    r"^SOP-COVERAGE ut=(\S+) it=(\S+) st=(\S+) formal=(\S+) status=(PASS|FAIL)\b"
    r"(?:.*\bhead=([0-9a-fA-F]+))?(?:.*\bdirty=(true|false))?(?:.*\brun=(\S+))?"
)
SOP_COVERAGE_LINE_RE = re.compile(r"^SOP-COVERAGE ut=\S+")


def _host_coverage_lines(post_guest_text):
    """Coverage lines the host wrote. The guest serial is not a source."""
    if not post_guest_text:
        return []
    text = "\n".join(_strip_host_stamp(line) for line in post_guest_text.replace("\r", "").splitlines())
    return [line.strip() for line in text.splitlines() if SOP_COVERAGE_LINE_RE.match(line.strip())]


def _coverage_binding_ok(line, serial_text, run_dir):
    """PASS must name this commit, a clean tree, and this run directory."""
    match = SOP_COVERAGE_RE.match(line)
    if match is None or match.group(5) != "PASS":
        return False
    if any(match.group(index) == "missing" for index in range(1, 5)):
        return False
    logged = match.group(6) or ""
    dirty = match.group(7) or ""
    run = match.group(8) or ""
    if dirty != "false" or not logged or not run:
        return False
    serial_head = _meta(serial_text, "git_head")
    serial_sha = serial_head[: -len("-dirty")] if serial_head.endswith("-dirty") else serial_head
    if serial_head.endswith("-dirty") or serial_sha in {"", "missing"}:
        return False
    if not (serial_sha.startswith(logged) or logged.startswith(serial_sha)):
        return False
    if len(logged) < 7 and len(serial_sha) < 7:
        return False
    # run_dir=None is the in-process self-test. A real log always passes the
    # directory that contains post-guest.log, and the line must name it.
    if run_dir is not None and Path(run_dir).name != run:
        return False
    return True


def _sop_coverage_line(text, post_guest_text, run_dir=None):
    """The host line that counts, or None. Serial lines are ignored.

    Any host status=FAIL wins. A PASS counts only when it is the only host
    line and its head, dirty, and run bind to this serial and this directory.
    """
    del text
    lines = _host_coverage_lines(post_guest_text)
    if not lines:
        return None
    if any("status=FAIL" in line for line in lines):
        return next(line for line in lines if "status=FAIL" in line)
    if len(lines) != 1:
        return None
    return lines[0]


def _coverage_problems(text, post_guest_text, suite, summaries, run_dir=None):
    """suite=sop cannot be accepted as PASS without a bound host SOP-COVERAGE line.

    smoke does not look at this line. A campaign that already says overall=FAIL
    keeps its existing reasons; the coverage gate applies when the guest claims PASS.
    A line that lives only in the guest serial does not count.
    """
    if suite != "sop":
        return []
    if not any("overall=PASS" in line for line in summaries):
        return []
    line = _sop_coverage_line(text, post_guest_text, run_dir)
    if line is None or "status=FAIL" in line:
        return ["coverage-missing"]
    if not _coverage_binding_ok(line, text, run_dir):
        return ["coverage-missing"]
    return []


def _hermes_coverage_line(text, post_guest_text, suite, run_dir=None):
    """Machine line for the SOP summary. Smoke output stays unchanged."""
    if suite != "sop":
        return None
    line = _sop_coverage_line(text, post_guest_text, run_dir)
    match = SOP_COVERAGE_RE.match(line or "")
    if match is None or not _coverage_binding_ok(line, text, run_dir):
        return "Hermes test-all coverage ut=missing it=missing st=missing formal=missing status=FAIL"
    return (
        "Hermes test-all coverage "
        f"ut={match.group(1)} it={match.group(2)} st={match.group(3)} "
        f"formal={match.group(4)} status={match.group(5)}"
    )


def _post_guest_problems(text, post_guest_text):
    """deferred el0/skt/st in the guest must match Post-guest stage lines."""
    deferred = []
    for line in text.splitlines():
        match = re.match(r"Hermes test-all phase (\S+) deferred-to-host$", line)
        if match:
            deferred.append(match.group(1))
    if not deferred and post_guest_text is None:
        return []
    problems = []
    post_guest_text = post_guest_text or ""
    for name in ("el0", "skt", "st"):
        marked = name in deferred
        passed = f"Post-guest stage {name} PASS" in post_guest_text
        failed = f"Post-guest stage {name} FAIL" in post_guest_text
        not_run = f"Post-guest stage {name} not-run" in post_guest_text
        result_lines = [
            line for line in text.splitlines() if line.startswith("Hermes test-all result:")
        ]
        campaign_failed = (
            "overall=FAIL" in text
            or any(line.endswith("FAIL") for line in result_lines)
            or not result_lines
        )
        if marked and not_run and not campaign_failed:
            problems.append(f"post-guest-{name}")
        if marked and not passed and not not_run:
            problems.append(f"post-guest-{name}")
        if failed:
            problems.append(f"post-guest-{name}-fail")
        if not marked and (passed or failed):
            problems.append(f"post-guest-{name}-unexpected")
    return problems


def _problems(kept, text, diff_paths=None, profile_check=None, post_guest_text=None, run_dir=None):
    """Missing finals, a failing count, or a contradiction. Empty means pass."""
    problems = []
    if POSIX_FINAL not in kept:
        problems.append("missing-posixtest-final")
    if SECTEST_FINAL not in kept:
        problems.append("missing-sectest-92")
    if not any(line.startswith("NOTIFY-GATE SUMMARY ") for line in kept):
        problems.append("missing-notify-gate")
    summaries = [line for line in kept if line.startswith("Hermes test-all summary ")]
    results = [line for line in kept if line.startswith("Hermes test-all result:")]
    if not summaries:
        problems.append("missing-hermes-summary")
    if not results:
        problems.append("missing-hermes-result")
    if any("overall=FAIL" in line for line in summaries):
        problems.append("overall-fail")
    if any(line.endswith("FAIL") for line in results):
        problems.append("result-fail")
    if any("overall=PASS" in line for line in summaries) and any(
        line.endswith("FAIL") for line in results
    ):
        problems.append("contradiction")
    problems.extend(_smp_problems(text))
    declared = profile_check.get("suite") if profile_check else None
    problems.extend(_verus_stage_problems(text, summaries, resolve_suite(text, declared)[0]))
    if any("overall=FAIL" in line for line in summaries) and any(
        line.endswith("PASS") for line in results
    ):
        problems.append("contradiction")
    for line in kept:
        if line.startswith("SECTEST SUMMARY ") and any(value != 0 for value in _fail_values(line)):
            problems.append("sectest-fail")
            break
    for line in kept:
        if line.startswith("Hermes phase ") and any(value != 0 for value in _fail_values(line)):
            problems.append("phase-fail")
            break
    for line in summaries:
        if "overall=PASS" not in line:
            continue
        if "posixtest=1600/1600" not in line or f"sectest={SECTEST_ALL_CASES}/0/0/0" not in line or any(
            value != 0 for value in _fail_values(line)
        ):
            problems.append("summary-mismatch")
            break
    if any("overall=PASS" in line for line in summaries):
        phase_ok = False
        for line in kept:
            if not line.startswith("Hermes phase sectest "):
                continue
            if f"pass={SECTEST_ALL_CASES}" in line and re.search(r"\bfail=0\b", line):
                phase_ok = True
        if SECTEST_FINAL not in kept or not phase_ok:
            problems.append("sectest-mismatch")
    claimed_hashes = []
    for line in kept:
        if not line.startswith("Host stage "):
            continue
        match = re.search(r"(?:^|_)results_sha256=([0-9a-f]{64})(?:_|$)", line)
        run_id = re.search(r"(?:^|_)run_id=[0-9a-f]{16,64}(?:_|$)", line)
        if match and run_id:
            claimed_hashes.append(match.group(1))
    published = _published_results_sha256()
    if claimed_hashes and published and (
        len(set(published)) != 1 or any(value != published[0] for value in claimed_hashes)
    ):
        problems.append("baseline-sha-mismatch")
    problems.extend(_posix_event_problems(text, diff_paths))
    problems.extend(_post_guest_problems(text, post_guest_text))
    problems.extend(_nested_qemu_problems(text))
    suite_name, _suite_err = resolve_suite(text, declared)
    problems.extend(_coverage_problems(text, post_guest_text, suite_name, summaries, run_dir))
    if profile_check is not None:
        problems.extend(
            _suite_problems(text, profile_check["iterations"], profile_check.get("suite"))
        )
    if profile_check is not None:
        problems.extend(
            _profile_problems(
                text,
                profile_check["profile"],
                profile_check["iterations"],
                profile_check["allow_cpu0_only"],
            )
        )
    if _late_total(kept) > NOTIFY_GATE_LATE_MAX:
        problems.append("notify-gate-late")
    campaign_late = _campaign_late(kept)
    if campaign_late is not None and campaign_late > NOTIFY_GATE_LATE_MAX:
        problems.append("notify-gate-campaign-late")
    commit = _meta(text, "smros_commit")
    head = _meta(text, "git_head")
    commits = re.findall(r"^smros_commit=(.*)$", text, re.M)
    if commit == "missing" or head == "missing":
        problems.append("missing-commit")
    elif any(item != head for item in commits):
        problems.append("commit-mismatch")
    if commit.endswith("-dirty") or head.endswith("-dirty"):
        problems.append("commit-dirty")
    return problems


def summarize(
    serial_text,
    serial_bytes,
    diff_paths=None,
    profile_check=None,
    post_guest_text=None,
    run_dir=None,
):
    text = "\n".join(_strip_host_stamp(line) for line in serial_text.replace("\r", "").splitlines())
    kept = []
    for line in text.splitlines():
        if line.startswith(COUNT_PREFIXES):
            kept.append(line)
    problems = _problems(kept, text, diff_paths, profile_check, post_guest_text, run_dir)
    declared = profile_check.get("suite") if profile_check else None
    coverage_line = _hermes_coverage_line(
        text, post_guest_text, resolve_suite(text, declared)[0], run_dir
    )
    if "missing-posixtest-final" in problems:
        kept.append("posixtest final missing")
    if "missing-sectest-92" in problems:
        kept.append(SECTEST_FINAL + " missing")
    if "missing-notify-gate" in problems:
        kept.append("NOTIFY-GATE SUMMARY missing")
    if "missing-hermes-summary" in problems:
        kept.append("Hermes test-all summary missing")
    if "missing-hermes-result" in problems:
        kept.append("Hermes test-all result: missing")
    header = [
        f"utc={_meta(text, 'utc')}",
        f"git_head={_meta(text, 'git_head')}",
        f"git_dirty={_meta(text, 'git_dirty')}",
        "serial_sha256=" + hashlib.sha256(serial_bytes).hexdigest(),
    ]
    body = header + kept
    if coverage_line:
        body.append(coverage_line)
    return "\n".join(body) + "\n", problems


def load_serial_bytes(raw, gzipped):
    if gzipped:
        text = gzip.decompress(raw).decode("utf-8", "replace")
    else:
        text = raw.decode("utf-8", "replace")
    return text, raw


def load_serial(path):
    raw = path.read_bytes()
    return load_serial_bytes(raw, path.suffix == ".gz" or raw.startswith(b"\x1f\x8b"))


def _passing_serial():
    return (
        "utc=2026-01-01T00:00:00Z\n"
        "git_head=abc1234\n"
        "git_dirty=false\n"
        "smros_commit=abc1234\n"
        f"{POSIX_FINAL}\n"
        "NOTIFY-GATE SUMMARY attempts=1 late=0 values=1\n"
        "NOTIFY-GATE CAMPAIGN late=0 threshold=1\n"
        f"{SECTEST_FINAL}\n"
        "Hermes phase guest phase=done pass=7 fail=0 unavailable=0\n"
        "Hermes phase verus phase=done pass=1 fail=0 unavailable=0\n"
        "Host stage PASS VERUS-SUMMARY_verified=1_errors=0_harnesses=5/5_files=1_cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0_mutation=1/1_signed_off=0_status=PASS\n"
        "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 unresolved=0 timeout=0 launch_errors=0\n"
        f"Hermes phase sectest phase=done pass={SECTEST_ALL_CASES} fail=0 xfail=0 xpass=0 ids={SECTEST_ALL_CASES}/{SECTEST_ALL_CASES} undef_pass=1 undef_fail=0 one_pass=1 one_fail=0\n"
        f"Hermes test-all summary posixtest=1600/1600 fail=0 sectest={SECTEST_ALL_CASES}/0/0/0 overall=PASS\n"
        "Hermes test-all result: PASS\n"
        "sigstress case=all cpus=4 iters=1000 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS\n"
        "smp cores=4 round=64 threads=8 violations=0 result=PASS\n"
        "sched sample workers=8 result=PASS\n"
        "ipi ping cpu=1 sent=1000 recv=1000 lost=0\n"
    )


def _argv_value(flag):
    if flag not in sys.argv:
        return None
    index = sys.argv.index(flag)
    if index + 1 >= len(sys.argv):
        print(f"missing value for {flag}", file=sys.stderr)
        return ""
    return sys.argv[index + 1]


def main():
    if "--self-test" in sys.argv:
        injected = (
            "utc=2026-01-01T00:00:00Z\n"
            "git_head=abc\n"
            "git_dirty=false\n"
            "posixtest: progress tests=3/1600 pass=3 fail=0 unresolved=0 timeout=0\n"
            "NOTIFY-GATE SUMMARY attempts=1 late=0 values=1\n"
            "SECTEST SUMMARY pass=1 fail=0 xfail=0 xpass=0\n"
            "SECTEST SUMMARY pass=90 fail=1 xfail=0 xpass=0\n"
            "Hermes test-all summary overall=FAIL\n"
            "Hermes test-all result: FAIL\n"
        )
        raw = injected.encode()
        text, problems = summarize(injected, raw)
        if "fail=1" not in text or "pass=90" not in text or "overall=FAIL" not in text:
            print("injected failure count was dropped", file=sys.stderr)
            return 1
        if "posixtest final missing" not in text or f"SECTEST SUMMARY pass={SECTEST_ALL_CASES}" not in text:
            print("deleted final lines were not reported missing", file=sys.stderr)
            return 1
        if not problems:
            print("failure and missing finals still exit 0", file=sys.stderr)
            return 1
        if "serial_sha256=" + hashlib.sha256(raw).hexdigest() not in text:
            print("serial sha256 mismatch", file=sys.stderr)
            return 1
        if summarize(injected, raw) != (text, problems):
            print("summarize is not deterministic", file=sys.stderr)
            return 1
        packed = gzip.compress(raw)
        gz_text, gz_raw = load_serial_bytes(packed, gzipped=True)
        gz_summary, gz_problems = summarize(gz_text, gz_raw)
        if "fail=1" not in gz_summary or not gz_problems:
            print("gzipped failure count was dropped", file=sys.stderr)
            return 1
        ok_text, ok_problems = summarize(_passing_serial(), _passing_serial().encode())
        if ok_problems or "missing" in ok_text:
            print(f"passing serial was rejected: {ok_problems}", file=sys.stderr)
            return 1
        contradicted = _passing_serial().replace(
            "Hermes test-all result: PASS", "Hermes test-all result: FAIL"
        )
        _text, contra = summarize(contradicted, contradicted.encode())
        if "contradiction" not in contra:
            print("PASS/FAIL contradiction was accepted", file=sys.stderr)
            return 1
        one_late = _passing_serial().replace("late=0", "late=1", 1)
        _text, one_problems = summarize(one_late, one_late.encode())
        if one_problems:
            print(f"a single late was rejected: {one_problems}", file=sys.stderr)
            return 1
        late = _passing_serial() + "NOTIFY-GATE SUMMARY attempts=2 late=2 values=2\n"
        _text, late_problems = summarize(late, late.encode())
        if "notify-gate-late" not in late_problems:
            print("cumulative late above the threshold was accepted", file=sys.stderr)
            return 1
        xfail = _passing_serial() + "SECTEST SUMMARY pass=0 fail=1 xfail=0 xpass=0\n"
        _text, xfail_problems = summarize(xfail, xfail.encode())
        if "sectest-fail" not in xfail_problems:
            print("fail=1 xfail=0 was accepted", file=sys.stderr)
            return 1
        checks = (
            (
                _passing_serial() + "Hermes phase guest phase=done pass=6 fail=1 unavailable=0\n",
                "phase-fail",
                "guest phase fail=1",
            ),
            (
                _passing_serial().replace(
                    "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 unresolved=0 timeout=0 launch_errors=0",
                    "Hermes phase posixtest phase=done selected=1600 pass=1599 fail=1 unresolved=0 timeout=0 launch_errors=0",
                ),
                "phase-fail",
                "posixtest phase fail=1",
            ),
            (
                _passing_serial().replace("posixtest=1600/1600", "posixtest=1599"),
                "summary-mismatch",
                "posixtest=1599 overall=PASS",
            ),
            (
                _passing_serial().replace(f"sectest={SECTEST_ALL_CASES}/0/0/0", "sectest=91/1/0/0"),
                "summary-mismatch",
                "sectest=91/1",
            ),
            (
                _passing_serial().replace(f"sectest={SECTEST_ALL_CASES}/0/0/0", "sectest=80/0/0/0"),
                "summary-mismatch",
                "sectest=80/0",
            ),
            (
                _passing_serial()
                .replace("git_head=abc1234", "git_head=479b0b5")
                .replace("smros_commit=abc1234", "smros_commit=479b0b5")
                + 'SMROS_POSIX_EVENT {"smros_commit":"3bd7e4162ab2481a3674f7844d40364516163e24"}\n',
                "posix-event-commit",
                "3bd7e41 under git_head=479b0b5",
            ),
            (
                _passing_serial().replace(
                    "NOTIFY-GATE CAMPAIGN late=0 threshold=1",
                    "NOTIFY-GATE CAMPAIGN late=5 threshold=1",
                ),
                "notify-gate-campaign-late",
                "CAMPAIGN late=5",
            ),
            (
                _passing_serial().replace("smros_commit=abc1234", "smros_commit=abc1234-dirty"),
                "commit-dirty",
                "dirty smros_commit",
            ),
            (
                _passing_serial().replace("smros_commit=abc1234", "smros_commit=other"),
                "commit-mismatch",
                "smros_commit differs from git_head",
            ),
            (
                _passing_serial().replace(
                    "ipi ping cpu=1 sent=1000 recv=1000 lost=0",
                    "ipi ping cpu=1 sent=1000 recv=1000 lost=3",
                ),
                "ipi-lost",
                "ipi ping lost=3",
            ),
            (
                _passing_serial().replace(
                    "Hermes phase verus phase=done pass=1 fail=0 unavailable=0\n",
                    "",
                ),
                "missing-verus-phase",
                "verus phase absent",
            ),
            (
                _passing_serial().replace(
                    "Hermes phase verus phase=done pass=1 fail=0 unavailable=0",
                    "Hermes phase verus phase=done pass=0 fail=0 unavailable=1",
                ),
                "verus-phase-bad",
                "verus unavailable",
            ),
            (
                _passing_serial().replace("_status=PASS", "_status=FAIL"),
                "missing-verus-summary",
                "verus summary FAIL",
            ),
            (
                _passing_serial().replace("uncovered:0", "uncovered:1"),
                "missing-verus-summary",
                "verus uncovered",
            ),
            (
                _passing_serial().replace(
                    "Host stage PASS VERUS-SUMMARY_verified=1_errors=0_harnesses=5/5_files=1_cov=proved:1,pending:0,tcb:0,assumed:0,oos:0,uncovered:0_mutation=1/1_signed_off=0_status=PASS\n",
                    "",
                ),
                "missing-verus-summary",
                "verus summary absent",
            ),
            (
                _passing_serial().replace(
                    "sigstress case=all cpus=4 iters=1000 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS",
                    "sigstress case=all cpus=4 iters=1000 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=FAIL",
                ),
                "sigstress-fail",
                "sigstress result=FAIL",
            ),
            (
                "\n".join(
                    line
                    for line in _passing_serial().splitlines()
                    if not line.startswith("sigstress ")
                )
                + "\n",
                "missing-sigstress",
                "missing sigstress case=all",
            ),
            (
                _passing_serial().replace(
                    "smp cores=4 round=64 threads=8 violations=0 result=PASS",
                    "smp cores=4 round=64 threads=8 violations=1 result=FAIL",
                ),
                "smp-fail",
                "smp result=FAIL",
            ),
            (
                "\n".join(
                    line
                    for line in _passing_serial().splitlines()
                    if not line.startswith("smp cores=")
                )
                + "\n",
                "missing-smp",
                "missing smp",
            ),
        )
        for sample, needle, label in checks:
            _text, found = summarize(sample, sample.encode())
            if needle not in found:
                print(f"{label} was accepted: {found}", file=sys.stderr)
                return 1

        def lag_rc(paths, extra="", git_head="head"):
            sample = (
                _passing_serial()
                .replace("git_head=abc1234", f"git_head={git_head}")
                .replace("smros_commit=abc1234", f"smros_commit={git_head}")
                + 'SMROS_POSIX_EVENT {"smros_commit":"0123456789abcdef0123456789abcdef01234567"}\n'
                + extra
            )
            _text, found = summarize(sample, sample.encode(), diff_paths=paths)
            return 0 if not found else 1

        launcher_rc = lag_rc(["scripts/smros-vm-launcher.py"])
        campaign_rc = lag_rc(["scripts/run-hermes-campaign.sh"])
        measure_rc = lag_rc(["scripts/measure-notify-gate-sleep.sh"])
        baseline_rc = lag_rc(["scripts/posix/baseline.py"])
        cli_rc = lag_rc(["docs/NOTIFY_GATE_SLEEP.md", "scripts/posix/cli.py"])
        print(f"launcher-only lag rc={launcher_rc}")
        print(f"campaign-script lag rc={campaign_rc}")
        print(f"measure-script lag rc={measure_rc}")
        print(f"baseline-only lag rc={baseline_rc}")
        if launcher_rc != 1 or campaign_rc != 1 or measure_rc != 1 or baseline_rc != 0 or cli_rc != 0:
            print(
                "boot-script lag was allowed or a baseline/docs lag was rejected",
                file=sys.stderr,
            )
            return 1
        head = (_git_ok(["rev-parse", "HEAD"]) or "").strip()
        shown = subprocess.run(
            ["git", "show", f"{head}:scripts/smros-vm-launcher.py"],
            cwd=ROOT,
            check=False,
            capture_output=True,
            timeout=30,
        )
        if shown.returncode != 0:
            print("cannot hash the launcher at HEAD", file=sys.stderr)
            return 1
        digest = hashlib.sha256(shown.stdout).hexdigest()
        rerun_rc = lag_rc(
            ["scripts/smros-vm-launcher.py"],
            extra=f"script_sha256 scripts/smros-vm-launcher.py={digest}\n",
            git_head=head,
        )
        print(f"launcher re-run hash rc={rerun_rc}")
        if rerun_rc != 0:
            print("a launcher lag with the HEAD blob hash was rejected", file=sys.stderr)
            return 1
        wrong = "0" * 64
        correct_line = f"script_sha256 scripts/smros-vm-launcher.py={digest}\n"
        wrong_line = f"script_sha256 scripts/smros-vm-launcher.py={wrong}\n"
        correct_then_wrong = lag_rc(
            ["scripts/smros-vm-launcher.py"],
            extra=correct_line + wrong_line,
            git_head=head,
        )
        wrong_then_correct = lag_rc(
            ["scripts/smros-vm-launcher.py"],
            extra=wrong_line + correct_line,
            git_head=head,
        )
        print(f"launcher two-hash correct-then-wrong rc={correct_then_wrong}")
        print(f"launcher two-hash wrong-then-correct rc={wrong_then_correct}")
        if correct_then_wrong != 1 or wrong_then_correct != 1:
            print("contradictory script_sha256 lines were accepted", file=sys.stderr)
            return 1
        archive = PUBLISHED_BASELINE / "posix-baseline-results.ndjson.gz"
        if archive.is_file() and not _published_results_sha256():
            print("published baseline archive was not read", file=sys.stderr)
            return 1
        print("campaign summary self-test passed")
        profile = _load_profile("smp4")
        sample = (
            "Online CPUs: 4/8\n"
            "CPU0: Online\nCPU1: Online\nCPU2: Online\nCPU3: Online\n"
            "smp cores=4 result=PASS\n"
            "SMPSTRESS ok cpus_mask=0xf\n"
            "Hermes test-all summary random=10/10 host-ut=10/0 host-it=10/0 overall=PASS\n"
        )
        found = _profile_problems(sample, profile, 10, False)
        if found:
            print(f"profile check rejected a matching log: {found}", file=sys.stderr)
            return 1
        wrong = _profile_problems(sample.replace("random=10/10", "random=9/10"), profile, 10, False)
        if "random-count" not in wrong:
            print("profile check missed random=9/10", file=sys.stderr)
            return 1
        cpu0 = sample.replace("cpus_mask=0xf", "cpus_mask=0x1")
        if _profile_problems(cpu0, profile, 10, True):
            print("cpu0 placement mask 0x1 was rejected", file=sys.stderr)
            return 1
        if "cpus-mask" not in _profile_problems(sample, profile, 10, True):
            print("allow-cpu0-only accepted a full mask", file=sys.stderr)
            return 1
        sparse = (
            "Online CPUs: 4/8\n"
            "CPU0: Online\nCPU1: Online\nCPU2: Online\nCPU3: Online\n"
            "smp cores=4 result=PASS\n"
            "SMPSTRESS ok cpus_mask=0xf\n"
            "Hermes test-all suite=sop iterations=100 hostjobs_every=50\n"
            "Hermes test-all summary random=100/100 host-ut=2/0 host-it=2/0 overall=PASS\n"
        )
        if _profile_problems(sparse, profile, 100, False):
            print("ceil(iterations/hostjobs_every) host jobs were rejected", file=sys.stderr)
            return 1
        if "host-job-count" not in _profile_problems(
            sparse.replace("host-ut=2/0", "host-ut=100/0"), profile, 100, False
        ):
            print("host jobs equal to iterations were accepted when every=50", file=sys.stderr)
            return 1
        if "missing-suite" not in _suite_problems("Hermes test-all summary overall=PASS\n", 10):
            print("a log without suite= was accepted", file=sys.stderr)
            return 1
        smoke_banner = (
            "Hermes test-all suite=smoke iterations=10 hostjobs_every=1 vmc=on policy=rr\n"
            "Hermes phase posixtest phase=done selected=1600 pass=1600 fail=0 "
            "unresolved=0 timeout=0 launch_errors=0\n"
            "Hermes host-ping rounds=10 ok=10 fail=0\n"
        )
        if _suite_problems(smoke_banner, 10):
            print("suite=smoke banner was rejected", file=sys.stderr)
            return 1
        if _verus_stage_problems(
            smoke_banner + "Hermes test-all summary overall=PASS\n",
            ["Hermes test-all summary overall=PASS"],
        ):
            print("suite=smoke was not exempt from Verus", file=sys.stderr)
            return 1
        if "missing-verus-phase" not in _verus_stage_problems(
            "Hermes test-all suite=sop iterations=10000\nHermes test-all summary overall=PASS\n",
            ["Hermes test-all summary overall=PASS"],
        ):
            print("suite=sop skipped Verus", file=sys.stderr)
            return 1
        skip_only = "Hermes test-all vmc=off\nop=vm -c skipped vmc=off\n"
        if _nested_qemu_problems(skip_only):
            print("one vm -c skip line was counted as a nested QEMU", file=sys.stderr)
            return 1
        real_and_skip = skip_only + "op=vm -c /shared/vm-demo.xml\n"
        if "nested-qemu-seen" not in _nested_qemu_problems(real_and_skip):
            print("a real vm -c under vmc=off was ignored", file=sys.stderr)
            return 1
        doubled = "vmc=off\nop=vm -c /shared/vm-demo.xml op=vm -c skipped vmc=off\n"
        if _nested_qemu_problems(doubled):
            print("one line with op=vm -c and the skip token was counted twice", file=sys.stderr)
            return 1
        deferred = "Hermes test-all phase skt deferred-to-host\n"
        if _post_guest_problems(deferred, "Post-guest stage skt FAIL\n") == []:
            print("post-guest FAIL was accepted", file=sys.stderr)
            return 1
        if _post_guest_problems(deferred, "Post-guest stage skt PASS\n") != []:
            print("post-guest PASS was rejected", file=sys.stderr)
            return 1
        failed_deferred = (
            "Hermes test-all phase el0 deferred-to-host\n"
            "Hermes test-all phase skt deferred-to-host\n"
            "Hermes test-all phase st deferred-to-host\n"
            "Hermes test-all summary overall=FAIL\n"
            "Hermes test-all result: FAIL\n"
        )
        not_run = "".join(
            f"Post-guest stage {name} not-run\n" for name in ("el0", "skt", "st")
        )
        if _post_guest_problems(failed_deferred, not_run):
            print("post-guest not-run after FAIL was rejected", file=sys.stderr)
            return 1
        if not _post_guest_problems(failed_deferred.replace("FAIL", "PASS"), not_run):
            print("post-guest not-run after PASS was accepted", file=sys.stderr)
            return 1
        hung = (
            "suite=sop\n"
            "sigstress case=wake_xcpu cpus=4 iters=32 sent=32 recv=0 pending=32 "
            "lost=0 timeouts=0 result=PASS\n"
        )
        if "sigstress-fail" not in _smp_problems(hung):
            print("sigstress PASS with recv=0 was accepted", file=sys.stderr)
            return 1
        woke = hung.replace("recv=0 pending=32", "recv=32 pending=0")
        if "sigstress-fail" in _smp_problems(woke):
            print("sigstress PASS with recv>0 was rejected", file=sys.stderr)
            return 1
        rotated = (
            "Hermes test-all suite=sop iterations=10000 hostjobs_every=50 vmc=off policy=rotate place=cpu0\n"
            "Hermes test-all iteration 1/10000 policy=rr place=rr\n"
        )
        if "policy-coverage" not in _suite_problems(rotated, 10000):
            print("rotate place=rr was accepted", file=sys.stderr)
            return 1
        names = ("rr", "edf", "credit", "fair")
        covered = "\n".join(
            f"Hermes test-all iteration {index + 1}/10000 policy={names[index % 4]} place=cpu0"
            for index in range(4000)
        )
        covered = (
            "Hermes test-all suite=sop iterations=10000 hostjobs_every=50 vmc=off policy=rotate place=cpu0\n"
            "Hermes host-ping rounds=10000 ok=10000 fail=0\n" + covered + "\n"
        )
        covered_problems = _suite_problems(covered, 10000)
        if "policy-coverage" in covered_problems:
            print(f"cpu0-only rotate was rejected: {covered_problems}", file=sys.stderr)
            return 1
        sop_bare = _passing_serial() + "Hermes test-all suite=sop iterations=10000\n"
        if "coverage-missing" not in _problems(
            [line for line in sop_bare.splitlines() if line.startswith("Hermes test-all summary ")],
            sop_bare,
            None,
            None,
            None,
        ):
            print("suite=sop PASS without SOP-COVERAGE was accepted", file=sys.stderr)
            return 1
        host_pass = (
            "SOP-COVERAGE ut=90.0% it=90.0% st=100.0% formal=66.7% status=PASS "
            "log=coverage.log report=coverage.md head=abc1234 dirty=false run=smp8\n"
        )
        if _coverage_problems(
            sop_bare,
            host_pass,
            "sop",
            ["Hermes test-all summary overall=PASS"],
            run_dir="target/pty-runs/smp8",
        ):
            print("suite=sop PASS with a bound host SOP-COVERAGE was rejected", file=sys.stderr)
            return 1
        forged = sop_bare + host_pass
        if "coverage-missing" not in _coverage_problems(
            forged,
            None,
            "sop",
            ["Hermes test-all summary overall=PASS"],
            run_dir="target/pty-runs/smp8",
        ):
            print("guest-forged SOP-COVERAGE was accepted", file=sys.stderr)
            return 1
        stale_head = host_pass.replace("head=abc1234", "head=bbbbbbb")
        if "coverage-missing" not in _coverage_problems(
            sop_bare,
            stale_head,
            "sop",
            ["Hermes test-all summary overall=PASS"],
            run_dir="target/pty-runs/smp8",
        ):
            print("stale-head SOP-COVERAGE was accepted", file=sys.stderr)
            return 1
        smoke_bare = _passing_serial() + "Hermes test-all suite=smoke iterations=10\n"
        if _coverage_problems(
            smoke_bare,
            None,
            "smoke",
            ["Hermes test-all summary overall=PASS"],
        ):
            print("suite=smoke was judged on coverage", file=sys.stderr)
            return 1

        detail_re = re.compile(
            r'^posix-event-commit detail: event=[0-9a-f]{7} head=[0-9a-f]{7} '
            r'blocked-paths=\S+ fix="make posix-build && make build"$'
        )
        injected_event = (
            'SMROS_POSIX_EVENT {"smros_commit":"0123456789abcdef0123456789abcdef01234567"}\n'
        )
        injected_sample = (
            _passing_serial()
            .replace("git_head=abc1234", "git_head=head")
            .replace("smros_commit=abc1234", "smros_commit=head")
            + injected_event
        )
        _text, launcher_found = summarize(
            injected_sample,
            injected_sample.encode(),
            diff_paths=["scripts/smros-vm-launcher.py"],
        )
        launcher_detail = _posix_event_detail(
            injected_sample, diff_paths=["scripts/smros-vm-launcher.py"]
        )
        if "posix-event-commit" not in launcher_found or any(
            item != "posix-event-commit" and "posix-event-commit" in item
            for item in launcher_found
        ):
            print(f"launcher lag token changed: {launcher_found}", file=sys.stderr)
            return 1
        if (
            'blocked-paths=scripts/smros-vm-launcher.py fix="make posix-build && make build"'
            not in launcher_detail
        ):
            print(f"launcher blocked-paths mismatch: {launcher_detail}", file=sys.stderr)
            return 1
        _text, docs_found = summarize(
            injected_sample,
            injected_sample.encode(),
            diff_paths=["docs/NOTIFY_GATE_SLEEP.md"],
        )
        if "posix-event-commit" in docs_found:
            print(f"docs-only lag was rejected: {docs_found}", file=sys.stderr)
            return 1
        print(f"injected posix-event detail: {launcher_detail}")

        stale_event = "2e5a0dd0650305f09dd5441127b70e119b9507b6"
        head_full = (_git_ok(["rev-parse", "HEAD"]) or "").strip()
        head_short = (_git_ok(["rev-parse", "--short", "HEAD"]) or "").strip()
        event_ok = _git_ok(["rev-parse", "--verify", stale_event + "^{commit}"])
        ancestor = _git_ok(["merge-base", "--is-ancestor", stale_event, "HEAD"])
        if not head_full or not head_short or event_ok is None or ancestor is None:
            print("skip: posix-event-commit stale-stage history unavailable")
        else:
            stale_sample = (
                _passing_serial()
                .replace("git_head=abc1234", f"git_head={head_short}")
                .replace("smros_commit=abc1234", f"smros_commit={head_short}")
                + f'SMROS_POSIX_EVENT {{"smros_commit":"{stale_event}"}}\n'
            )
            _text, stale_found = summarize(stale_sample, stale_sample.encode())
            if "posix-event-commit" not in stale_found or any(
                item != "posix-event-commit" and "posix-event-commit" in item
                for item in stale_found
            ):
                print(f"stale posix stage token changed: {stale_found}", file=sys.stderr)
                return 1
            stale_detail = _posix_event_detail(stale_sample)
            if detail_re.fullmatch(stale_detail) is None:
                print(f"stale detail mismatch: {stale_detail}", file=sys.stderr)
                return 1
            blocked_field = stale_detail.split("blocked-paths=", 1)[1].split(" fix=", 1)[0]
            if any(part.startswith("docs/") for part in blocked_field.split(",")):
                print(f"docs path leaked into blocked-paths: {stale_detail}", file=sys.stderr)
                return 1
            print(f"stale posix-event detail: {stale_detail}")
        return 0
    profile_name = _argv_value("--profile")
    iterations_text = _argv_value("--iterations")
    if profile_name == "" or iterations_text == "":
        return 2
    profile_check = None
    if profile_name is not None or iterations_text is not None:
        if profile_name is None or iterations_text is None:
            print("usage: --profile and --iterations are both required", file=sys.stderr)
            return 2
        try:
            profile_check = {
                "profile": _load_profile(profile_name),
                "iterations": int(iterations_text),
                "allow_cpu0_only": "--allow-cpu0-only" in sys.argv,
                "suite": _argv_value("--suite"),
            }
            if profile_check["suite"] not in (None, *SUITE_SPEC):
                raise ValueError(f"unknown --suite {profile_check['suite']}")
        except ValueError as error:
            print(str(error), file=sys.stderr)
            return 2
    consumed = set()
    for flag in ("--profile", "--iterations", "--seed", "--post-guest", "--suite"):
        if flag in sys.argv:
            consumed.add(sys.argv[sys.argv.index(flag) + 1])
    positionals = [
        item for item in sys.argv[1:] if not item.startswith("--") and item not in consumed
    ]
    if len(positionals) != 1:
        print(
            "usage: summarize-hermes-campaign.py [--profile smpN --iterations N [--suite smoke|sop]] SERIAL",
            file=sys.stderr,
        )
        return 2
    path = pathlib.Path(positionals[0])
    text, raw = load_serial(path)
    post_guest_text = None
    post_guest_flag = _argv_value("--post-guest")
    post_guest_path = None
    if post_guest_flag:
        post_guest_path = pathlib.Path(post_guest_flag)
        post_guest_text = post_guest_path.read_text(encoding="utf-8", errors="replace")
    run_dir = str(post_guest_path.parent) if post_guest_path is not None else str(path.parent)
    out = ROOT / "verification/logs/campaign-summary.txt"
    if profile_name is not None:
        seed = _argv_value("--seed") or "noseed"
        suite = resolve_suite(text, profile_check.get("suite"))[0] or "unknown"
        out = ROOT / "verification" / "logs" / f"summary-{suite}.txt"
    rendered, problems = summarize(
        text,
        raw,
        profile_check=profile_check,
        post_guest_text=post_guest_text,
        run_dir=run_dir,
    )
    out.write_text(rendered)
    print(out)
    for line in rendered.splitlines():
        if line.startswith("Hermes test-all coverage "):
            print(line)
            break
    if problems:
        print("campaign summary rejected: " + ",".join(problems), file=sys.stderr)
        if "posix-event-commit" in problems:
            print(_posix_event_detail(text), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

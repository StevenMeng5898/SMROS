#!/usr/bin/env bash
# Check that source files are classified for Verus and shared logic is wired.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

status=0

if [ -f verification/logs/verus-syscall.log ]; then
    python3 - <<'PY'
import json, pathlib, re
root = pathlib.Path("verification/logs")
names = [
    "verus-syscall",
    "verus-kernel-objects",
    "verus-kernel-lowlevel",
    "verus-user-level",
    "verus-services",
]
first = (root / "verus-syscall.log").read_text()
header = first.split("\n{", 1)[0]
lines = ["===== make verus summary ====="]
for key in ("utc", "git_head", "git_dirty"):
    match = re.search(rf"^{key}=(.*)$", header, re.M)
    if match:
        lines.append(f"{key}={match.group(1)}")
lines.append("Per-harness totals from Verus --output-json. Full JSON stays local and is not committed.")
for name in names:
    text = (root / f"{name}.log").read_text()
    # Verus warnings can quote macro bodies, and those bodies contain `{`.
    # The JSON object itself is the first value that starts at the beginning
    # of a line. This is the same split audit-verus-proofs.py uses (`\n{`);
    # it does not drop errors or change any threshold.
    decoder = json.JSONDecoder()
    matches = []
    pos = 0
    while True:
        marker = text.find("\n{", pos)
        if marker < 0:
            break
        try:
            parsed, _end = decoder.raw_decode(text[marker + 1 :])
        except json.JSONDecodeError:
            pos = marker + 2
            continue
        results = parsed.get("verification-results") if isinstance(parsed, dict) else None
        if (
            isinstance(results, dict)
            and "errors" in results
            and "success" in results
        ):
            matches.append(parsed)
        pos = marker + 1
    if len(matches) == 0:
        raise SystemExit(
            f"{name}.log has no verification-results object that also contains errors and success"
        )
    if len(matches) != 1:
        raise SystemExit(f"{name}.log has {len(matches)} verification-results objects")
    data = matches[0]
    result = data["verification-results"]
    lines.append(
        f"{name}: verified={result.get('verified')} errors={result.get('errors')} success={result.get('success')}"
    )
(root / "make-verus-summary.txt").write_text("\n".join(lines) + "\n")
PY
fi

contains_fixed() {
    local needle="$1"
    local path="$2"
    grep -R -F -q -- "$needle" "$path"
}

contains_regex() {
    local pattern="$1"
    local path="$2"
    grep -R -E -q -- "$pattern" "$path"
}

macro_lines() {
    local path="$1"
    grep -E -o '^macro_rules! [A-Za-z0-9_]+ ' "$path" || true
}

shared_files="$(
    find src -type f -name '*_logic_shared.rs'
    printf '%s\n' \
        src/syscall/syscall_bridge_shared.rs \
        src/syscall/linux_runtime_lock_shared.rs \
        src/kernel_objects/cap_shadow_model_shared.rs
)"
shared_files="$(printf '%s\n' "$shared_files" | sort -u)"

for src_file in $shared_files; do
    include_path="../../../$src_file"
    if ! contains_fixed "include!(\"$include_path\")" verification; then
        echo "missing Verus include for shared logic: $src_file" >&2
        status=1
    fi
done

while IFS= read -r src_file; do
    while IFS= read -r macro_line; do
        [ -n "$macro_line" ] || continue
        macro_name="${macro_line#macro_rules! }"
        macro_name="${macro_name%% *}"
        case "$macro_name" in
            smros_ko_align_up_checked_body)
                # Verus currently reports Rust's usize::is_power_of_two as unsupported.
                # Keep this exception explicit so the gap is visible and removable.
                continue
                ;;
        esac

        if ! contains_regex "${macro_name}!" verification; then
            echo "missing Verus macro use: $src_file $macro_name" >&2
            status=1
        fi
    done < <(macro_lines "$src_file")
done < <(printf '%s\n' "$shared_files")

classified_file="$(mktemp)"
generated_file="$(mktemp)"
cleanup() {
    rm -f "$classified_file" "$generated_file"
}
trap cleanup EXIT

sed -n 's/^- `\(src\/.*\.\(rs\|S\)\)`$/\1/p' docs/VERUS_COVERAGE.md | sort >"$classified_file"
find src -type f \( -name '*.rs' -o -name '*.S' \) | sort >"$generated_file"

if ! diff -u "$generated_file" "$classified_file"; then
    echo "docs/VERUS_COVERAGE.md must classify every src/*.rs and src/*.S file" >&2
    status=1
fi

# Each inventory line must carry exactly one of the six coverage labels.
# This check is in addition to the path-set diff above.
if ! python3 - <<'PY'
import pathlib, re, sys
text = pathlib.Path("docs/VERUS_COVERAGE.md").read_text()
lines = text.splitlines()
path_re = re.compile(r"^- `(src/.*\.(?:rs|S))`$")
label_re = re.compile(r"^  - (已证明|待证明|公理或可信计算基|规范假设|超出范围|未覆盖)$")
missing = []
for index, line in enumerate(lines):
    if not path_re.match(line):
        continue
    if index + 1 >= len(lines) or not label_re.match(lines[index + 1]):
        missing.append(line)
if missing:
    print("docs/VERUS_COVERAGE.md entry is missing exactly one coverage label:", file=sys.stderr)
    for line in missing:
        print(line, file=sys.stderr)
    sys.exit(1)
PY
then
    status=1
fi

if ! python3 scripts/audit-verus-proofs.py --self-test; then
    status=1
fi

if ! python3 scripts/audit-verus-mutation.py --self-test; then
    status=1
fi

if ! python3 scripts/audit-verus-proofs.py; then
    status=1
fi

if ! python3 - <<'PY'
import pathlib, re, subprocess, sys

text = pathlib.Path("docs/VERUS_COVERAGE.md").read_text()
heading = "## 规范假设"
if heading not in text:
    print("missing section ## 规范假设", file=sys.stderr)
    sys.exit(1)
section = text.split(heading, 1)[1]
next_heading = re.search(r"\n## ", section)
body = section[: next_heading.start()] if next_heading else section
parts = re.split(r"\n### (A-H\d+)\s*\n", body)
blocks = {}
if len(parts) >= 3:
    iterator = iter(parts[1:])
    for ident, content in zip(iterator, iterator):
        blocks[ident] = content
labels = ("声明:", "不在 Verus 证明内:", "运行时兜底:", "使用它的证明:")
mentioned = sorted(set(re.findall(r"A-H\d+", text)))
if not mentioned:
    print("no A-H identifiers in docs/VERUS_COVERAGE.md", file=sys.stderr)
    sys.exit(1)
failed = False
for ident in mentioned:
    content = blocks.get(ident)
    if content is None:
        print(f"{ident} has no block under ## 规范假设", file=sys.stderr)
        failed = True
        continue
    for label in labels:
        if not any(line.startswith(label) for line in content.splitlines()):
            print(f"{ident} missing label line {label}", file=sys.stderr)
            failed = True
    runtime = "\n".join(line for line in content.splitlines() if line.startswith("运行时兜底:"))
    for name in re.findall(r"`([a-z][a-z0-9_]*)`", runtime):
        found = subprocess.run(
            ["grep", "-R", "-n", "-E", rf"fn {name}\b", "tests"],
            capture_output=True,
            text=True,
        )
        if found.returncode != 0:
            print(f"{ident} runtime test fn {name} not found under tests/", file=sys.stderr)
            if found.stdout:
                print(found.stdout, file=sys.stderr)
            failed = True
if failed:
    sys.exit(1)
PY
then
    status=1
fi

if [ "$status" -eq 0 ]; then
    echo "Verus coverage audit passed."
fi

exit "$status"

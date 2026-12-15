#!/usr/bin/env bash
# Bounded assist/auto loop around smros-shell-replay.py.
# Automatic edits stay off unless SMROS_LOOP_FIX=1.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

REPLAY="${SMROS_PTY_REPLAY:-$ROOT/scripts/smros-shell-replay.py}"
BUNDLE="${SMROS_PTY_BUNDLE:-$ROOT/scripts/sop-bundle.py}"
FIX="${SMROS_LOOP_FIX:-0}"
PUSH="${SMROS_LOOP_PUSH:-1}"
CLI_CMD="${SMROS_CLI_CMD:-}"
CLI_MODE="${SMROS_CLI_PROMPT_MODE:-arg}"
CLI_TIMEOUT="${SMROS_CLI_TIMEOUT:-7200}"
SKIP_UNIT="${SMROS_LOOP_SKIP_UNIT_TESTS:-0}"

MODE=""
STAGE=""
SMP=""
EXTRA_ARGS=""
MAX_ITER=3
HEARTBEAT=600
SELF_TEST=0

usage() {
  echo "usage: sop-loop.sh --mode assist|auto --stage smoke|pre-sop|sop|case:NAME|suite:fast|session:DIR [--smp N] [--args TEXT] [--max-iter N] [--heartbeat SECS] [--self-test]" >&2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --mode) MODE="${2:?}"; shift 2 ;;
    --stage) STAGE="${2:?}"; shift 2 ;;
    --smp) SMP="${2:?}"; shift 2 ;;
    --args) EXTRA_ARGS="${2:?}"; shift 2 ;;
    --max-iter) MAX_ITER="${2:?}"; shift 2 ;;
    --heartbeat) HEARTBEAT="${2:?}"; shift 2 ;;
    --self-test) SELF_TEST=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done

branch_name_ok() {
  # Any card on a work-item branch: M1, M2, M3-6, M4-5, …
  case "$1" in
    wi/WI-*/*) return 0 ;;
    *) return 1 ;;
  esac
}

if [ "$SELF_TEST" = 1 ]; then
  fail=0
  probe() {
    local name="$1" want="$2" got=no
    if branch_name_ok "$name"; then got=yes; fi
    if [ "$got" != "$want" ]; then
      echo "branch_name_ok $name => $got, want $want" >&2
      fail=1
    fi
  }
  probe "wi/WI-PTY-20261213/M1" yes
  probe "wi/WI-PTY-20261213/M2" yes
  probe "wi/WI-YYYYMMDD-NNN/M3-6" yes
  probe "wi/WI-YYYYMMDD-NNN/M4-5" yes
  probe "master" no
  probe "feat/pty-loop" no
  probe "wi/not-a-workitem/M1" no
  if ! grep -q 'if ! branch_ok_for_commit; then' "$0"; then
    echo "branch_ok_for_commit is not called" >&2
    fail=1
  fi
  if ! grep -q 'clamp_lock_wait' "$ROOT/scripts/smros-shell-replay.py"; then
    echo "replay lock wait is not capped" >&2
    fail=1
  fi
  if ! grep -q 'clamp_lock_wait' "$ROOT/scripts/smros-shell-record.py"; then
    echo "record lock wait is not capped" >&2
    fail=1
  fi
  if [ "$fail" != 0 ]; then
    echo "[PTY-LOOP] [loop:self-test] [00:00:00] [Status: blocked] [self-test failed]" >&2
    exit 1
  fi
  echo "[PTY-LOOP] [loop:self-test] [00:00:00] [Status: done] [self-test ok]"
  exit 0
fi

if [ -z "$MODE" ] || [ -z "$STAGE" ]; then
  usage
  exit 2
fi
case "$MODE" in
  assist|auto) ;;
  *) echo "unknown mode $MODE" >&2; exit 2 ;;
esac

mkdir -p target/sop-loop
START_EPOCH=$(date +%s)
echo replay > target/sop-loop/phase
echo 0 > target/sop-loop/iter
echo none > target/sop-loop/last-sig

elapsed() {
  local s=$(( $(date +%s) - START_EPOCH ))
  printf '%02d:%02d:%02d' $((s / 3600)) $(((s % 3600) / 60)) $((s % 60))
}

report() {
  local status="$1"
  shift
  echo "[PTY-LOOP] [loop:${STAGE}] [$(elapsed)] [Status: ${status}] [$*]"
}

HB_PID=""
cleanup() {
  if [ -n "${HB_PID}" ]; then
    kill "$HB_PID" >/dev/null 2>&1 || true
    wait "$HB_PID" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

# One process, not a shell plus sleep: a leftover sleep would keep stdout open
# and make a capturing parent wait until the sleep finishes.
python3 - "$HEARTBEAT" "$STAGE" "$MAX_ITER" "$START_EPOCH" <<'PY' &
import os, sys, time, pathlib
interval = float(sys.argv[1])
stage, maximum, started = sys.argv[2], sys.argv[3], int(sys.argv[4])
while True:
    time.sleep(interval)
    def read(name, default):
        path = pathlib.Path("target/sop-loop") / name
        try:
            return path.read_text(encoding="utf-8").strip() or default
        except OSError:
            return default
    whole = max(0, int(time.time()) - started)
    clock = f"{whole // 3600:02d}:{(whole % 3600) // 60:02d}:{whole % 60:02d}"
    phase = read("phase", "replay")
    sig = read("last-sig", "none")
    iteration = read("iter", "0")
    print(
        f"[PTY-LOOP] [loop:{stage}] [{clock}] [Status: running] "
        f"[iter={iteration}/{maximum} phase={phase} sig={sig} child_pid={os.getpid()}]",
        flush=True,
    )
PY
HB_PID=$!

latest_sig_file() {
  python3 - <<'PY'
from pathlib import Path
cands = []
for root in (Path("target/pty-runs"), Path("target/sop-bundles")):
    if root.exists():
        cands.extend(root.rglob("signature.txt"))
if not cands:
    print("")
else:
    print(max(cands, key=lambda path: path.stat().st_mtime))
PY
}

alert() {
  local code="$1"
  shift
  report blocked "$*"
  printf '%s\n' "$*" > target/sop-loop/ALERT.txt
  if [ -n "${SMROS_ALERT_CMD:-}" ]; then
    # shellcheck disable=SC2086
    ${SMROS_ALERT_CMD} target/sop-loop/ALERT.txt || true
  fi
  exit "$code"
}

run_stage() {
  echo replay > target/sop-loop/phase
  local cmd=()
  case "$STAGE" in
    smoke) cmd=("$REPLAY" --hermes smoke) ;;
    sop) cmd=("$REPLAY" --hermes sop) ;;
    pre-sop) cmd=("$REPLAY" --hermes pre-sop) ;;
    suite:fast|suite:long) cmd=("$REPLAY" --suite "${STAGE#suite:}") ;;
    case:*) cmd=("$REPLAY" --case "${STAGE#case:}") ;;
    session:*)
      echo bundle > target/sop-loop/phase
      python3 "$BUNDLE" --session "${STAGE#session:}" --grade
      return
      ;;
    *)
      echo "unknown stage $STAGE" >&2
      return 3
      ;;
  esac
  if [ -n "$SMP" ]; then
    cmd+=(--smp "$SMP")
  fi
  if [ -n "$EXTRA_ARGS" ]; then
    cmd+=(--args "$EXTRA_ARGS")
  fi
  "${cmd[@]}"
}

head_now() {
  git rev-parse HEAD
}

call_cli() {
  echo cli > target/sop-loop/phase
  local prompt="target/sop-loop/cli-prompt.md"
  local sig_file
  sig_file="$(latest_sig_file)"
  if [ -n "$sig_file" ] && [ -f "$(dirname "$sig_file")/cli-prompt.md" ]; then
    cp "$(dirname "$sig_file")/cli-prompt.md" "$prompt"
  else
    printf '修复签名 %s\n' "$(cat target/sop-loop/last-sig)" > "$prompt"
  fi
  set +e
  if [ "$CLI_MODE" = "stdin" ]; then
    timeout "$CLI_TIMEOUT" bash -c "$CLI_CMD" < "$prompt"
  else
    timeout "$CLI_TIMEOUT" bash -c "$CLI_CMD $(printf '%q' "$(cat "$prompt")")"
  fi
  local rc=$?
  set -e
  return "$rc"
}

repro_file() {
  local sig_file
  sig_file="$(latest_sig_file)"
  if [ -z "$sig_file" ]; then
    echo ""
    return
  fi
  echo "$(dirname "$sig_file")/repro.sh"
}

verify_repro() {
  echo verify > target/sop-loop/phase
  local repro
  repro="$(repro_file)"
  if [ -z "$repro" ] || [ ! -f "$repro" ]; then
    echo "missing repro.sh" >&2
    return 1
  fi
  bash "$repro" --level 1
}

inner_checks() {
  verify_repro
  if [ "$SKIP_UNIT" != 1 ]; then
    bash scripts/test-pty-loop.sh
  fi
  "$REPLAY" --suite fast
}

maybe_push() {
  [ "$PUSH" = 1 ] || return 0
  local br
  br="$(git rev-parse --abbrev-ref HEAD)"
  if branch_name_ok "$br"; then
    git push -u origin "$br"
    return 0
  fi
  echo "REFUSE: current branch $br is not wi/<WI-ID>/<card>; refusing to push" >&2
  exit 3
}

on_pass() {
  report done "stage passed"
  maybe_push
  exit 0
}

branch_ok_for_commit() {
  local br
  br="$(git rev-parse --abbrev-ref HEAD)"
  if branch_name_ok "$br"; then
    return 0
  fi
  echo "REFUSE: current branch $br is not wi/<WI-ID>/<card>; refusing to commit" >&2
  return 1
}

remember_sig() {
  local sig_file sig
  sig_file="$(latest_sig_file)"
  sig=""
  if [ -n "$sig_file" ]; then
    sig="$(tr -d '[:space:]' < "$sig_file")"
  fi
  printf '%s' "$sig" > target/sop-loop/last-sig
  printf '%s' "$sig"
}

if [ "$MODE" = "assist" ]; then
  set +e
  run_stage
  rc=$?
  set -e
  if [ "$rc" -eq 0 ]; then
    on_pass
  fi
  echo bundle > target/sop-loop/phase
  sig="$(remember_sig)"
  if [ "$FIX" != 1 ] || [ -z "$CLI_CMD" ]; then
    report done "取证完成，等待人工处理 sig=${sig}"
    exit 10
  fi
  before="$(head_now)"
  if ! branch_ok_for_commit; then
    exit 3
  fi
  if ! call_cli; then
    alert 22 "CLI failed"
  fi
  after="$(head_now)"
  if [ "$before" = "$after" ]; then
    alert 22 "CLI made no commit"
  fi
  if ! inner_checks; then
    alert 22 "inner self-check failed"
  fi
  short="$(git rev-parse --short HEAD)"
  report done "已修复并提交 ${short}；请你手动重跑：scripts/smros-shell-record.py --smp 8   然后在 shell 里敲 hermes test-all sop"
  exit 10
fi

prev=""
iter=1
while [ "$iter" -le "$MAX_ITER" ]; do
  echo "$iter" > target/sop-loop/iter
  set +e
  run_stage
  rc=$?
  set -e
  if [ "$rc" -eq 0 ]; then
    on_pass
  fi
  echo bundle > target/sop-loop/phase
  sig="$(remember_sig)"
  if [ -n "$prev" ] && [ "$sig" = "$prev" ]; then
    alert 20 "same signature ${sig}"
  fi
  prev="$sig"
  if [ "$FIX" != 1 ] || [ -z "$CLI_CMD" ]; then
    report done "取证完成，未开启 FIX sig=${sig}"
    exit 10
  fi
  if [ "$iter" -eq "$MAX_ITER" ]; then
    alert 21 "reached max-iter ${MAX_ITER} sig=${sig}"
  fi
  before="$(head_now)"
  if ! branch_ok_for_commit; then
    exit 3
  fi
  if ! call_cli; then
    alert 22 "CLI failed"
  fi
  after="$(head_now)"
  if [ "$before" = "$after" ]; then
    alert 22 "CLI made no commit"
  fi
  set +e
  verify_repro
  repro_rc=$?
  set -e
  if [ "$repro_rc" -ne 0 ]; then
    newsig="$(remember_sig)"
    if [ "$newsig" = "$sig" ]; then
      alert 20 "repro still ${sig}"
    fi
    alert 22 "repro failed with a different signature"
  fi
  iter=$((iter + 1))
done
alert 21 "reached max-iter ${MAX_ITER}"

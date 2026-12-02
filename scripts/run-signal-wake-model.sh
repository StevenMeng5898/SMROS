#!/usr/bin/env bash
# CBMC + herd7 gate for verification/signal. CURRENT/TIMER/mutants must fail;
# FIXED must succeed. Missing herd7 is a failure.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$ROOT/.tools/herd7/current:$ROOT/.tools/cbmc/current:$PATH"
SRC="$ROOT/verification/signal/signal_wake.c"
CBMC_FLAGS=(--function cbmc_signal_wake -DCBMC --unwind 6 --unwinding-assertions
    --bounds-check --pointer-check --signed-overflow-check --unsigned-overflow-check)

fail=0

require() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "missing $1"
        exit 1
    fi
}

require cbmc
require herd7

run_cbmc() {
    local name="$1"
    shift
    echo "----- cbmc $name -----"
    echo "command=cbmc ${CBMC_FLAGS[*]} $*"
    local log
    log="$(mktemp)"
    set +e
    cbmc "${CBMC_FLAGS[@]}" "$@" "$SRC" >"$log" 2>&1
    local rc=$?
    set -e
    cat "$log"
    if grep -q "VERIFICATION FAILED" "$log"; then
        echo "cbmc_$name=FAILED rc=$rc"
        echo FAILED
    elif grep -q "VERIFICATION SUCCESSFUL" "$log"; then
        echo "cbmc_$name=SUCCESSFUL rc=$rc"
        echo SUCCESSFUL
    else
        echo "cbmc_$name=UNKNOWN rc=$rc"
        echo UNKNOWN
    fi
    rm -f "$log"
}

expect() {
    local name="$1"
    local want="$2"
    local got
    got="$(run_cbmc "$name" "${@:3}" | tail -n 1)"
    echo "expect_$name=$want got=$got"
    if [ "$got" != "$want" ]; then
        fail=1
    fi
}

expect CURRENT FAILED -DCURRENT
expect TIMER FAILED -DTIMER
expect MUTANT_A FAILED -DMUTANT_A
expect MUTANT_C FAILED -DMUTANT_C
expect FIXED SUCCESSFUL -DFIXED

run_herd() {
    local name="$1"
    local file="$2"
    local want="$3"
    echo "----- herd7 $name -----"
    echo "command=herd7 $file"
    local out
    out="$(herd7 "$file" 2>&1)" || true
    printf '%s\n' "$out"
    local got=UNKNOWN
    if printf '%s\n' "$out" | grep -q "Sometimes"; then
        got=Sometimes
    elif printf '%s\n' "$out" | grep -q "Never"; then
        got=Never
    elif printf '%s\n' "$out" | grep -q "Always"; then
        got=Always
    fi
    echo "herd_$name=$got want=$want"
    if [ "$got" != "$want" ]; then
        fail=1
    fi
}

run_herd current "$ROOT/verification/signal/signal_wake_current.litmus" Sometimes
run_herd fixed "$ROOT/verification/signal/signal_wake_fixed.litmus" Never

if [ "$fail" -ne 0 ]; then
    echo "signal-wake model gate failed"
    exit 1
fi
echo "signal-wake model gate passed"
exit 0

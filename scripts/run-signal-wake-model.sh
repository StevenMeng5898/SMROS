#!/usr/bin/env bash
# CBMC + herd7 gate for verification/signal. Mutants must fail; FIXED must
# succeed. Missing herd7 is a failure. Mutant CBMC logs must mention the
# expected property (P1/P2) so a harness crash is not counted as a kill.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$ROOT/.tools/herd7/current:$ROOT/.tools/cbmc/current:$PATH"
SRC="$ROOT/verification/signal/signal_wake.c"
LITMUS="$ROOT/verification/signal/litmus"
CBMC_FLAGS=(--function cbmc_signal_wake -DCBMC --unwind 8 --unwinding-assertions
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
    local got=UNKNOWN
    if grep -q "VERIFICATION FAILED" "$log"; then
        got=FAILED
    elif grep -q "VERIFICATION SUCCESSFUL" "$log"; then
        got=SUCCESSFUL
    fi
    echo "cbmc_$name=$got rc=$rc"
    if [ -n "${EXPECT_PROP:-}" ]; then
        if [ "$got" = FAILED ] && ! grep -q "$EXPECT_PROP" "$log"; then
            echo "cbmc_$name missing expected property $EXPECT_PROP"
            got=UNKNOWN
        fi
    fi
    echo "$got"
    rm -f "$log"
}

expect() {
    local name="$1"
    local want="$2"
    local prop=""
    shift 2
    case "${1:-}" in
        P1|P2|P3|P4|P5) prop="$1"; shift ;;
    esac
    local got
    got="$(EXPECT_PROP="$prop" run_cbmc "$name" "$@" | tail -n 1)"
    echo "expect_$name=$want got=$got prop=${prop:-none}"
    if [ "$got" != "$want" ]; then
        fail=1
    fi
}

expect CURRENT FAILED P1 -DCURRENT
expect TIMER FAILED P1 -DTIMER
expect MUTANT_A FAILED P1 -DMUTANT_A
expect MUTANT_C FAILED P1 -DMUTANT_C
expect MUT_NO_TOKEN FAILED P1 -DMUT_NO_TOKEN
expect MUT_PRECHECK FAILED P1 -DMUT_PRECHECK
expect MUT_ROLLBACK FAILED P1 -DMUT_ROLLBACK
expect MUT_TIMER_DISCARD FAILED P1 -DMUT_TIMER_DISCARD
expect MUT_FAILED_NO_WAKE FAILED P2 -DMUT_FAILED_NO_WAKE
expect MUT_SPLIT_SENDER FAILED P1 -DMUT_SPLIT_SENDER
expect MUT_REQUIRE_BLOCKED FAILED P1 -DMUT_REQUIRE_BLOCKED
expect FIXED SUCCESSFUL -DFIXED

SMP2_FLAGS=(--function cbmc_signal_wake_smp2 -DCBMC --unwind 6 --unwinding-assertions
    --bounds-check --pointer-check --signed-overflow-check --unsigned-overflow-check)
SMP2_SRC="$ROOT/verification/signal/signal_wake_smp2.c"

run_cbmc_smp2() {
    local name="$1"
    shift
    echo "----- cbmc $name -----"
    echo "command=cbmc ${SMP2_FLAGS[*]} $*"
    local log
    log="$(mktemp)"
    set +e
    cbmc "${SMP2_FLAGS[@]}" "$@" "$SMP2_SRC" >"$log" 2>&1
    local rc=$?
    set -e
    cat "$log"
    local got=UNKNOWN
    if grep -q "VERIFICATION FAILED" "$log"; then
        got=FAILED
    elif grep -q "VERIFICATION SUCCESSFUL" "$log"; then
        got=SUCCESSFUL
    fi
    echo "cbmc_$name=$got rc=$rc"
    if [ -n "${EXPECT_PROP:-}" ] && [ "$EXPECT_PROP" != "none" ]; then
        if [ "$got" = FAILED ] && ! grep -q "$EXPECT_PROP" "$log"; then
            echo "cbmc_$name missing expected property $EXPECT_PROP"
            got=UNKNOWN
        fi
    fi
    echo "$got"
    rm -f "$log"
}

expect_smp2() {
    local name="$1"
    local want="$2"
    local prop="$3"
    shift 3
    local got
    got="$(EXPECT_PROP="$prop" run_cbmc_smp2 "$name" "$@" | tail -n 1)"
    echo "expect_$name=$want got=$got prop=$prop"
    if [ "$got" != "$want" ]; then
        fail=1
    fi
}

expect_smp2 SMP2_FIXED SUCCESSFUL none
expect_smp2 SMP2_NO_ONCPU FAILED P6 -DSMP2_NO_ONCPU
expect_smp2 SMP2_PRECHECK FAILED P1 -DSMP2_PRECHECK

run_herd() {
    local name="$1"
    local file="$2"
    local want="$3"
    echo "----- herd7 $name -----"
    echo "command=herd7 $file"
    local out
    out="$(herd7 "$file" 2>&1)" || true
    printf '%s\n' "$out"
    if printf '%s\n' "$out" | grep -q "User error"; then
        echo "herd_$name=User error want=$want"
        fail=1
        return
    fi
    if ! printf '%s\n' "$out" | grep -q "Observation"; then
        echo "herd_$name=no Observation want=$want"
        fail=1
        return
    fi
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

run_herd SB_signal_wake_plain "$LITMUS/SB_signal_wake_plain.litmus" Sometimes
run_herd SB_signal_wake_stlr_ldapr "$LITMUS/SB_signal_wake_stlr_ldapr.litmus" Sometimes
run_herd SB_signal_wake_stlr_ldar "$LITMUS/SB_signal_wake_stlr_ldar.litmus" Never
run_herd SB_signal_wake_dmb "$LITMUS/SB_signal_wake_dmb.litmus" Never
run_herd MP_siginfo_plain "$LITMUS/MP_siginfo_plain.litmus" Sometimes
run_herd MP_siginfo_rel_acq "$LITMUS/MP_siginfo_rel_acq.litmus" Never
run_herd LOCK_handoff_stlr_ldaxr "$LITMUS/LOCK_handoff_stlr_ldaxr.litmus" Never
run_herd LOCK_handoff_str_ldaxr "$LITMUS/LOCK_handoff_str_ldaxr.litmus" Sometimes
run_herd LOCK_handoff_stlr_ldxr "$LITMUS/LOCK_handoff_stlr_ldxr.litmus" Sometimes
run_herd ONCPU_handoff_plain "$LITMUS/ONCPU_handoff_plain.litmus" Sometimes
run_herd ONCPU_handoff_stlr_ldar "$LITMUS/ONCPU_handoff_stlr_ldar.litmus" Never

if [ "$fail" -ne 0 ]; then
    echo "signal-wake model gate failed"
    exit 1
fi
echo "signal-wake model gate passed"
exit 0

#!/usr/bin/env bash
# Generate cargo-llvm-cov coverage for the host-side SMROS test crate.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
HOST_TARGET="$(rustc -vV | sed -n 's/^host: //p')"
MODE="${1:-host}"
export PATH="${HOME}/.cargo/bin:${PATH}"

if [ -z "$HOST_TARGET" ]; then
    echo "error: failed to detect rustc host target" >&2
    exit 1
fi

# Cargo discovers configuration from the invocation directory rather than the
# manifest directory. Run outside the repository so the kernel-only build-std
# configuration is not merged into this host build.
cd /

if ! cargo llvm-cov --version >/dev/null 2>&1; then
    echo "error: cargo-llvm-cov is not installed" >&2
    echo "hint: rustup component add llvm-tools-preview && cargo install --locked cargo-llvm-cov" >&2
    exit 1
fi

shift || true

COVERAGE_ROOT="${SMROS_COVERAGE_DIR:-$REPO_ROOT/target/coverage}"
LLVM_COV_TARGET_ROOT="${SMROS_LLVM_COV_TARGET_DIR:-$REPO_ROOT/target/llvm-cov}"
# Floor of the 8fb5b9b host-lib line coverage. Never lower this; ratchet up
# after new tests land.
LLVM_COV_FAIL_UNDER="${SMROS_LLVM_COV_FAIL_UNDER:-87}"
TARGET_ARGS=()
IGNORE_LIB_RS='(^|/)tests/host/src/lib\.rs$'

case "$MODE" in
    ut)
        OUTPUT_DIR="$COVERAGE_ROOT/ut"
        TARGET_ARGS=(--lib)
        DESCRIPTION="host unit tests"
        ;;
    it)
        OUTPUT_DIR="$COVERAGE_ROOT/it"
        TARGET_ARGS=(--tests)
        DESCRIPTION="host integration tests"
        ;;
    host|all)
        OUTPUT_DIR="$COVERAGE_ROOT/host"
        TARGET_ARGS=(--lib)
        DESCRIPTION="host unit tests"
        ;;
    *)
        echo "usage: $0 [ut|it|host] [extra cargo-llvm-cov args...]" >&2
        exit 2
        ;;
esac

mkdir -p "$OUTPUT_DIR" "$LLVM_COV_TARGET_ROOT"

echo "Generating llvm-cov HTML coverage for $DESCRIPTION on $HOST_TARGET..."
CARGO_TARGET_DIR="$LLVM_COV_TARGET_ROOT/$MODE" \
cargo llvm-cov \
    --manifest-path "$REPO_ROOT/tests/host/Cargo.toml" \
    --target "$HOST_TARGET" \
    --ignore-filename-regex "$IGNORE_LIB_RS" \
    --fail-under-lines "$LLVM_COV_FAIL_UNDER" \
    --html \
    --output-dir "$OUTPUT_DIR" \
    "${TARGET_ARGS[@]}" \
    "$@"

REPORT="$OUTPUT_DIR/html/index.html"
if [ -f "$REPORT" ]; then
    echo "llvm-cov HTML report: $REPORT"
elif [ -f "$OUTPUT_DIR/index.html" ]; then
    echo "llvm-cov HTML report: $OUTPUT_DIR/index.html"
else
    echo "warning: expected llvm-cov HTML report was not found under $OUTPUT_DIR" >&2
fi

#!/bin/sh
# Four assertions for hermes_result_line / hermes_result_is_pass.
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck disable=SC1091
. "$root/scripts/hermes-result-line.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $1" >&2
    exit 1
}

printf 'Hermes test-all result: PASS\n' >"$tmp/pass-lf"
line="$(hermes_result_line "$tmp/pass-lf")"
hermes_result_is_pass "$line" || fail "PASS\\n was not a pass"

printf 'Hermes test-all result: PASS\r\n' >"$tmp/pass-crlf"
line="$(hermes_result_line "$tmp/pass-crlf")"
hermes_result_is_pass "$line" || fail "PASS\\r\\n was not a pass"
printf '%s' "$line" | grep -q $'\r' && fail "PASS\\r\\n still contained CR"

printf 'Hermes test-all result: FAIL\r\n' >"$tmp/fail-crlf"
line="$(hermes_result_line "$tmp/fail-crlf")"
if hermes_result_is_pass "$line"; then
    fail "FAIL\\r\\n was treated as a pass"
fi

printf 'no result here\n' >"$tmp/empty"
line="$(hermes_result_line "$tmp/empty" || true)"
[ -z "$line" ] || fail "missing result line was not empty"
if hermes_result_is_pass "$line"; then
    fail "empty line was treated as a pass"
fi

echo "hermes result line: 4 assertions passed"

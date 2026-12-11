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

printf 'Hermes test-all result: PASS FAIL\r\n' >"$tmp/pass-fail"
line="$(hermes_result_line "$tmp/pass-fail")"
if hermes_result_is_pass "$line"; then
    fail "PASS FAIL was treated as a pass"
fi
printf 'Hermes test-all result: PASS (skipped)\r\n' >"$tmp/pass-skipped"
line="$(hermes_result_line "$tmp/pass-skipped")"
if hermes_result_is_pass "$line"; then
    fail "PASS (skipped) was treated as a pass"
fi
printf 'Hermes test-all result: PASS   \r\n' >"$tmp/pass-pad"
line="$(hermes_result_line "$tmp/pass-pad")"
hermes_result_is_pass "$line" || fail "PASS with trailing spaces was not a pass"

printf 'Hermes test-all result: PASS\r\nHermes test-all result: FAIL\r\n' >"$tmp/multi"
line="$(hermes_result_line "$tmp/multi")"
printf '%s' "$line" | grep -q 'result: FAIL' || fail "hermes_result_line did not keep the last line"
if hermes_result_is_pass "$line"; then
    fail "the last FAIL line was treated as a pass"
fi

set +e
out="$(bash "$root/scripts/run-hermes-campaign.sh" --check-log smp4 10 check "$tmp/empty" 2>&1)"
rc=$?
set -e
[ "$rc" -ne 0 ] || fail "--check-log accepted a log with no result line"
printf '%s\n' "$out" | grep -q 'campaign produced no result line' || fail "missing-result path did not say so"
grep -F 'hermes_result_line "$LOG" || true' "$root/scripts/run-hermes-campaign.sh" >/dev/null \
    || fail "conclude_campaign does not guard hermes_result_line with || true"

echo "hermes result line: 7 assertions passed"

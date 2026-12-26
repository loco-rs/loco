#!/usr/bin/env bash
# Builds and tests the golden blog app, then prints one summary line:
#   compile errors: N          when the app or its tests do not compile
#   tests passed: P of T       when they compile
# Exits 0 only when everything compiles and every test passes.
set -uo pipefail

cd "$(dirname "$0")"

build_log="$(mktemp)"
test_log="$(mktemp)"
trap 'rm -f "$build_log" "$test_log"' EXIT

cargo test --no-run --message-format short >"$build_log" 2>&1
build_status=$?
errors="$(grep -cE '^[^ ]+:[0-9]+:[0-9]+: error' "$build_log" || true)"

if [ "$build_status" -ne 0 ]; then
    if [ "${VERBOSE:-0}" = "1" ]; then
        cat "$build_log"
    fi
    if [ "$errors" -eq 0 ]; then
        errors=1
    fi
    echo "compile errors: $errors"
    exit 1
fi

cargo test --no-fail-fast >"$test_log" 2>&1
test_status=$?
if [ "${VERBOSE:-0}" = "1" ]; then
    cat "$test_log"
fi

passed=0
failed=0
while read -r p f; do
    passed=$((passed + p))
    failed=$((failed + f))
done < <(sed -nE 's/^test result: [A-Za-z]+\. ([0-9]+) passed; ([0-9]+) failed.*/\1 \2/p' "$test_log")

echo "tests passed: $passed of $((passed + failed))"
if [ "$test_status" -ne 0 ] || [ "$failed" -ne 0 ]; then
    exit 1
fi

#!/usr/bin/env bash
# Records only the tests matching a minitest `-n` pattern, on fresh databases, and swaps them into the existing trace.
# To keep a test recorded this way, add it to modes.tsv (`isolated`): record_file.sh reads the pattern from there.
# Usage: bin/record_isolated.sh <sqlite3|postgresql> <test/cases/...rb> <name-pattern> [worker]
set -uo pipefail
. "$(dirname "$0")/passes.sh"
ADAPTER="$1"; FILE="$2"; WORKER="${4:-7}"
case "$ADAPTER" in sqlite3) TDIR=sqlite;; postgresql) TDIR=postgres;; *) echo "bad adapter"; exit 2;; esac
REL="${FILE#test/cases/}"; REL="${REL#test/}"
OUT="${ORACLE_TRACES:-$HERE/traces}/$TDIR/${REL%.rb}.json"
[ -f "$OUT" ] || { echo "no trace $OUT"; exit 1; }
oracle_setup "$ADAPTER" "$FILE" "${ORACLE_WORK:-$HERE/scratch}/iso-$TDIR-w$WORKER" "$WORKER" || exit 1
ORACLE_ONLY="$3" oracle_passes "$WORK/part.json" && ruby "$HERE/bin/replace_tests.rb" "$OUT" "$WORK/part.json"

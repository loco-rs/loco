#!/usr/bin/env bash
# Records one activerecord test file twice (fresh databases each time, the second pass under another seed, date and
# time) and merges the passes into traces/<adapter>/<file>.json, in the way modes.tsv says for that file.
# Usage: bin/record_file.sh <sqlite3|postgresql|trilogy> <test/cases/...rb> [worker]
#   ORACLE_TRACES=<dir>   write under <dir> instead of traces/
#   ORM_PG18_URL=<url>    the PostgreSQL 18 server for the `pg18` rows of modes.tsv; without it those tests are
#                         kept from the committed trace
set -uo pipefail
. "$(dirname "$0")/passes.sh"
ADAPTER="$1"; FILE="$2"; WORKER="${3:-0}"
case "$ADAPTER" in sqlite3) TDIR=sqlite;; postgresql) TDIR=postgres;; trilogy) TDIR=mysql;; *) echo "bad adapter"; exit 2;; esac
# A file of another adapter defines no tests here: it has no trace.
case "$ADAPTER:$FILE" in
  *:test/cases/adapters/"$ADAPTER"/*) ;;
  *:test/cases/adapters/*/*) echo "$FILE: not a file of $ADAPTER"; exit 0;;
esac
REL="${FILE#test/cases/}"; REL="${REL#test/}"; REL="${REL%.rb}.json"   # test/activejob/x_test.rb -> activejob/x_test.json
TRACES="${ORACLE_TRACES:-$HERE/traces}"
WORK="${ORACLE_WORK:-$HERE/scratch}/ar-$TDIR-w$WORKER"
mkdir -p "$WORK" "$TRACES"
WORK="$(cd "$WORK" && pwd)"; TRACES="$(cd "$TRACES" && pwd)"
# Put in place at the end, when every part is recorded.
OUT="$WORK/trace.json"; REV="$WORK/trace-rev.json"
# <mode>: the test pattern of each modes.tsv row of this file and adapter with that mode.
modes() { awk -F'\t' -v a="$ADAPTER" -v f="$FILE" -v m="$1" '!/^#/ && $1 == a && $2 == f && $3 == m { print $4 }' "$HERE/modes.tsv"; }
[ -n "$(modes in_process)" ] && export ORACLE_NO_ISOLATION=1
[ -n "$(modes carry)" ] && export ORACLE_ISOLATION_CARRY=1

oracle_setup "$ADAPTER" "$FILE" "$WORK" "$WORKER" || exit 1
oracle_passes "$OUT" || exit 1

while read -r pattern; do
  [ -n "$pattern" ] || continue
  # `isolated`: a test whose answer in the full file depends on what other tests left in the database.
  ORACLE_ONLY="$pattern" oracle_passes "$WORK/part.json" && ruby "$HERE/bin/replace_tests.rb" "$OUT" "$WORK/part.json" || exit 1
done < <(modes isolated)

rev="$(modes reversed)"
if [ -n "$rev" ]; then
  # `reversed`: the same file under `PRAGMA reverse_unordered_selects`, of which only the named tests are kept.
  cp "$OUT" "$REV"
  ORACLE_REVERSE_UNORDERED=1 oracle_passes "$WORK/part.json" || exit 1
  ruby "$HERE/bin/replace_tests.rb" "$REV" "$WORK/part.json" --only "$rev" || exit 1
fi

pg18="$(modes pg18)"
if [ -n "$pg18" ]; then
  # `pg18`: tests Rails defines only on PostgreSQL 18 (or with an extension installed there).
  if [ -n "${ORM_PG18_URL:-}" ]; then
    ( export ORM_PG_URL="$ORM_PG18_URL"
      oracle_setup "$ADAPTER" "$FILE" "$WORK" "$WORKER" && oracle_passes "$WORK/part.json" ) || exit 1
    ruby "$HERE/bin/replace_tests.rb" "$OUT" "$WORK/part.json" --add --only "$pg18" || exit 1
  else
    git -C "$HERE" show "HEAD:./traces/$TDIR/$REL" > "$WORK/part.json" || exit 1
    ruby "$HERE/bin/replace_tests.rb" "$OUT" "$WORK/part.json" --add --only "$pg18" || exit 1
    echo "$FILE: ORM_PG18_URL is not set, tests matching $pg18 kept as committed"
  fi
fi

place() { mkdir -p "$(dirname "$2")" && cp "$1" "$2"; }
place "$OUT" "$TRACES/$TDIR/$REL"
if [ -n "$rev" ]; then place "$REV" "$TRACES/sqlite-rev/$REL"; fi

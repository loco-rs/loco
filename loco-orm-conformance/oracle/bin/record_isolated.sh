#!/usr/bin/env bash
# Re-records only the tests matching a minitest `-n` pattern, each run on a fresh database (seeds 1 and 2),
# and swaps them into the existing trace. For a test whose full-file recording picked up state another test leaked.
# Usage: bin/record_isolated.sh <sqlite3|postgresql> <test/cases/...rb> <name-pattern> [worker]
set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
ADAPTER="$1"; FILE="$2"; PATTERN="$3"; WORKER="${4:-7}"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AR="$RAILS_DIR/activerecord"
case "$ADAPTER" in sqlite3) TDIR=sqlite;; postgresql) TDIR=postgres;; *) echo "bad adapter"; exit 2;; esac
REL="${FILE#test/cases/}"
OUT="$HERE/traces/$TDIR/${REL%.rb}.json"
[ -f "$OUT" ] || { echo "no trace $OUT"; exit 1; }
WORK="${ORACLE_WORK:-$HERE/scratch}/iso-$TDIR-w$WORKER"
mkdir -p "$WORK"
export LANG=C.UTF-8 LC_ALL=C.UTF-8 PGOPTIONS="-c client_min_messages=warning"
export BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_AR_ROOT="$AR" ORACLE_FILE="$FILE" \
  ORACLE_WORKDIR="$WORK" ORACLE_DB_PREFIX="orm_oracle_w$WORKER" ARCONN="$ADAPTER" ORACLE_ONLY="$PATTERN"
export ARCONFIG="$WORK/arconfig.yml"
erb "$HERE/config/arconfig.yml.erb" > "$ARCONFIG"
cd "$WORK"
# Rails' own sqlite3 test database is `test/fixtures/fixture_database.sqlite3` and a few tests name it by that relative
# path (MultipleFixtureConnectionsTest): here the arunit database is `$WORK/ar1.sqlite3`, so the path is a link to it.
mkdir -p "$WORK/test/fixtures"
ln -sf "$WORK/ar1.sqlite3" "$WORK/test/fixtures/fixture_database.sqlite3"
for seed in 1 2; do
  bundle exec ruby "$HERE/bin/fresh_db.rb" "$ADAPTER" || exit 1
  ORACLE_OUT="$WORK/run$seed.json" bundle exec ruby -I"$AR/test" "$HERE/bin/run_ar.rb" "$seed" > "$WORK/run$seed.log" 2>&1
  echo "$FILE seed=$seed :: $(grep -E '^[0-9]+ runs' "$WORK/run$seed.log" | tail -1)"
  [ "$seed" = 1 ] && sleep 2
done
ruby "$HERE/bin/merge_runs.rb" "$WORK/run1.json" "$WORK/run2.json" "$WORK/iso.json" && \
  ruby "$HERE/bin/replace_tests.rb" "$OUT" "$WORK/iso.json"

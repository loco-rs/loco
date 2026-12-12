#!/usr/bin/env bash
# Records one activerecord test file twice (seeds 1 and 2, fresh databases each
# time) and merges the runs into traces/<adapter>/<file>.json.
# Usage: bin/record_file.sh <sqlite3|postgresql|trilogy> <test/cases/...rb> [worker]
set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
ADAPTER="$1"; FILE="$2"; WORKER="${3:-0}"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AR="$RAILS_DIR/activerecord"
case "$ADAPTER" in sqlite3) TDIR=sqlite;; postgresql) TDIR=postgres;; trilogy) TDIR=mysql;; *) echo "bad adapter"; exit 2;; esac
[ "${ORACLE_REVERSE_UNORDERED:-}" = 1 ] && [ "$TDIR" = sqlite ] && TDIR=sqlite-rev
REL="${FILE#test/cases/}"
OUT="$HERE/traces/$TDIR/${REL%.rb}.json"
WORK="${ORACLE_WORK:-$HERE/scratch}/ar-$TDIR-w$WORKER"
mkdir -p "$WORK" "$(dirname "$OUT")"
export LANG=C.UTF-8 LC_ALL=C.UTF-8 PGOPTIONS="-c client_min_messages=warning"
export BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_AR_ROOT="$AR" ORACLE_FILE="$FILE" \
  ORACLE_WORKDIR="$WORK" ORACLE_DB_PREFIX="orm_oracle_w$WORKER" ARCONN="$ADAPTER"
export ARCONFIG="$WORK/arconfig.yml"
erb "$HERE/config/arconfig.yml.erb" > "$ARCONFIG"
cd "$WORK"
# Rails' own sqlite3 test database is `test/fixtures/fixture_database.sqlite3` and a few tests name it by that relative
# path (MultipleFixtureConnectionsTest): here the arunit database is `$WORK/ar1.sqlite3`, so the path is a link to it.
mkdir -p "$WORK/test/fixtures"
ln -sf "$WORK/ar1.sqlite3" "$WORK/test/fixtures/fixture_database.sqlite3"
# `dbconsole_test` expands a relative database name against the working directory and expects it against the
# activerecord directory (`Pathname(__dir__).join("../../../..")`): Rails runs its tests from there.
case "$FILE" in */dbconsole_test.rb) cd "$AR";; esac
TO="${ORACLE_TIMEOUT:-900}"
for seed in 1 2; do
  bundle exec ruby "$HERE/bin/fresh_db.rb" "$ADAPTER" || { echo "$FILE: fresh_db failed"; exit 1; }
  ORACLE_OUT="$WORK/run$seed.json" timeout "$TO" bundle exec ruby -I"$AR/test" "$HERE/bin/run_ar.rb" "$seed" > "$WORK/run$seed.log" 2>&1
  echo "$FILE seed=$seed exit=$? :: $(grep -E '^[0-9]+ runs' "$WORK/run$seed.log" | tail -1)"
  [ "$seed" = 1 ] && sleep 2
done
if [ -f "$WORK/run1.json" ]; then
  ruby "$HERE/bin/merge_runs.rb" "$WORK/run1.json" "$WORK/run2.json" "$OUT"
  rm -f "$WORK/run1.json" "$WORK/run2.json"
else
  echo "$FILE: NO TRACE (see $WORK/run1.log)"; cp "$WORK/run1.log" "$WORK/failed-$(echo "$REL" | tr / _).log"
fi

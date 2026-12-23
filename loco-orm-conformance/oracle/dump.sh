#!/usr/bin/env bash
# Regenerates oracle/schema/<adapter>.sql for the given adapters and, from
# SQLite, oracle/fixtures/*.json. Usage: RAILS_DIR=... ./dump.sh [sqlite3] [postgresql] [trilogy]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AR="$RAILS_DIR/activerecord"
WORK="${ORACLE_WORK:-$HERE/scratch}/dump"
mkdir -p "$WORK" "$HERE/schema"
. "$HERE/bin/clock.sh"
export LANG=C.UTF-8 LC_ALL=C.UTF-8 PGOPTIONS="-c client_min_messages=warning"
export BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_AR_ROOT="$AR" ORACLE_WORKDIR="$WORK" ORACLE_DB_PREFIX="orm_oracle_dump"
export ARCONFIG="$WORK/arconfig.yml"
erb "$HERE/config/arconfig.yml.erb" > "$ARCONFIG"
cd "$WORK"
[ $# -eq 0 ] && set -- sqlite3 postgresql trilogy
for adapter in "$@"; do
  case "$adapter" in sqlite3) n=sqlite;; postgresql) n=postgres;; trilogy) n=mysql;; esac
  bundle exec ruby "$HERE/bin/fresh_db.rb" "$adapter"
  if [ "$adapter" = sqlite3 ]; then
    rm -rf "$WORK/fx1" "$WORK/fx2"
    ARCONN=$adapter bundle exec ruby -I"$AR/test" "$HERE/bin/dump.rb" "$HERE/schema/$n.sql" "$WORK/fx1" > "$WORK/dump-$n.log" 2>&1
    # Loaded a second time under another date and time (bin/clock.sh): a column filled from the clock differs.
    bundle exec ruby "$HERE/bin/fresh_db.rb" "$adapter"
    ARCONN=$adapter oracle_shifted bundle exec ruby -I"$AR/test" "$HERE/bin/dump.rb" "$WORK/$n-2.sql" "$WORK/fx2" >> "$WORK/dump-$n.log" 2>&1
    rm -rf "$HERE/fixtures"
    ruby "$HERE/bin/merge_fixtures.rb" "$WORK/fx1" "$WORK/fx2" "$HERE/fixtures"
  else
    ARCONN=$adapter bundle exec ruby -I"$AR/test" "$HERE/bin/dump.rb" "$HERE/schema/$n.sql" > "$WORK/dump-$n.log" 2>&1
  fi
  grep -E '^(schema|fixtures):' "$WORK/dump-$n.log" || tail -5 "$WORK/dump-$n.log"
done

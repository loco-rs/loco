#!/usr/bin/env bash
# Shared by record_file.sh and record_isolated.sh: the two recording passes of one Rails test file.
#   oracle_setup <adapter> <file> <work dir> <worker>   environment, config and work directory
#   oracle_passes <out.json>                            records the file twice and merges the passes into <out.json>
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AR="$RAILS_DIR/activerecord"
. "$HERE/bin/clock.sh"

oracle_setup() {
  ADAPTER="$1"; FILE="$2"; WORK="$3"
  export LANG=C.UTF-8 LC_ALL=C.UTF-8 PGOPTIONS="-c client_min_messages=warning"
  export BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_AR_ROOT="$AR" ORACLE_FILE="$FILE" \
    ORACLE_WORKDIR="$WORK" ORACLE_DB_PREFIX="orm_oracle_w$4" ARCONN="$ADAPTER"
  mkdir -p "$WORK"
  WORK="$(cd "$WORK" && pwd)"
  export ORACLE_WORKDIR="$WORK" ARCONFIG="$WORK/arconfig.yml"
  if [ "$ADAPTER" = postgresql ]; then
    export ORM_PG_URL="${ORM_PG_URL:-postgres://orm:orm@localhost/orm_test}"
    # A few tests connect with a configuration of their own that names no user, host or port.
    eval "$(ruby -ruri -rshellwords -e 'u = URI(ENV["ORM_PG_URL"])
      { "PGHOST" => u.host, "PGPORT" => u.port, "PGUSER" => u.user, "PGPASSWORD" => u.password }.each do |k, v|
        puts "export #{k}=#{v.to_s.shellescape}" if v
      end')"
    oracle_shifted_pg || return 1
  fi
  erb "$HERE/config/arconfig.yml.erb" > "$ARCONFIG"
  # Rails' own sqlite3 test database is `test/fixtures/fixture_database.sqlite3` and a few tests name it by that relative
  # path (MultipleFixtureConnectionsTest): here the arunit database is `$WORK/ar1.sqlite3`, so the path is a link to it.
  mkdir -p "$WORK/test/fixtures"
  ln -sf "$WORK/ar1.sqlite3" "$WORK/test/fixtures/fixture_database.sqlite3"
}

oracle_run() { # <seed>
  local try code
  # Under libfaketime the Ruby process now and then crashes (killed by a signal, no trace written). That says nothing
  # about Rails, so the pass is started again; a pass that ends by itself is never repeated.
  for try in 1 2 3 4; do
    bundle exec ruby "$HERE/bin/fresh_db.rb" "$ADAPTER" || { echo "$FILE: fresh_db failed"; return 1; }
    ORACLE_OUT="$WORK/run$1.json" timeout "${ORACLE_TIMEOUT:-900}" \
      bundle exec ruby -I"$AR/test" "$HERE/bin/run_ar.rb" "$1" > "$WORK/run$1.log" 2>&1
    code=$?
    [ "$code" -ge 128 ] || break
    cp "$WORK/run$1.log" "$WORK/run$1.crash$try.log"
  done
  echo "$FILE seed=$1 exit=$code tries=$try :: $(grep -E '^[0-9]+ runs' "$WORK/run$1.log" | tail -1)"
}

oracle_passes() ( # <out.json>, in a subshell: the second pass changes the environment
  rm -f "$WORK/run1.json" "$WORK/run2.json"
  # `dbconsole_test` expands a relative database name against the working directory and expects it against the
  # activerecord directory (`Pathname(__dir__).join("../../../..")`): Rails runs its tests from there.
  case "$FILE" in */dbconsole_test.rb) cd "$AR";; *) cd "$WORK";; esac
  oracle_run 1 || exit 1
  # The second pass: another seed, another date and time of day (bin/clock.sh), for the database server too.
  if [ "$ADAPTER" = postgresql ]; then
    export PGPORT="$ORACLE_SHIFTED_PGPORT" ORM_PG_URL="$ORACLE_SHIFTED_PG_URL"
  fi
  lib="$(oracle_faketime_lib)" || exit 1
  export LD_PRELOAD="$lib" FAKETIME="$ORACLE_CLOCK_SHIFT" FAKETIME_DONT_FAKE_MONOTONIC=1 DONT_FAKE_MONOTONIC=1
  oracle_run 2 || exit 1
  unset LD_PRELOAD
  for seed in 1 2; do
    [ -f "$WORK/run$seed.json" ] || { echo "$FILE: NO TRACE (see $WORK/run$seed.log)"; exit 1; }
  done
  ruby "$HERE/bin/merge_runs.rb" "$WORK/run1.json" "$WORK/run2.json" "$1"
)

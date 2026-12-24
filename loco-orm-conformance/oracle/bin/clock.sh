#!/usr/bin/env bash
# The clock of the second recording pass; sourced by record_file.sh, record_isolated.sh and ../record_arel.sh.
#
# Every file is recorded twice and what differs between the passes is marked volatile. The second pass runs
# under another year, month, weekday, day and time of day, so a value read from the clock differs even when it
# holds only the date, while a date written in a test is the same in both passes and stays compared.
#
#   oracle_shifted CMD...       runs CMD with the shifted clock (Ruby, SQLite and any child process)
#   oracle_shifted_pg           starts a PostgreSQL server with the shifted clock, a twin of the one the first
#                               pass uses (same version, locale and preloaded libraries), once per machine, and
#                               sets ORACLE_SHIFTED_PGPORT / ORACLE_SHIFTED_PG_URL to reach it
#   oracle_shifted_pg_stop      stops it
#
# The server's files are at $ORACLE_SHIFTED_PGROOT-<user>-<major>-<port>, by default under $TMPDIR or /tmp.
#
# Needs libfaketime (Debian/Ubuntu: apt-get install faketime), a C compiler and the server's own binaries, looked up as
# $ORACLE_PG_PREFIX/<major>/bin, then /usr/lib/postgresql/<major>/bin, then in `pg_config --bindir`.

# 565 days, 7 hours, 13 minutes and 17 seconds, in seconds: always another year, another half of the year (so
# another daylight-saving offset) and another weekday.
ORACLE_CLOCK_SHIFT="${ORACLE_CLOCK_SHIFT:-+48841997}"

oracle_faketime_lib() {
  local f
  for f in "${ORACLE_FAKETIME_LIB:-}" /usr/lib/*/faketime/libfaketimeMT.so.1 /usr/lib/faketime/libfaketimeMT.so.1; do
    [ -n "$f" ] && [ -f "$f" ] && { echo "$f"; return 0; }
  done
  echo "libfaketime not found: apt-get install faketime (or set ORACLE_FAKETIME_LIB)" >&2
  return 1
}

# Timeouts and sleeps read the monotonic clock, which is left alone.
oracle_shifted() {
  local lib
  lib="$(oracle_faketime_lib)" || return 1
  env LD_PRELOAD="$lib" FAKETIME="$ORACLE_CLOCK_SHIFT" FAKETIME_DONT_FAKE_MONOTONIC=1 DONT_FAKE_MONOTONIC=1 \
    FAKETIME_DONT_RESET=1 "$@"
}

oracle_as_pg_owner() {
  if [ "$(id -u)" = 0 ]; then runuser -u postgres -- "$@"; else "$@"; fi
}

oracle_shifted_pg() {
  local url="${ORM_PG_URL:-postgres://orm:orm@localhost/orm_test}" lib bin dir port major preload enc collate user pass
  lib="$(oracle_faketime_lib)" || return 1
  major="$(psql "$url" -XAtc 'SHOW server_version_num')" || return 1
  major=$((major / 10000))
  port=$(($(psql "$url" -XAtc 'SHOW port') + 1000))
  user="$(psql "$url" -XAtc 'SELECT current_user')"
  pass="$(ruby -ruri -e 'print URI(ARGV[0]).password' "$url")"
  for bin in ${ORACLE_PG_PREFIX:+"$ORACLE_PG_PREFIX/$major/bin"} "/usr/lib/postgresql/$major/bin" "$(pg_config --bindir 2>/dev/null)"; do
    [ -x "$bin/initdb" ] && "$bin/initdb" --version | grep -q " $major[.a-z]" && break
    bin=
  done
  [ -n "$bin" ] || { echo "no PostgreSQL $major server binaries: set ORACLE_PG_PREFIX" >&2; return 1; }
  # The user is in the name: the files of another user cannot be written or removed.
  dir="${ORACLE_SHIFTED_PGROOT:-${TMPDIR:-/tmp}/oracle-shifted-pg}-$(id -u)-$major-$port"
  ORACLE_SHIFTED_PGDIR="$dir"
  ORACLE_SHIFTED_PGBIN="$bin"
  export ORACLE_SHIFTED_PGPORT="$port"
  export ORACLE_SHIFTED_PG_URL="postgres://$user:$pass@localhost:$port/orm_test"
  # Workers start together: one of them creates the server, the others wait for it.
  { exec 9>"$dir.lock"; } 2>/dev/null && flock 9 || { echo "cannot write $dir.lock: set ORACLE_SHIFTED_PGROOT" >&2; return 1; }
  if ! psql "$ORACLE_SHIFTED_PG_URL" -XAtc 'SELECT 1' >/dev/null 2>&1; then
    oracle_as_pg_owner "$bin/pg_ctl" -D "$dir" -m immediate stop >/dev/null 2>&1
    rm -rf "$dir"
    # Run by root, the server belongs to postgres, who may not reach a directory of root's.
    oracle_as_pg_owner test -w "$(dirname "$dir")" 9>&- \
      || { echo "the owner of the PostgreSQL server cannot write to $(dirname "$dir"): set ORACLE_SHIFTED_PGROOT" >&2; return 1; }
    enc="$(psql "$url" -XAtc "SELECT pg_encoding_to_char(encoding) FROM pg_database WHERE datname = 'template0'")"
    collate="$(psql "$url" -XAtc "SELECT datcollate FROM pg_database WHERE datname = 'template0'")"
    preload="$(psql "$url" -XAtc 'SHOW shared_preload_libraries')"
    oracle_as_pg_owner "$bin/initdb" -U postgres -D "$dir" -E "$enc" --locale="$collate" --auth=trust -N >"$dir.log" 2>&1 || { cat "$dir.log" >&2; return 1; }
    # PGHOST and PGPORT: a foreign server that names no address is this server, as in the first pass.
    # The lock's descriptor is closed for the server, or the lock would be held as long as it runs.
    "${CC:-cc}" -shared -fPIC -O1 -o "$dir.epoll.so" "$HERE/lib/plain_epoll.c" && chmod 755 "$dir.epoll.so" || return 1
    oracle_as_pg_owner env LD_PRELOAD="$dir.epoll.so:$lib" FAKETIME="$ORACLE_CLOCK_SHIFT" FAKETIME_DONT_FAKE_MONOTONIC=1 \
      DONT_FAKE_MONOTONIC=1 PGHOST=localhost PGPORT="$port" "$bin/pg_ctl" -D "$dir" -w -t 60 -l "$dir/server.log" \
      -o "-p $port -k /tmp -c shared_preload_libraries='$preload' -c fsync=off" start 9>&- >>"$dir.log" 2>&1 \
      || { cat "$dir.log" "$dir/server.log" >&2; return 1; }
    # A server whose timers do not fire would leave every deadlock and timeout test waiting for ever.
    if oracle_as_pg_owner psql -U postgres -h /tmp -p "$port" -d postgres -Xq \
      -c "SET statement_timeout = 200" -c "SELECT pg_sleep(2)" 9>&- >/dev/null 2>&1; then
      echo "statement_timeout does not work on the shifted PostgreSQL server" >&2; return 1
    fi
    oracle_as_pg_owner psql -U postgres -h /tmp -p "$port" -d postgres -Xqc "CREATE ROLE \"$user\" LOGIN SUPERUSER PASSWORD '$pass'" -c "CREATE DATABASE orm_test OWNER \"$user\"" 9>&- || return 1
  fi
  exec 9>&-
}

oracle_shifted_pg_stop() {
  [ -n "${ORACLE_SHIFTED_PGDIR:-}" ] || return 0
  oracle_as_pg_owner "$ORACLE_SHIFTED_PGBIN/pg_ctl" -D "$ORACLE_SHIFTED_PGDIR" -m fast stop >/dev/null 2>&1
  rm -rf "$ORACLE_SHIFTED_PGDIR" "$ORACLE_SHIFTED_PGDIR.log" "$ORACLE_SHIFTED_PGDIR.lock" \
    "$ORACLE_SHIFTED_PGDIR.epoll.so"
}

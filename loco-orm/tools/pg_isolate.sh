#!/usr/bin/env bash
# pg_isolate.sh CMD...: run CMD against a private PostgreSQL database (D1421).
# Creates `orm_iso_<pid>_<rand>` on the server ORM_PG_URL points at, exports ORM_PG_URL (and
# DATABASE_URL, if it was equal to it) for that database, runs CMD, then drops the database.
# Two commands wrapped this way never share tables, so PG test binaries need no --test-threads=1
# and no fixed-name clean-up between runs.  Needs a role that may CREATE DATABASE.
set -u
base="${ORM_PG_URL:?ORM_PG_URL is not set}"
name="orm_iso_$$_${RANDOM}"
admin="${base%%\?*}"; query=""; [ "$admin" != "$base" ] && query="?${base#*\?}"
root="${admin%/*}"
psql "$root/postgres$query" -qAtc "CREATE DATABASE \"$name\"" >/dev/null || exit 70
export ORM_PG_URL="$root/$name$query"
[ "${DATABASE_URL:-}" = "$base" ] && export DATABASE_URL="$ORM_PG_URL"
"$@"; rc=$?
psql "$root/postgres$query" -qAtc "DROP DATABASE IF EXISTS \"$name\" WITH (FORCE)" >/dev/null 2>&1
exit $rc

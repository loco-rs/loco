#!/usr/bin/env bash
# PostgreSQL 18 + pg_hint_plan next to the PostgreSQL 16 server that scripts/orm/bootstrap.sh sets up,
# for the conformance rows that need PG 18 (adapters/postgresql optimizer_hints and virtual_column;
# D3770, D3771). Without it those rows report a skip. Debian/Ubuntu, run as root, safe to re-run.
#
# Afterwards: ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test
set -euo pipefail

PORT=5433

# 1. The PGDG apt repository (postgresql-common ships its key) and the packages.
if [ ! -f /etc/apt/sources.list.d/pgdg.list ]; then
  install -d /usr/share/postgresql-common/pgdg
  curl -fsSL -o /usr/share/postgresql-common/pgdg/apt.postgresql.org.asc \
    https://www.postgresql.org/media/keys/ACCC4CF8.asc
  . /etc/os-release
  echo "deb [signed-by=/usr/share/postgresql-common/pgdg/apt.postgresql.org.asc] https://apt.postgresql.org/pub/repos/apt ${VERSION_CODENAME}-pgdg main" \
    > /etc/apt/sources.list.d/pgdg.list
  apt-get update
fi
DEBIAN_FRONTEND=noninteractive apt-get install -y postgresql-18 postgresql-18-pg-hint-plan

# 2. Installing 18 upgrades the shared libraries; a running 16 cluster can then fail to load
#    plpgsql.so ("undefined symbol: heap_datum_update_type") until it is restarted.
if pg_lsclusters -h | awk '$1 == 16 && $2 == "main"' | grep -q .; then
  pg_ctlcluster 16 main restart
fi

# 3. A PG 18 cluster on its own port, trust auth, pg_hint_plan preloaded.
if ! pg_lsclusters -h | awk '$1 == 18 && $2 == "main"' | grep -q .; then
  pg_createcluster 18 main -p "$PORT" -- --auth=trust
fi
CONF=/etc/postgresql/18/main/postgresql.conf
grep -q "^shared_preload_libraries = 'pg_hint_plan'" "$CONF" \
  || echo "shared_preload_libraries = 'pg_hint_plan'" >> "$CONF"
pg_ctlcluster 18 main restart || pg_ctlcluster 18 main start

# 4. The same role and database the PG 16 server has, with the extension.
psql18() { su postgres -c "/usr/lib/postgresql/18/bin/psql -p $PORT -v ON_ERROR_STOP=1 $*"; }
psql18 "-tAc \"SELECT 1 FROM pg_roles WHERE rolname = 'orm'\"" | grep -q 1 \
  || psql18 "-c \"CREATE ROLE orm LOGIN SUPERUSER PASSWORD 'orm'\""
psql18 "-tAc \"SELECT 1 FROM pg_database WHERE datname = 'orm_test'\"" | grep -q 1 \
  || psql18 "-c \"CREATE DATABASE orm_test OWNER orm\""
psql18 "-d orm_test -c \"CREATE EXTENSION IF NOT EXISTS pg_hint_plan\""

# 5. Keep the client tools the suites run (pg_dump, pg_restore, pg_dumpall, psql) at 16:
#    installing 18 points the pg_wrapper at 18 for some of them.
for tool in pg_dump pg_restore pg_dumpall psql; do
  ln -sf "/usr/lib/postgresql/16/bin/$tool" "/usr/local/bin/$tool"
done

psql -h localhost -p "$PORT" -U orm -d orm_test -tAc \
  "SELECT version(), (SELECT extversion FROM pg_extension WHERE extname = 'pg_hint_plan')"

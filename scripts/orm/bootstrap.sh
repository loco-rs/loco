#!/usr/bin/env bash
# Idempotent environment setup for a fresh container (PLAN §7 resume protocol).
set -uo pipefail
L=/home/user/loco; S="$L/research/orm-eval/state/STATE.json"
mkdir -p ~/.cargo
grep -q orm-bootstrap ~/.cargo/config.toml 2>/dev/null || cat >> ~/.cargo/config.toml <<'CFG'
# orm-bootstrap
[build]
target-dir = "/home/user/loco/target"
[profile.dev]
debug = 0
[profile.test]
debug = 0
[target.x86_64-unknown-linux-gnu]
rustflags = ["-C", "link-arg=-fuse-ld=lld"]
CFG
rustup toolchain list | grep -q '^1.98' || rustup toolchain install 1.98 --profile minimal -c clippy,rustfmt
parked=$(python3 -I -c "import json;print(json.load(open('$S')).get('parked'))")
if [ "$parked" = "True" ]; then bash "$L/scripts/orm/park.sh" park; fi
# Postgres 16 local cluster
if command -v pg_ctlcluster >/dev/null; then
  pg_ctlcluster 16 main start 2>/dev/null || true
  su postgres -c "psql -tc \"select 1 from pg_roles where rolname='orm'\"" | grep -q 1 || su postgres -c "psql -c \"create role orm login superuser password 'orm'\"" >/dev/null
  su postgres -c "psql -tc \"select 1 from pg_database where datname='orm_test'\"" | grep -q 1 || su postgres -c "createdb -O orm orm_test"
  echo "ORM_PG_URL=postgres://orm:orm@localhost/orm_test"
fi
# libpq for the Ruby pg gem (oracle recording on Postgres)
[ -f /usr/include/postgresql/libpq-fe.h ] || { apt-get update -q >/dev/null 2>&1; apt-get install -y -q libpq-dev >/dev/null 2>&1; }
gem list pg | grep -q '^pg ' || gem install pg --no-document >/dev/null 2>&1
# MySQL 8.4 in Docker (live MySQL runs)
if command -v dockerd >/dev/null; then
  pgrep dockerd >/dev/null || { nohup dockerd >/tmp/dockerd.log 2>&1 & sleep 6; }
  docker start orm-mysql >/dev/null 2>&1 || docker run -d --name orm-mysql -e MYSQL_ROOT_PASSWORD=orm -e MYSQL_DATABASE=orm_test -p 3306:3306 mysql:8.4 >/dev/null 2>&1
  echo "ORM_MYSQL_URL=mysql://root:orm@127.0.0.1:3306/orm_test"
fi
bash "$L/scripts/orm/disk.sh"

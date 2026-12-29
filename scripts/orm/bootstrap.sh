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
rustup toolchain list | grep -q '^1\.100[.-]' || rustup toolchain install 1.100 --profile minimal -c clippy,rustfmt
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
# P2 (process review): what a container restart drops and units kept re-installing by hand.
# ActiveRecord side of the corpus apps / kpi12_apps (research/orm-eval/activerecord/Gemfile).
gem list -i activerecord -v 8.1.4.1 >/dev/null 2>&1 || gem install activerecord -v 8.1.4.1 --no-document >/dev/null 2>&1
# D3799: corpus_diff.py runs ruby with BUNDLE_GEMFILE=<that Gemfile> -rbundler/setup, so the lockfile's exact
# versions must be installed, not just activerecord itself (verify 148: 108 kpi12_apps fails as "ar: None").
AR_GEMFILE="$L/research/orm-eval/activerecord/Gemfile"
BUNDLE_GEMFILE="$AR_GEMFILE" bundle check >/dev/null 2>&1 || BUNDLE_GEMFILE="$AR_GEMFILE" bundle install --quiet >/dev/null 2>&1
# KPI 5 (mutants.sh) needs cargo-mutants (verify 148: V5 mutants failed as "cargo-mutants is not installed").
command -v cargo-mutants >/dev/null 2>&1 || cargo install cargo-mutants --locked >/dev/null 2>&1
gem list -i sqlite3 >/dev/null 2>&1 || gem install sqlite3 --no-document >/dev/null 2>&1
# corpus_diff.py --pg needs psycopg (D646).
python3 -c 'import psycopg' 2>/dev/null || pip install -q --break-system-packages "psycopg[binary]" >/dev/null 2>&1 \
  || pip install -q "psycopg[binary]" >/dev/null 2>&1
# Report, so a missing piece is visible at start instead of as "ar: None" an hour into a verify.
for chk in "pg_isready -q -d postgres://orm:orm@localhost/orm_test" \
           "ruby -e 'require \"active_record\"; require \"pg\"; require \"sqlite3\"'" \
           "env BUNDLE_GEMFILE=$AR_GEMFILE ruby -rbundler/setup -e 'require \"active_record\"'" \
           "cargo mutants --version" \
           "python3 -c 'import psycopg'"; do
  sh -c "$chk" >/dev/null 2>&1 && echo "bootstrap ok:   $chk" || echo "bootstrap FAIL: $chk"
done
bash "$L/scripts/orm/disk.sh"

# Rails oracle source (D113): manifest.py and guide_cov.py read $ORM_EXT/rails-8.1.4.1
ORM_EXT="${ORM_EXT:-/home/user/orm-ext}"
if [ ! -d "$ORM_EXT/rails-8.1.4.1/activerecord" ]; then
  mkdir -p "$ORM_EXT"
  git clone -q --depth 1 --branch v8.1.4.1 https://github.com/rails/rails "$ORM_EXT/rails-8.1.4.1"
fi

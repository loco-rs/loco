#!/usr/bin/env bash
# One command, one verdict: does this tree pass every gate CI would run, plus
# the ones CI cannot (semver against the last release, golden apps)?
#
#   scripts/gate.sh            # full gate — once per finished batch of work
#   scripts/gate.sh check      # one `cargo check` of everything incl. tests
#   scripts/gate.sh quick      # fmt + clippy + loco-rs lib tests
#   scripts/gate.sh <stage>... # just those stages, e.g. `scripts/gate.sh clippy docs`
#   scripts/gate.sh --list     # stage names
#
# Logs land in $GATE_LOG_DIR (default target/gate/<timestamp>/), one per stage;
# the summary names the log of every failing stage. Exit code is 0 only if
# every stage that ran passed. Within a stage every command runs, also after
# one failed; the end of its log lists the commands that did.
#
# A test that skips itself (no database, a missing PostgreSQL extension, another
# rustc) fails its stage: a skipped test has shown nothing.
#
# Services: starts redis-server when none is running. PostgreSQL 16 is taken
# from ORM_PG_URL (default postgres://orm:orm@localhost:5432/orm_test); when
# nothing listens there and it is the default, a throwaway container is started.
# Its role must be a superuser: the tests create databases, roles and extensions.
#
# Env knobs:
#   ORM_PG_URL            the PostgreSQL server and database the tests use; the stages
#                         `tests` and `conformance` make their own next to it.
#   ORM_PG18_URL          a PostgreSQL 18 server with pg_hint_plan loaded, for the
#                         few ported Rails tests that exist only there.
#   GATE_WITHOUT_PG18     1 = accept that those are skipped.
#   ORM_PGBOUNCER_URL     PgBouncer in front of the same server, see need_pgbouncer.
#                         Without it one is started, when `pgbouncer` is installed.
#   GATE_WITHOUT_PGBOUNCER  1 = accept that its tests are skipped.
#   GATE_SEMVER_BASELINE  published 2.x version to compare loco-rs against; the
#                         semver stage compares nothing without it.
#   GATE_SEMVER_RELEASE   patch|minor|major, what may have changed since then
#                         (default: what the version in Cargo.toml allows).
#   GATE_SKIP             space-separated stages to skip, e.g. "starters semver".
#   GATE_KEEP_GOING=0     stop at the first failing stage (default: run all).
#   GATE_MIN_FREE_GB      refuse to start below this much free disk after
#                         pruning (default 8).
#
# Cost policy. Compiling Rust is the expensive part of every change, in CPU
# and in disk, so this script is meant to be run rarely and in bulk: write a
# whole item (or several), then gate once. Do not lint or test after each edit.
# To keep each run cheap it:
#   - builds everything — loco-rs, loco-new, every generated starter, golden
#     apps — into ONE target dir, so shared dependencies compile once;
#   - turns off incremental compilation (a gate run starts from a clean edit
#     set anyway; incremental state alone was 2.8 GB) and debug info;
#   - prunes incremental state and stale gate logs before starting, and
#     refuses to start when disk is too low rather than dying mid-build.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
LOG_DIR="${GATE_LOG_DIR:-$ROOT/target/gate/$STAMP}"
mkdir -p "$LOG_DIR"

# One target dir for everything, no incremental state, no debug info.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
export CARGO_INCREMENTAL=0
# CI pins its toolchain in loco-rs-ci.yml; lints differ between releases, so
# use the same one (rustup installs it on first use).
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-$(sed -n 's/^ *RUST_TOOLCHAIN: *"\{0,1\}\([0-9.]*\)"\{0,1\}$/\1/p' .github/workflows/loco-rs-ci.yml | head -1)}"
# CI runs without backtraces; capturing them also slows every error path.
export RUST_BACKTRACE=0
# Compile-error snapshot tests (tests/ui.rs): run them here, since CI does not.
export LOCO_UI_TESTS="${LOCO_UI_TESTS:-1}"
unset ORM_UI_SKIP ORM_UI_ONLY
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_PROFILE_TEST_DEBUG="${CARGO_PROFILE_TEST_DEBUG:-0}"
# A snapshot that differs fails its test and writes nothing into the tree.
export INSTA_UPDATE=no
SHARED_TARGET="$CARGO_TARGET_DIR"

# Every PostgreSQL half of the suites runs: the ORM's and the framework's own
# tests read ORM_PG_URL, the framework's storage, queue and cache tests create
# their databases on LOCO_TEST_POSTGRES_URL, the generator's use DATABASE_URL
# (set in its stage only).
DEFAULT_PG_URL="postgres://orm:orm@localhost:5432/orm_test"
export ORM_PG_URL="${ORM_PG_URL:-$DEFAULT_PG_URL}"
export LOCO_TEST_POSTGRES_URL="${LOCO_TEST_POSTGRES_URL:-${ORM_PG_URL%/*}}"
# A private redis-server per test instead of a container.
export LOCO_TEST_REDIS_SERVER="${LOCO_TEST_REDIS_SERVER:-1}"

# The crates nobody depends on and nobody publishes: the strict lints and the
# doc links are not for them, the default lints are (as in loco-rs-ci.yml).
UNPUBLISHED=(--exclude 'loco-orm-bench*' --exclude 'loco-orm-conformance*'
             --exclude loco-orm-corpus --exclude loco-orm-fault)
CLIPPY_FLAGS=(-D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms)

QUICK_STAGES=(fmt clippy lib-tests)
# Ordered so each stage reuses what the previous one compiled.
FULL_STAGES=(fmt tests conformance clippy docs hack loco-gen loco-new starters golden
             examples agent-skill docs-syntax snippets eval-refs semver deny)

# ---------------------------------------------------------------- services

need_redis() {
  if redis-cli ping >/dev/null 2>&1; then return 0; fi
  redis-server --daemonize yes --save '' --appendonly no >/dev/null
  for _ in $(seq 20); do redis-cli ping >/dev/null 2>&1 && return 0; sleep 0.5; done
  echo "redis did not start" >&2; return 1
}

need_postgres() {
  local hostport="${ORM_PG_URL#*@}"; hostport="${hostport%%/*}"
  local host="${hostport%%:*}" port=5432
  [[ "$hostport" == *:* ]] && port="${hostport##*:}"
  if ! pg_isready -h "$host" -p "$port" >/dev/null 2>&1; then
    if [ "$ORM_PG_URL" != "$DEFAULT_PG_URL" ]; then
      echo "no PostgreSQL answers at $host:$port (ORM_PG_URL)" >&2; return 1
    fi
    docker rm -f loco-gate-pg >/dev/null 2>&1
    docker run -d --name loco-gate-pg -p 5432:5432 \
      -e POSTGRES_DB=orm_test -e POSTGRES_USER=orm -e POSTGRES_PASSWORD=orm \
      postgres:16 >/dev/null || return 1
    for _ in $(seq 60); do pg_isready -h "$host" -p "$port" >/dev/null 2>&1 && break; sleep 1; done
  fi
  local super
  super=$(psql "$ORM_PG_URL" -XAtc "SELECT rolsuper FROM pg_roles WHERE rolname = current_user") || {
    echo "cannot log in with ORM_PG_URL; a server of your own needs:" >&2
    echo "  CREATE ROLE orm SUPERUSER LOGIN PASSWORD 'orm'; CREATE DATABASE orm_test OWNER orm;" >&2
    return 1
  }
  [ "$super" = t ] || { echo "the role in ORM_PG_URL is not a superuser" >&2; return 1; }
}

# PgBouncer with two databases: `orm_pooled` in transaction mode, and
# `orm_pooled_session`, which the tests find by the added `_session`.
need_pgbouncer() {
  [ -n "${ORM_PGBOUNCER_URL:-}" ] && return 0
  command -v pgbouncer >/dev/null 2>&1 || { echo "pgbouncer is not installed"; return 0; }
  local hostport="${ORM_PG_URL#*@}" login="${ORM_PG_URL#*://}" dir as=()
  hostport="${hostport%%/*}"; login="${login%%@*}"
  local host="${hostport%%:*}" port=5432 user="${login%%:*}"
  [[ "$hostport" == *:* ]] && port="${hostport##*:}"
  local database="host=$host port=$port user=$user password=${login#*:} dbname=orm_pooled"
  psql "$ORM_PG_URL" -Xqc "CREATE DATABASE orm_pooled" 2>/dev/null
  dir="$(mktemp -d)"; chmod 777 "$dir"
  cat > "$dir/pgbouncer.ini" <<INI
[databases]
orm_pooled = $database pool_mode=transaction
orm_pooled_session = $database pool_mode=session
[pgbouncer]
listen_addr = 127.0.0.1
listen_port = 6432
unix_socket_dir =
logfile = $dir/log
pidfile = $dir/pid
auth_type = any
default_pool_size = 3
max_prepared_statements = 200
ignore_startup_parameters = extra_float_digits,options
INI
  # It does not run as root.
  [ "$(id -u)" = 0 ] && as=(-u nobody)
  pgbouncer -q -d "${as[@]}" "$dir/pgbouncer.ini" || return 1
  sleep 1
  export ORM_PGBOUNCER_URL="postgres://$user@127.0.0.1:6432/orm_pooled?sslmode=disable"
}

# A database of its own for a stage: the tests leave hundreds of schemas behind,
# and those that dump every schema of a database then take minutes.
fresh_database() { # fresh_database <suffix>
  local base="${ORM_PG_URL%%\?*}" options=""
  [[ "$ORM_PG_URL" == *\?* ]] && options="?${ORM_PG_URL#*\?}"
  local name="${base##*/}_$1"
  psql "$ORM_PG_URL" -Xq -v ON_ERROR_STOP=1 \
    -c "DROP DATABASE IF EXISTS \"$name\" WITH (FORCE)" \
    -c "CREATE DATABASE \"$name\"" || return 1
  ORM_PG_URL="${base%/*}/$name$options"
}

need_tool() { # need_tool <binary> <crate> [extra cargo-install args]
  command -v "$1" >/dev/null 2>&1 && return 0
  echo "installing $2" >&2
  cargo install --locked "$2" "${@:3}" >/dev/null 2>&1 || cargo install "$2" "${@:3}"
}

prune_disk() {
  rm -rf "$CARGO_TARGET_DIR"/*/incremental
  # keep the 5 most recent gate log dirs
  ls -1dt "$ROOT"/target/gate/*/ 2>/dev/null | tail -n +6 | xargs -r rm -rf
  docker image prune -f >/dev/null 2>&1 || true
  # A fresh clone has no target directory, and `df` wants a path that exists.
  mkdir -p "$CARGO_TARGET_DIR" || return 1
  local free; free=$(df -Pk "$CARGO_TARGET_DIR" | awk 'NR == 2 { print int($4 / 1048576) }')
  if [ -z "$free" ]; then
    echo "cannot tell how much disk is free under $CARGO_TARGET_DIR" >&2
    return 1
  fi
  echo "disk: ${free}G free, target $(du -sh "$CARGO_TARGET_DIR" 2>/dev/null | cut -f1)"
  if [ "$free" -lt "${GATE_MIN_FREE_GB:-8}" ]; then
    echo "under ${GATE_MIN_FREE_GB:-8}G free after pruning; run 'cargo clean' or free space first" >&2
    return 1
  fi
}

# ---------------------------------------------------------------- stages
# Each stage is a function; its stdout+stderr go to $LOG_DIR/<stage>.log. Its
# commands go through `run`, which remembers a failure and goes on, so that the
# first one hides nothing behind it.

STAGE_FAILURES=()

run() {
  echo "+ $*"
  "$@" || STAGE_FAILURES+=("$*")
}

# run_in <dir> <command>...
run_in() {
  local dir="$1"; shift
  echo "+ (cd $dir) $*"
  (cd "$dir" && "$@") || STAGE_FAILURES+=("(cd $dir) $*")
}

# `cargo test` with every test binary run and what passing tests print kept in
# the log, where `skipped_tests` reads it.
# run_tests <dir> <cargo test args>... [-- <test binary args>...]
run_tests() {
  local dir="$1"; shift
  local cargo_args=() test_args=(--show-output)
  while [ $# -gt 0 ]; do
    if [ "$1" = -- ]; then shift; test_args+=("$@"); break; fi
    cargo_args+=("$1"); shift
  done
  run_in "$dir" cargo test --no-fail-fast "${cargo_args[@]}" -- "${test_args[@]}"
  echo "== end of these tests"
}

# What a test prints when it leaves something out.
SKIP_PATTERN='^(skip|skipped|skipping)( [A-Za-z]+( tests)?)?[:;]|_URL (is )?not set|(is |are )?skipped$|; skipped|: skipped|^oracle: .* skipped:'
# skipped_tests <log>: neither what other commands print nor the names of the
# tests that passed, which stand alone on a line, are looked at.
skipped_tests() {
  local allowed='^$'
  [ -n "${GATE_WITHOUT_PG18:-}" ] && allowed='needs the PostgreSQL 18 server'
  [ -n "${GATE_WITHOUT_PGBOUNCER:-}" ] && allowed="$allowed|ORM_PGBOUNCER_URL not set"
  awk '/^\+ \(cd .*\) cargo test /{on = 1} /^== end of these tests$/{on = 0} on' "$1" |
    grep -vE '^    [A-Za-z0-9_:]+$' | grep -E "$SKIP_PATTERN" | grep -vE "$allowed" | sort | uniq -c
}

stage_check() {
  run cargo check --workspace --all-features --all-targets
  run_in loco-new cargo check --all-features --all-targets
}

stage_fmt() {
  # loco-gen is a workspace member; loco-new is its own workspace.
  run cargo fmt --all -- --check
  run_in loco-new cargo fmt --all -- --check
}

stage_clippy() {
  # Same invocations as CI (loco-rs-ci.yml, loco-new.yml).
  run cargo clippy --workspace "${UNPUBLISHED[@]}" --all-features -- "${CLIPPY_FLAGS[@]}"
  run_in loco-new cargo clippy --all-features -- "${CLIPPY_FLAGS[@]}"
  # Every crate with its tests, examples and benches, under the default lints.
  run cargo clippy --workspace --all-targets --all-features -- -D warnings
}

stage_docs() {
  local -x RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links -D rustdoc::private_intra_doc_links -D rustdoc::invalid_html_tags -D rustdoc::bare_urls"
  run cargo doc --no-deps --all-features --workspace "${UNPUBLISHED[@]}"
  # With what a new app gets: a link to an item behind another feature is dead.
  run cargo doc --no-deps -p loco-rs -p loco-orm
  # Not a part of `cargo doc`: its pages would overwrite those of `loco-rs`.
  run cargo rustdoc -p loco-core --all-features
}

# The feature combinations an app can ask for, each free of warnings. A driver
# is a choice of its own, so loco-orm is built with every set of its options on
# each driver and on both; loco-rs with every pair of the features that change
# its code, and the sets apps use. The former names only switch on a new one.
FORMER_NAMES=db-sqlite,db-postgres,with-db,orm,multi-tenancy,worker,cache_inmem,compression,macros,generators,auth_session,auth_session_encrypted,auth_oauth,worker_redis,cache_redis,redis_tls,storage_aws_s3,storage_azure,storage_gcp,all_storage,embedded_assets,testing-core
# These add code and take none away, so they have no pair of interest.
ALONE=http2,compression-full,testing-html,storage-azure,storage-gcs,storage_opendal
RS_COMBINATIONS=(
  console,sqlite
  console,postgres
  auth,mailer,cli
  auth,cli,mailer,redis
  postgres,auth,mailer
  auth,cli,mailer,redis,postgres
  sqlite,postgres,auth,mailer,oauth,redis,notifications,testing
)

stage_hack() {
  local features
  run need_tool cargo-hack cargo-hack
  # One at a time: the names the pairs below leave out. `console` needs a driver
  # and says so.
  run cargo hack clippy -p loco-rs --lib --each-feature --keep-going \
    --include-features "$ALONE" -- -D warnings
  # A former name has no code of its own, so one build with all of them will do.
  run cargo clippy -p loco-rs --lib --no-default-features --features "$FORMER_NAMES" -- -D warnings
  run cargo hack clippy -p loco-rs --lib --feature-powerset --depth 2 --keep-going \
    --exclude-features "default,console,$ALONE,$FORMER_NAMES" -- -D warnings
  for features in "${RS_COMBINATIONS[@]}"; do
    run cargo clippy -p loco-rs --lib --no-default-features --features "$features" -- -D warnings
  done
  # Some of the command line is compiled in development only: what an app without
  # a database, and one with, gets in a release build.
  for features in cli "$NO_DATABASE" "$NOT_EMBEDDED"; do
    run cargo check --release -p loco-rs --lib --no-default-features --features "$features"
  done
  run cargo hack clippy -p loco-orm --lib --feature-powerset --depth 3 --keep-going \
    --at-least-one-of sqlite,postgres --exclude-features default -- -D warnings
  # The tests too, with one database, and without the command line: the library
  # alone does not show a test or a helper that needs both, or needs `cli`.
  for features in sqlite postgres; do
    run cargo clippy -p loco-orm --tests --no-default-features --features "$features" -- -D warnings
    run cargo clippy -p loco-core -p loco-rs --tests --no-default-features \
      --features "loco-rs/$features,loco-rs/auth,loco-rs/mailer,loco-rs/cli,loco-rs/testing" -- -D warnings
    run cargo clippy -p loco-core -p loco-rs --tests --no-default-features \
      --features "loco-rs/$features,loco-rs/auth,loco-rs/mailer,loco-rs/testing" -- -D warnings
  done
  run cargo hack clippy -p loco-gen -p loco-orm-macros --each-feature --keep-going -- -D warnings
}

stage_lib-tests() {
  run need_redis; run need_postgres; run need_pgbouncer
  run_tests . -p loco-core -p loco-rs --lib --all-features
}

# The framework once more without `embedded-assets` (its on-disk view engine and static
# files) or Redis, and without a database: each compiles tests `--all-features` leaves out.
NOT_EMBEDDED=auth,cli,sqlite,postgres,compression-full,testing,testing-html,storage-s3,storage-azure,storage-gcs,redis
NO_DATABASE=auth,cli,compression-full,testing,redis

# The ported Rails tests, a stage of their own: they take one dialect per run,
# where every other test opens both in one.
CONFORMANCE=(loco-orm-conformance loco-orm-conformance-core)

stage_tests() {
  run need_redis; run need_postgres; run need_pgbouncer; run fresh_database gate_tests
  run_tests . --all-features --workspace --exclude loco-gen --exclude loco "${CONFORMANCE[@]/#/--exclude=}"
  run_tests . -p loco-core -p loco-rs --lib --features serde_json/arbitrary_precision bgworker::tests
  run_tests . -p loco-core -p loco-rs --lib --tests --no-default-features --features "${NOT_EMBEDDED%,redis}"
  run_tests . -p loco-core -p loco-rs --lib --no-default-features --features "$NO_DATABASE"
}

stage_conformance() {
  run need_postgres; run need_pgbouncer; run fresh_database gate_conformance
  ORM_DIALECT=sqlite run_tests . --all-features "${CONFORMANCE[@]/#/--package=}" -- --test-threads 1
  # The compile-error snapshots are the same for both dialects.
  ORM_UI_SKIP=1 ORM_DIALECT=postgres \
    run_tests . --all-features "${CONFORMANCE[@]/#/--package=}" -- --test-threads 1
}

# The `loco` a stage calls is this checkout's, not one the machine has.
install_loco() {
  cargo install --path loco-new --root "$CARGO_TARGET_DIR/gate-bin" --force --quiet
}

stage_loco-gen() {
  run need_postgres
  run install_loco
  PATH="$CARGO_TARGET_DIR/gate-bin/bin:$PATH" LOCO_DEV_MODE_PATH="$ROOT" DATABASE_URL="$ORM_PG_URL" \
    run_tests loco-gen --all-features
}

# Unit/snapshot tests of the generator only; the build-every-starter matrix is
# its own stage so a quick re-run can skip it.
stage_loco-new() {
  run need_redis
  run_tests loco-new --all-features -- --skip test_starter_combinations \
    --skip test_embedded_assets_serverside_builds
}

# `loco new` every supported starter combination, then clippy + test + boot
# each generated app against this checkout (LOCO_DEV_MODE_PATH).
stage_starters() {
  run need_redis; run need_postgres
  LOCO_DEV_MODE_PATH="$ROOT" CARGO_TARGET_DIR="$SHARED_TARGET" \
    run_tests loco-new --all-features -- --test-threads 1 \
    test_starter_combinations test_embedded_assets_serverside_builds
}

# The tests of the apps under a directory, each its own workspace, with the
# stack an app's test threads get: `.cargo/config.toml` raises it for this
# repository, which would hide a stack overflow.
app_tests() {
  local app found=0
  for app in "$1"/*/; do
    [ -f "$app/Cargo.toml" ] || continue
    found=1
    if [ -f "$app/frontend/package.json" ]; then
      # Its static files must exist for the app to boot.
      run_in "$app/frontend" pnpm install --frozen-lockfile
      run_in "$app/frontend" pnpm run build
    fi
    RUST_MIN_STACK=2097152 CARGO_TARGET_DIR="$SHARED_TARGET" run_tests "$app"
  done
  [ "$found" = 1 ] || { echo "no app under $1"; STAGE_FAILURES+=("find an app under $1"); }
}

# Golden apps: apps generated by an earlier `loco new` and frozen. Each must
# still build and pass its own tests against this checkout.
stage_golden() {
  run need_redis
  app_tests tests/golden
}

stage_examples() {
  run need_redis
  app_tests examples
}

stage_agent-skill() { run cargo run -q -p xtask -- agent-skill --check; }
stage_docs-syntax() { run cargo run -q -p xtask -- docs-syntax; }
# Every Rust block of the skill and of the website's docs, compiled in a new app.
stage_snippets() {
  run cargo run -q -p xtask -- agent-skill-snippets
  run cargo run -q -p xtask -- docs-snippets
}
stage_eval-refs() {
  run install_loco
  PATH="$CARGO_TARGET_DIR/gate-bin/bin:$PATH" run cargo run -q -p xtask -- eval --check-references
}

stage_semver() {
  # A major version may change anything, so there is nothing to compare 2.x with
  # until a 2.x is published.
  if [ -z "${GATE_SEMVER_BASELINE:-}" ]; then
    echo "not compared: set GATE_SEMVER_BASELINE to a published 2.x version"
    return 0
  fi
  run need_tool cargo-semver-checks cargo-semver-checks
  # What the version in Cargo.toml allows is what may have changed since then.
  local args=(check-release -p loco-rs --all-features --baseline-version "$GATE_SEMVER_BASELINE")
  [ -n "${GATE_SEMVER_RELEASE:-}" ] && args+=(--release-type "$GATE_SEMVER_RELEASE")
  run cargo semver-checks "${args[@]}"
}

stage_deny() { run need_tool cargo-deny cargo-deny; run cargo deny check; }

# run_stage <name> <log>: the stage's verdict, with its reasons at the end of the log.
run_stage() {
  local log="$2" skipped
  STAGE_FAILURES=()
  "stage_$1" >"$log" 2>&1
  case "$1" in
    *tests|conformance|loco-gen|loco-new|starters|golden|examples)
      skipped="$(skipped_tests "$log")"
      [ -n "$skipped" ] && STAGE_FAILURES+=("tests that skipped themselves:"$'\n'"$skipped") ;;
  esac
  [ ${#STAGE_FAILURES[@]} = 0 ] && return 0
  { echo; echo "== failed in this stage:"; printf '%s\n' "${STAGE_FAILURES[@]}"; } >>"$log"
  return 1
}

# ---------------------------------------------------------------- driver

all_stages() { printf '%s\n' check lib-tests "${FULL_STAGES[@]}"; }

case "${1:-full}" in
  --list) all_stages; exit 0 ;;
  quick)  STAGES=("${QUICK_STAGES[@]}") ;;
  check)  STAGES=(check) ;;
  full)   STAGES=("${FULL_STAGES[@]}") ;;
  *)      STAGES=("$@")
          for s in "${STAGES[@]}"; do
            declare -F "stage_$s" >/dev/null || { echo "unknown stage: $s (see --list)" >&2; exit 2; }
          done ;;
esac

prune_disk || exit 3

declare -a RESULTS=()
FAILED=0
START_ALL=$SECONDS
for s in "${STAGES[@]}"; do
  if [[ " ${GATE_SKIP:-} " == *" $s "* ]]; then RESULTS+=("SKIP  $s"); continue; fi
  log="$LOG_DIR/$s.log"
  printf '%-12s ... ' "$s"
  t0=$SECONDS
  if ( run_stage "$s" "$log" ); then
    dt=$((SECONDS - t0)); printf 'ok   (%ss)\n' "$dt"; RESULTS+=("PASS  $s  ${dt}s")
  else
    dt=$((SECONDS - t0)); printf 'FAIL (%ss)  %s\n' "$dt" "$log"; RESULTS+=("FAIL  $s  ${dt}s  $log")
    FAILED=1
    [ "${GATE_KEEP_GOING:-1}" = 0 ] && break
  fi
done

{
  echo "gate $STAMP  rev $(git rev-parse --short HEAD 2>/dev/null)$(git diff --quiet 2>/dev/null || echo '+dirty')  $((SECONDS - START_ALL))s"
  printf '%s\n' "${RESULTS[@]}"
} | tee "$LOG_DIR/SUMMARY"

if [ $FAILED = 0 ]; then echo "GATE PASS${GATE_SKIP:+ (skipped by GATE_SKIP: $GATE_SKIP)}"; else echo "GATE FAIL"; fi
exit $FAILED

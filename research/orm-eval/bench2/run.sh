#!/usr/bin/env bash
# bench2/run.sh - one command to rebuild and rerun the whole ORM comparison, serially.
#
#   bash research/orm-eval/bench2/run.sh            # build everything, then run everything
#   bash research/orm-eval/bench2/run.sh build      # only build
#   bash research/orm-eval/bench2/run.sh run        # only run (binaries must exist)
#   STACKS="loco-orm sqlx-raw" PASSES=1 bash .../run.sh run    # a subset (smoke test)
#
# What it does (see RESULTS.md "Method" for the why):
#   * builds every Rust stack in release, each in its own CARGO_TARGET_DIR (never two cargo builds at once);
#   * runs serially: PASSES passes x {pinned (taskset -c 0), unpinned} x {sqlite, postgres} x every stack,
#     then the concurrency scenario (b1 from N = 1, 8, 32 tasks/threads, postgres, unpinned);
#   * a fresh SQLite file / fresh PostgreSQL database for every single run;
#   * raw JSON -> bench2/results/<date>/<stack>.<backend>.<pin>.pass<N>.json (stderr next to it as .log).
# Nothing else may run on the machine during `run`: it refuses to start on a busy machine (BENCH_ALLOW_BUSY=1 overrides).
#
# Knobs (environment): see the block below.
set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EVAL="$(cd "$HERE/.." && pwd)"
REPO="$(cd "$EVAL/../.." && pwd)"

: "${TARGET_ROOT:=/home/user/orm-bench-target}"           # one cargo target dir per stack under here
: "${LARAVEL_DIR:=/home/user/ext/rust-framework}"         # clone of github.com/laravel/rust-framework
: "${LARAVEL_REPO:=https://github.com/laravel/rust-framework}"
: "${LARAVEL_COMMIT:=3693a2dc291f2c0508ca3209cac50f0087fa7f05}"
: "${RUST_TOOLCHAIN:=1.98}"                               # same toolchain as scripts/orm/cargo.sh
: "${LARAVEL_TOOLCHAIN:=1.99}"                            # laravel-rust declares rust-version 1.99
: "${RUBY_YJIT_BIN:=/home/user/ext/ruby-yjit/bin/ruby}"   # a Ruby built --enable-yjit (see RESULTS.md); skipped if absent
: "${PASSES:=2}"
: "${CONC_SECS:=5}"
: "${DATE:=$(date +%Y-%m-%d)}"
: "${OUT:=$HERE/results/$DATE}"
: "${PG_ADMIN_URL:=postgres://orm:orm@localhost/postgres}" # a superuser URL that may CREATE/DROP DATABASE
: "${PG_URL_PREFIX:=postgres://orm:orm@localhost}"
: "${WORK:=/home/user/orm-bench-work}"                    # scratch: sqlite files
: "${STACKS:=loco-orm laravel sqlx-raw sqlx-raw-nocheck sea-orm sea-orm-nocheck activerecord activerecord-yjit}"
: "${PINS:=pinned unpinned}"
: "${BACKENDS:=sqlite postgres}"

log() { echo "[bench2 $(date +%T)] $*" >&2; }

# ---------------------------------------------------------------- prerequisites
laravel_setup() {
  if [ ! -d "$LARAVEL_DIR/.git" ]; then
    log "cloning $LARAVEL_REPO -> $LARAVEL_DIR"
    git clone "$LARAVEL_REPO" "$LARAVEL_DIR" || return 1
  fi
  if [ "$(git -C "$LARAVEL_DIR" rev-parse HEAD)" != "$LARAVEL_COMMIT" ]; then
    git -C "$LARAVEL_DIR" checkout --detach "$LARAVEL_COMMIT" || return 1
  fi
  # laravel/Cargo.toml depends on the path `ext-rust-framework` (Cargo cannot expand env vars in a path)
  ln -sfn "$LARAVEL_DIR" "$EVAL/laravel/ext-rust-framework"
}

pg_ready() { pg_isready -q -h localhost 2>/dev/null; }
pg_setup() {
  if ! pg_ready; then
    log "PostgreSQL not up: running scripts/orm/bootstrap.sh"
    bash "$REPO/scripts/orm/bootstrap.sh" >&2 || return 1
  fi
  pg_ready
}

# ---------------------------------------------------------------- build
cargo_build() { # name dir toolchain [extra cargo args...]
  local name=$1 dir=$2 tc=$3; shift 3
  log "build $name (cargo +$tc, target dir $TARGET_ROOT/$name)"
  (cd "$dir" && CARGO_TARGET_DIR="$TARGET_ROOT/$name" cargo "+$tc" build --release "$@") >&2
}

build_all() {
  mkdir -p "$TARGET_ROOT"
  laravel_setup || { log "laravel setup failed"; return 1; }
  # strictly one after the other
  cargo_build loco-orm "$EVAL/loco-orm" "$RUST_TOOLCHAIN" --bin bench || return 1
  cargo_build sqlx-raw "$EVAL/sqlx-raw" "$RUST_TOOLCHAIN" --bin bench --bin bench_pg || return 1
  cargo_build sea-orm "$EVAL/sea-orm" "$RUST_TOOLCHAIN" --bin bench || return 1
  cargo_build laravel "$EVAL/laravel" "$LARAVEL_TOOLCHAIN" --bin bench || return 1
  (cd "$EVAL/activerecord" && ruby -e "require %q(active_record); require %q(pg); require %q(sqlite3)" >/dev/null 2>&1) || log "NOTE: Ruby gems missing; run scripts/orm/bootstrap.sh"
}

# ---------------------------------------------------------------- run
stack_base() { echo "${1%-nocheck}"; }

# command line for a stack/backend/mode; stdout = the JSON. Sets $CMD (array) and $CWD and extra env in $ENVV.
prepare() { # stack backend mode
  local s=$1 b=$2 m=$3
  CMD=(); CWD="$WORK"; ENVV=(BENCH_BACKEND="$b" BENCH_MODE="$m" BENCH_CONC_SECS="$CONC_SECS" BENCH_CONC="1,8,32")
  case "$s" in
    loco-orm)   CMD=("$TARGET_ROOT/loco-orm/release/bench") ;;
    laravel)    CMD=("$TARGET_ROOT/laravel/release/bench"); CWD="$EVAL/laravel" ;;
    sqlx-raw*)  if [ "$b" = postgres ]; then CMD=("$TARGET_ROOT/sqlx-raw/release/bench_pg"); else CMD=("$TARGET_ROOT/sqlx-raw/release/bench"); fi
                if [[ $s == *-nocheck ]]; then ENVV+=(BENCH_POOL_CHECK=off); fi ;;
    sea-orm*)   CMD=("$TARGET_ROOT/sea-orm/release/bench")
                if [[ $s == *-nocheck ]]; then ENVV+=(BENCH_POOL_CHECK=off); fi ;;
    activerecord)      CMD=(ruby bench.rb); CWD="$EVAL/activerecord"; ENVV+=(RUBY_YJIT_ENABLE=0) ;;
    activerecord-yjit) [ -x "$RUBY_YJIT_BIN" ] || return 1
                       CMD=("$RUBY_YJIT_BIN" --yjit bench.rb); CWD="$EVAL/activerecord"
                       ENVV+=(PATH="$(dirname "$RUBY_YJIT_BIN"):$PATH" GEM_HOME="${GEM_HOME_YJIT:-$(ruby -e 'puts Gem.default_dir')}" GEM_PATH="${GEM_HOME_YJIT:-$(ruby -e 'puts Gem.default_dir')}") ;;
    *) return 1 ;;
  esac
}

run_one() { # stack backend mode pin pass
  local s=$1 b=$2 m=$3 pin=$4 pass=$5
  prepare "$s" "$b" "$m" || { log "skip $s ($b/$m): not available"; return 0; }
  local tag="$s.$b.$pin.pass$pass"; [ "$m" = concurrent ] && tag="$s.$b.concurrent.pass$pass"
  local dbname="bench_${s//-/_}_${pin}_${m}_$pass"
  mkdir -p "$WORK"
  ENVV+=(BENCH_SQLITE="$WORK/$dbname.sqlite")
  if [ "$b" = postgres ]; then
    psql "$PG_ADMIN_URL" -qc "DROP DATABASE IF EXISTS $dbname" -c "CREATE DATABASE $dbname" >/dev/null 2>&1 || { log "cannot create db"; return 1; }
    ENVV+=(BENCH_PG_URL="$PG_URL_PREFIX/$dbname")
  fi
  local prefix=(); [ "$pin" = pinned ] && prefix=(taskset -c 0)
  log "run $tag (load $(cut -d' ' -f1 /proc/loadavg))"
  ( cd "$CWD" && env "${ENVV[@]}" "${prefix[@]}" "${CMD[@]}" ) > "$OUT/$tag.json" 2> "$OUT/$tag.log"
  local rc=$?
  [ $rc -ne 0 ] && log "  FAILED rc=$rc (see $tag.log)"
  rm -f "$WORK/$dbname.sqlite" "$WORK/$dbname.sqlite-wal" "$WORK/$dbname.sqlite-shm"
  [ "$b" = postgres ] && psql "$PG_ADMIN_URL" -qc "DROP DATABASE IF EXISTS $dbname" >/dev/null 2>&1
  return 0
}

busy_check() {
  [ "${BENCH_ALLOW_BUSY:-0}" = 1 ] && return 0
  # the load average decays slowly after our own previous run, so give it up to 3 min to settle
  local load others i
  for i in $(seq 1 36); do
    load=$(cut -d' ' -f1 /proc/loadavg)
    others=$(pgrep -x -a 'cargo|rustc|ruby|bench|bench_pg|ld|cc1|lld' | grep -v "$$" || true)
    [ -n "$others" ] && break
    awk "BEGIN{exit !($load > 0.5)}" || return 0
    sleep 5
  done
  log "machine is not idle (load1=$load). Other processes:"; echo "$others" >&2
  log "stop them (or set BENCH_ALLOW_BUSY=1 for a smoke test) and rerun."; return 1
}

write_meta() {
  {
    echo "date: $(date -u +%FT%TZ)"
    echo "host: $(uname -srm)"
    echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
    echo "cores: $(nproc)"
    echo "mem: $(awk '/MemTotal/{printf "%.1f GiB", $2/1048576}' /proc/meminfo)"
    echo "postgres: $(psql "$PG_ADMIN_URL" -Atc 'show server_version' 2>/dev/null)"
    echo "repo_commit: $(git -C "$REPO" rev-parse HEAD)"
    echo "laravel_commit: $(git -C "$LARAVEL_DIR" rev-parse HEAD 2>/dev/null)"
    echo "rustc_$RUST_TOOLCHAIN: $(rustc +$RUST_TOOLCHAIN -V)"
    echo "rustc_$LARAVEL_TOOLCHAIN: $(rustc +$LARAVEL_TOOLCHAIN -V)"
    echo "ruby: $(ruby -v)"
    [ -x "$RUBY_YJIT_BIN" ] && echo "ruby_yjit: $("$RUBY_YJIT_BIN" -v)"
    echo "activerecord: $(cd "$EVAL/activerecord" && ruby -e 'require "active_record"; puts ActiveRecord.version' 2>/dev/null)"
    echo "passes: $PASSES"; echo "conc_secs: $CONC_SECS"; echo "stacks: $STACKS"
    echo "--- Cargo.lock resolved versions"
    for d in loco-orm sqlx-raw sea-orm laravel; do
      [ -f "$EVAL/$d/Cargo.lock" ] && grep -A1 -E '^name = "(sqlx|sea-orm|loco-orm|laravel-rust|tokio)"$' "$EVAL/$d/Cargo.lock" | paste -sd' ' | sed "s/^/$d: /"
    done
  } > "$OUT/meta.txt"
}

run_all() {
  busy_check || return 1
  pg_setup || { log "PostgreSQL unavailable"; return 1; }
  mkdir -p "$OUT" "$WORK"; write_meta
  for pass in $(seq 1 "$PASSES"); do
    for pin in $PINS; do
      for b in $BACKENDS; do
        for s in $STACKS; do run_one "$s" "$b" serial "$pin" "$pass"; done
      done
    done
    # concurrency scenario: postgres only, unpinned (pinning to one core would defeat the point)
    case " $BACKENDS " in *" postgres "*) for s in $STACKS; do run_one "$s" postgres concurrent unpinned "$pass"; done ;; esac
  done
  log "done: $OUT"
  log "tables: python3 -I $HERE/aggregate.py $OUT > $OUT/tables.md"
}

case "${1:-all}" in
  build) build_all ;;
  run) run_all ;;
  all) build_all && run_all ;;
  *) echo "usage: $0 [build|run|all]" >&2; exit 2 ;;
esac

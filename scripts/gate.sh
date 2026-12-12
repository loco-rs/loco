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
# every stage that ran passed.
#
# Services: starts redis-server and a throwaway Postgres container when a
# stage needs them and nothing is already listening. Docker must be running.
#
# Env knobs:
#   GATE_SEMVER_BASELINE  crates.io version to compare loco-rs against (default:
#                         the version in Cargo.toml, i.e. "no API change since
#                         the last release"; set it to the last *published*
#                         version while a release is in progress).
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
# Compile-error snapshot tests (tests/ui.rs): run them here, since CI does not;
# they skip themselves when rustc differs from the pinned version.
export LOCO_UI_TESTS="${LOCO_UI_TESTS:-1}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
export CARGO_PROFILE_TEST_DEBUG="${CARGO_PROFILE_TEST_DEBUG:-0}"
SHARED_TARGET="$CARGO_TARGET_DIR"

PG_URL="postgres://postgres:postgres@localhost:5432/postgres_test"
CLIPPY_FLAGS=(-D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms)

QUICK_STAGES=(fmt clippy lib-tests)
# Ordered so each stage reuses what the previous one compiled.
FULL_STAGES=(fmt tests clippy docs hack loco-gen loco-new starters golden
             demo agent-skill docs-syntax eval-refs semver deny)

# ---------------------------------------------------------------- services

need_redis() {
  if redis-cli ping >/dev/null 2>&1; then return 0; fi
  redis-server --daemonize yes --save '' --appendonly no >/dev/null
  for _ in $(seq 20); do redis-cli ping >/dev/null 2>&1 && return 0; sleep 0.5; done
  echo "redis did not start" >&2; return 1
}

# testcontainers pulls these per test; Docker Hub rate-limits anonymous pulls
# (seen as 429s in the baseline), so pull once up front.
prepull_images() {
  local img
  for img in postgres:15 redis:7-alpine; do
    docker image inspect "$img" >/dev/null 2>&1 || docker pull -q "$img" >/dev/null 2>&1 || true
  done
}

need_postgres() {
  if pg_isready -h localhost -p 5432 >/dev/null 2>&1; then return 0; fi
  docker rm -f loco-gate-pg >/dev/null 2>&1
  docker run -d --name loco-gate-pg -p 5432:5432 \
    -e POSTGRES_DB=postgres_test -e POSTGRES_USER=postgres -e POSTGRES_PASSWORD=postgres \
    postgres:15 >/dev/null || return 1
  for _ in $(seq 60); do pg_isready -h localhost -p 5432 >/dev/null 2>&1 && return 0; sleep 1; done
  echo "postgres did not become ready" >&2; return 1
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
  local free; free=$(df -BG --output=avail "$CARGO_TARGET_DIR" | tail -1 | tr -dc 0-9)
  echo "disk: ${free}G free, target $(du -sh "$CARGO_TARGET_DIR" 2>/dev/null | cut -f1)"
  if [ "$free" -lt "${GATE_MIN_FREE_GB:-8}" ]; then
    echo "under ${GATE_MIN_FREE_GB:-8}G free after pruning; run 'cargo clean' or free space first" >&2
    return 1
  fi
}

# ---------------------------------------------------------------- stages

stage_check() {
  cargo check --workspace --all-features --tests --examples &&
  (cd loco-new && cargo check --all-features --tests)
}
# Each stage is a function; its stdout+stderr go to $LOG_DIR/<stage>.log.

stage_fmt() {
  # loco-gen is a workspace member; loco-new is its own workspace.
  cargo fmt --all -- --check &&
  (cd loco-new && cargo fmt --all -- --check)
}

stage_clippy() {
  # Same invocations as CI (loco-rs-ci.yml, loco-new.yml).
  cargo clippy --workspace --all-features -- "${CLIPPY_FLAGS[@]}" &&
  (cd loco-new && cargo clippy --all-features -- "${CLIPPY_FLAGS[@]}")
}

stage_docs() {
  RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links -D rustdoc::invalid_html_tags -D rustdoc::bare_urls" \
    cargo doc --no-deps --all-features --workspace
}

stage_hack() {
  need_tool cargo-hack cargo-hack &&
  cargo hack check --each-feature &&
  cargo check --lib --no-default-features --features auth_session,cache_redis
}

stage_lib-tests() {
  need_redis && cargo test -p loco-rs --lib --all-features
}

stage_tests() {
  need_redis &&
  cargo test --all-features --workspace --exclude loco-gen --exclude loco &&
  cargo test -p loco-rs --lib --features serde_json/arbitrary_precision bgworker::tests &&
  cargo test --lib --no-default-features \
    --features auth,cli,with-db,db-postgres,compression-full,generators,testing,all_storage,cache_inmem,cache_redis,worker,worker_redis
}

stage_loco-gen() {
  need_postgres && need_tool sea-orm-cli sea-orm-cli &&
  cargo install --path loco-new --quiet &&
  (cd loco-gen && LOCO_DEV_MODE_PATH="$ROOT" DATABASE_URL="$PG_URL" cargo test --all-features)
}

# Unit/snapshot tests of the generator only; the build-every-starter matrix is
# its own stage so a quick re-run can skip it.
stage_loco-new() {
  (cd loco-new && cargo test --all-features -- --skip test_starter_combinations \
    --skip test_embedded_assets_serverside_builds)
}

# `loco new` every supported starter combination, then clippy + test + boot
# each generated app against this checkout (LOCO_DEV_MODE_PATH).
stage_starters() {
  need_redis && need_postgres && need_tool sea-orm-cli sea-orm-cli &&
  (cd loco-new && LOCO_DEV_MODE_PATH="$ROOT" CARGO_TARGET_DIR="$SHARED_TARGET" \
    cargo test --all-features -- --test-threads 1 \
    test_starter_combinations test_embedded_assets_serverside_builds)
}

# Golden apps (plan item F3): apps generated from the last release and frozen.
# Each must still build and pass its own tests against this checkout.
stage_golden() {
  local dir="$ROOT/tests/golden" app ok=0
  [ -d "$dir" ] || { echo "no golden apps yet ($dir missing) — skipped"; return 0; }
  need_redis || return 1
  for app in "$dir"/*/; do
    [ -f "$app/Cargo.toml" ] || continue
    echo "== golden: $(basename "$app")"
    (cd "$app" && CARGO_TARGET_DIR="$SHARED_TARGET" cargo test) || ok=1
  done
  return $ok
}

stage_demo() {
  need_redis && cargo test --manifest-path examples/demo/Cargo.toml
}

stage_agent-skill() { cargo run -q -p xtask -- agent-skill --check; }
stage_docs-syntax() { cargo run -q -p xtask -- docs-syntax; }
stage_eval-refs()   { cargo run -q -p xtask -- eval --check-references; }

stage_semver() {
  need_tool cargo-semver-checks cargo-semver-checks || return 1
  local base="${GATE_SEMVER_BASELINE:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
  echo "comparing loco-rs against crates.io $base"
  # This branch builds the next minor release: additive API and deprecations
  # are expected; only breaking changes should fail. Override with
  # GATE_SEMVER_RELEASE=patch|major.
  cargo semver-checks check-release -p loco-rs --baseline-version "$base" --all-features \
    --release-type "${GATE_SEMVER_RELEASE:-minor}"
}

stage_deny() { need_tool cargo-deny cargo-deny && cargo deny check; }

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
prepull_images

declare -a RESULTS=()
FAILED=0
START_ALL=$SECONDS
for s in "${STAGES[@]}"; do
  if [[ " ${GATE_SKIP:-} " == *" $s "* ]]; then RESULTS+=("SKIP  $s"); continue; fi
  log="$LOG_DIR/$s.log"
  printf '%-12s ... ' "$s"
  t0=$SECONDS
  if ( set -o pipefail; "stage_$s" ) >"$log" 2>&1; then
    dt=$((SECONDS - t0)); printf 'ok   (%ss)\n' "$dt"; RESULTS+=("PASS  $s  ${dt}s")
  else
    dt=$((SECONDS - t0)); printf 'FAIL (%ss)  %s\n' "$dt" "$log"; RESULTS+=("FAIL  $s  ${dt}s  $log")
    FAILED=1
    [ "${GATE_KEEP_GOING:-1}" = 0 ] && break
  fi
done

{
  echo "gate $STAMP  rev $(git rev-parse --short HEAD)$(git diff --quiet || echo '+dirty')  $((SECONDS - START_ALL))s"
  printf '%s\n' "${RESULTS[@]}"
} | tee "$LOG_DIR/SUMMARY"

if [ $FAILED = 0 ]; then echo "GATE PASS"; else echo "GATE FAIL"; fi
exit $FAILED

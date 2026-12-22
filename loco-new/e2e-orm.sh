#!/usr/bin/env bash
# End-to-end check of the loco-orm starters.
#
# For each starter x database: `loco new`, scaffold a model with a references
# column plus models, a join table and a controller (via loco-gen's `generate` example), migrate, fmt, clippy, test.
# Cargo jobs run strictly one after another.
#
#   loco-new/e2e-orm.sh                   # every starter, sqlite + postgres
#   DBS=sqlite loco-new/e2e-orm.sh        # sqlite only
#   STARTERS="saas rest" loco-new/e2e-orm.sh
#
# Postgres runs need ORM_PG_URL, a server URL without a database name, e.g.
# postgres://postgres@localhost:5432 (or a unix-socket form psql accepts); a fresh
# database per app is created and passed as DATABASE_URL. Without it they are
# skipped and reported as SKIP.
set -u -o pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="${WORK:-$(mktemp -d)}"
DBS="${DBS:-sqlite postgres}"
STARTERS="${STARTERS:-saas saas-client rest advanced}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$WORK/target}"
export LOCO_DEV_MODE_PATH="$ROOT"

starter_flags() {
  case "$1" in
    saas)        echo "--bg async --assets serverside" ;;
    saas-client) echo "--bg async --assets clientside" ;;
    rest)        echo "--bg async --assets none" ;;
    advanced)    echo "--bg queue-$2 --assets serverside" ;; # queue backend follows the db
    *) echo "unknown starter $1" >&2; return 1 ;;
  esac
}

# The installer embeds the templates, so rebuild it first (own target dir).
(cd "$ROOT/loco-new" && CARGO_TARGET_DIR="$ROOT/loco-new/target" cargo build -q) || exit 1
LOCO_BIN="$ROOT/loco-new/target/debug/loco"

GEN=(cargo run -q --manifest-path "$ROOT/loco-gen/Cargo.toml" --features with-db --example generate --)

results=()
fail=0
for starter in $STARTERS; do
  for db in $DBS; do
    name="e2e_${starter//-/_}_${db}"
    if [ "$db" = postgres ] && [ -z "${ORM_PG_URL:-}" ]; then
      results+=("SKIP $name (ORM_PG_URL unset)"); continue
    fi
    flags=$(starter_flags "$starter" "$([ "$db" = postgres ] && echo postgres || echo sqlite)") || exit 1
    dir="$WORK/$name"
    rm -rf "$dir"
    step=new
    unset DATABASE_URL
    if [ "$db" = postgres ]; then
      psql "$ORM_PG_URL/postgres" -qc "DROP DATABASE IF EXISTS $name" -c "CREATE DATABASE $name" >/dev/null 2>&1 || { results+=("FAIL $name (cannot create database)"); fail=1; continue; }
      export DATABASE_URL="$ORM_PG_URL/$name"
    fi
    {
      "$LOCO_BIN" new -p "$WORK" -n "$name" --db "$db" $flags -a >/dev/null &&
      cd "$dir" && step=scaffold &&
      "${GEN[@]}" scaffold posts title:string! body:text published:bool status:enum:draft,published,archived! user:references --app-name "$name" >/dev/null &&
      step=generate-more &&
      "${GEN[@]}" model comments body:text! post:references 'author:references{to_table=users}' --app-name "$name" >/dev/null &&
      "${GEN[@]}" model tags name:string^ uses_count:int --app-name "$name" >/dev/null &&
      "${GEN[@]}" migration CreateJoinTablePostsAndTags --app-name "$name" >/dev/null &&
      "${GEN[@]}" controller reports index show create update delete publish --app-name "$name" >/dev/null &&
      "${GEN[@]}" job send_digest --app-name "$name" >/dev/null &&
      "${GEN[@]}" task prune_drafts --app-name "$name" >/dev/null &&
      step=migrate && cargo run -q -- db migrate >/dev/null &&
      step=fmt && cargo fmt --all --check &&
      step=clippy && cargo clippy -q --all-targets -- -D warnings 2>&1 | { ! grep -E "^error"; } &&
      step=test && cargo test -q
    } >"$WORK/$name.log" 2>&1
    rc=$?
    if [ $rc -eq 0 ]; then results+=("PASS $name"); else results+=("FAIL $name (step: $step, log: $WORK/$name.log)"); fail=1; fi
    cd "$ROOT"
  done
done

printf '%s\n' "${results[@]}"
exit $fail

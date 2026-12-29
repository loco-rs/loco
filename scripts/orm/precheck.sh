#!/usr/bin/env bash
# precheck.sh (D390) — a fast pre-check a unit runs BEFORE its full verify (a few minutes, not 35).
# It catches what otherwise fails only in the full verify: an unmerged or compile-broken base,
# reversed-select order dependence, stale equivalences, duplicate headings, a stale PostgreSQL.
#
#   ORM_PG_URL=postgres://... scripts/orm/precheck.sh
#
# Steps (each prints PASS/FAIL; the last line is `PRECHECK PASS` or `PRECHECK FAIL`, exit 0 / 1):
#   1 base merged   2 static checks   3 PostgreSQL healthy + a fresh orm_precheck database (ORM_PG_URL set)   4 cargo check --all-targets
#   5 targeted tests for the files changed vs the base: sqlite, sqlite with
#     ORM_REVERSE_UNORDERED_SELECTS=1, and Postgres when ORM_PG_URL is set. Never the whole suite.
# Logs: target/precheck/ (not target/unit-verify).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
CARGO="$HERE/cargo.sh"
BASE_BRANCH=claude/zen-cerf-rrf4oa
D="$L/target/precheck"
rm -rf "$D"; mkdir -p "$D"
cd "$L" || exit 2
export ORM_TEST_TIMEOUT_SECS="${ORM_TEST_TIMEOUT_SECS:-300}"
START=$SECONDS
FAILED=0
PG=0; [ -n "${ORM_PG_URL:-}" ] && PG=1

# step NAME CMD...: run CMD into $D/NAME.log, print PASS/FAIL (+ the log tail on failure).
step() {
  local name="$1"; shift
  if "$@" >"$D/$name.log" 2>&1; then echo "PASS  $name"; return 0; fi
  echo "FAIL  $name   (log: target/precheck/$name.log)"
  tail -n 15 "$D/$name.log" | sed 's/^/        /'
  FAILED=1; return 1
}
finish() {
  echo "precheck: $((SECONDS - START))s"
  if [ $FAILED -eq 0 ]; then echo "PRECHECK PASS"; exit 0; fi
  echo "PRECHECK FAIL"; exit 1
}

# ---- 1. the base is merged ---------------------------------------------------------------
base_merged() {
  git fetch -q origin "$BASE_BRANCH" || { echo "git fetch origin $BASE_BRANCH failed"; return 1; }
  git merge-base --is-ancestor FETCH_HEAD HEAD || { echo "merge the base first: git merge origin/$BASE_BRANCH"; return 1; }
}
step base_merged base_merged
BASE="$(git rev-parse -q --verify FETCH_HEAD 2>/dev/null || true)"
if [ -z "$BASE" ]; then echo "precheck: no base commit, cannot compute the changed files"; FAILED=1; finish; fi
# Files changed since the base (committed, staged or in the work tree), existing ones only.
CHANGED="$( { git diff --name-only --diff-filter=d "$BASE"...HEAD; git diff --name-only --diff-filter=d HEAD; git ls-files -o --exclude-standard; } | sort -u)"
echo "changed vs base: $(echo "$CHANGED" | grep -c .) files"

# ---- 2. static checks --------------------------------------------------------------------
no_markers() { ! git grep -nE '^(<<<<<<<|>>>>>>>)' -- . ':!*.snap'; }
dup_headings() {  # dup_headings FILE REGEX: print repeated headings, fail if any ("amendment" headings are exempt)
  local d; d="$(grep -E "$2" "$1" | grep -vi ' amendment' | sed -E "s/^($2).*/\\1/" | sort | uniq -d)"
  [ -z "$d" ] || { echo "duplicate headings in $1:"; echo "$d"; return 1; }
}
toml_parse() {
  python3 -I - <<'PY'
import glob, sys, tomllib
bad = 0
for f in ["loco-orm-conformance/manifest/sql-equivalences.toml", *sorted(glob.glob("loco-orm-conformance/manifest/sql-equivalences.d/*.toml"))]:
    try:
        tomllib.load(open(f, "rb"))
    except Exception as e:
        print(f"{f}: {e}"); bad = 1
sys.exit(bad)
PY
}
fmt_changed() {  # a changed .rs file must not be rustfmt-unclean unless its base version already was
  local ed f bad=0 rf=(rustup run 1.100 rustfmt --check --edition)
  ed="$(sed -n 's/^edition *= *"\([0-9]*\)".*/\1/p' Cargo.toml | head -1)"; ed="${ed:-2021}"
  # Each file goes through stdin, so rustfmt does not follow `mod` into other files (the tree
  # is not fmt-clean as a whole; verify.sh reports fmt without failing).
  while IFS= read -r f; do
    [ -f "$f" ] || continue
    "${rf[@]}" "$ed" <"$f" >/dev/null 2>&1 && continue
    if git cat-file -e "$BASE:$f" 2>/dev/null && ! git show "$BASE:$f" | "${rf[@]}" "$ed" >/dev/null 2>&1; then
      continue  # already unformatted in the base: not this unit's churn
    fi
    echo "not rustfmt-clean: $f   (rustup run 1.100 rustfmt --edition $ed $f)"; bad=1
  done < <(echo "$CHANGED" | grep '\.rs$')
  return $bad
}
step no_conflict_markers no_markers
step decisions_unique_headings dup_headings research/orm-eval/state/DECISIONS.md '^## D[0-9]+'
step querying_unique_headings dup_headings loco-orm/docs/guide/querying.md '^## [0-9]+\.'
step equivalences_parse toml_parse
step rustfmt_changed fmt_changed

# ---- 3. PostgreSQL ----------------------------------------------------------------------
pg_healthy() {
  pg_isready -q -d "$ORM_PG_URL" || { echo "pg_isready: not accepting connections"; return 1; }
  psql "$ORM_PG_URL" -tAc 'select 1' >/dev/null || { echo "psql select 1 failed"; return 1; }
}
# Steps 4-5 use their own database, recreated fresh each run: orm_test keeps tables, schemas and
# extensions from earlier runs (false failures) and the base verify uses it concurrently, so
# precheck never touches it unless `su postgres` is unavailable (then: a warning and orm_test).
fresh_db() {
  su postgres -c "dropdb --if-exists orm_precheck && createdb -O orm orm_precheck" || return 1
  export ORM_PG_URL="${ORM_PG_URL%/*}/orm_precheck"
  psql "$ORM_PG_URL" -tAc 'select 1' >/dev/null || { echo "psql orm_precheck failed"; return 1; }
  echo "using fresh database orm_precheck ($ORM_PG_URL)"
}
fresh_or_warn() {  # D391: the fallback is a FAIL unless ORM_PRECHECK_ALLOW_SHARED_DB=1
  if command -v su >/dev/null && fresh_db; then return 0; fi
  echo "WARNING: could not recreate orm_precheck (su postgres unavailable or failed)."
  echo "WARNING: falling back to $ORM_PG_URL; leftovers in it can cause false failures."
  echo "         Recreate it first: su postgres -c \"dropdb --if-exists orm_test && createdb -O orm orm_test\""
  [ "${ORM_PRECHECK_ALLOW_SHARED_DB:-0}" = 1 ] && return 0
  echo "         (set ORM_PRECHECK_ALLOW_SHARED_DB=1 to accept the shared database)"
  return 1
}
if [ $PG -eq 1 ]; then
  if ! step postgres_healthy pg_healthy; then echo "        restart: pg_ctlcluster 16 main restart"; fi
  step postgres_fresh_db fresh_or_warn
  [ -f "$D/postgres_fresh_db.log" ] && sed 's/^/        /' "$D/postgres_fresh_db.log" | grep -i "using\|warning\|ORM_PRECHECK"
else
  echo "SKIP  postgres_healthy (ORM_PG_URL not set; Postgres runs are skipped too)"
fi

# ---- 4. everything compiles together -----------------------------------------------------
CRATES=(loco-orm loco-orm-macros loco-orm-conformance loco-orm-conformance-core loco-orm-conformance-ar1 loco-orm-conformance-ar2 loco-orm-conformance-ar3 loco-orm-conformance-ar4)  # as verify.sh V1
step cargo_check "$CARGO" check --all-targets "${CRATES[@]/#/-p}"
if [ $FAILED -ne 0 ]; then echo "precheck: stopping before the tests (fix the failures above)"; finish; fi

# ---- 5. targeted tests ------------------------------------------------------------------
# Conformance: tests/<group>/*.rs -> target <group>; tests/<name>.rs -> <name>; tests/ui/* -> ui.
# loco-orm:    tests/<name>.rs -> <name>; tests/<dir>/** -> <dir> (tests/ui/* -> ui).
CONF_T=(); ORM_T=()
add() { local -n arr="$1"; local t="$2" x; for x in ${arr[@]+"${arr[@]}"}; do [ "$x" = "$t" ] && return; done; arr+=("$t"); }
while IFS= read -r f; do
  case "$f" in
    loco-orm-conformance/tests/*) t="${f#loco-orm-conformance/tests/}"; add CONF_T "${t%%/*}"; ;;
    loco-orm/tests/*)             t="${f#loco-orm/tests/}"; t="${t%%/*}"; add ORM_T "${t%.rs}" ;;
  esac
done <<<"$CHANGED"
# A changed equivalence or renderer re-checks the conformance targets of the changed test files
# on all three runs (always the case below); it never widens to the whole suite.
if echo "$CHANGED" | grep -qE '^loco-orm-conformance/manifest/sql-equivalences|^loco-orm/src/render' && [ ${#CONF_T[@]} -eq 0 ]; then
  echo "note: equivalences/render changed but no conformance test file changed; no conformance target to run"
fi
# the ui probes (trybuild) are compiled once, on the plain sqlite run
run_conf() {  # run_conf TARGET DIALECT VARIANT(sqlite|rev|"")
  local t="$1" d="$2" v="$3" name="conformance-$1-$2${3:+-$3}"
  local -a envs=(ORM_DIALECT="$d" ORM_UI_SKIP=1 ORACLE_REPORT="$D/$name.jsonl")
  [ "$v" = rev ] && envs+=(ORM_REVERSE_UNORDERED_SELECTS=1)
  [ "$t" = ui ] && envs=(ORM_DIALECT="$d" ORM_UI_SKIP="$([ "$d$v" = sqlite ] && echo "" || echo 1)")
  step "$name" env "${envs[@]}" "$CARGO" test -p loco-orm-conformance --all-features --test "$t" -- --test-threads=1
}
conformance_rev() { run_conf "$1" sqlite rev; }  # as verify.sh: ORM_REVERSE_UNORDERED_SELECTS=1 on sqlite
for t in ${CONF_T[@]+"${CONF_T[@]}"}; do
  run_conf "$t" sqlite ""
  conformance_rev "$t"
  [ $PG -eq 1 ] && run_conf "$t" postgres ""
done
for t in ${ORM_T[@]+"${ORM_T[@]}"}; do
  # sqlite: ORM_PG_URL unset (loco-orm's own tests switch to Postgres when it is set)
  step "loco-orm-$t-sqlite" env -u ORM_PG_URL "$CARGO" test -p loco-orm --test "$t"
  [ $PG -eq 1 ] && [ "$t" != ui ] && step "loco-orm-$t-postgres" env ORM_UI_SKIP=1 "$CARGO" test -p loco-orm --test "$t"
done
[ $((${#CONF_T[@]} + ${#ORM_T[@]})) -eq 0 ] && echo "SKIP  targeted tests (no test files changed vs the base)"
finish

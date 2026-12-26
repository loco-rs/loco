#!/usr/bin/env bash
# KPI 8 (D227): run every hand-written defect patch against the suite.
#
#   research/orm-eval/state/kpi8/run.sh [class ...]        # default: every patches/*.patch
#
# For each patch: apply it in a scratch git worktree with its own CARGO_TARGET_DIR, run
#   cargo test -p loco-orm --lib --test <every target but ui>  (SQLite; PostgreSQL tests skip without ORM_PG_URL)
#   ORM_DIALECT=sqlite cargo test -p loco-orm-conformance
# record caught (any test failed) or missed, then revert. A patch that does not compile is
# recorded as `invalid` and counts as neither (fix the patch). The main tree is untouched.
#
# A hang or a stage timeout counts as caught but is labelled "weak" in the result file.
# Env: KPI8_WT (worktree, default ~/kpi8-wt), KPI8_TARGET (default ~/kpi8-target),
#      KPI8_LOGS (default ~/kpi8-logs), KPI8_RESULT (default <here>/result-2.json),
#      KPI8_BASE (commit the worktree is reset to; default HEAD of the main tree),
#      KPI8_PG (set to also pass ORM_PG_URL=$KPI8_PG to the loco-orm run).
set -u
here="$(cd "$(dirname "$0")" && pwd)"
main="$(git -C "$here" rev-parse --show-toplevel)"
WT="${KPI8_WT:-$HOME/kpi8-wt}"
export CARGO_TARGET_DIR="${KPI8_TARGET:-$HOME/kpi8-target}"
export CARGO_BUILD_JOBS=1
LOGS="${KPI8_LOGS:-$HOME/kpi8-logs}"
RESULT="${KPI8_RESULT:-$here/result-2.json}"
BASE="${KPI8_BASE:-$(git -C "$main" rev-parse HEAD)}"
mkdir -p "$LOGS"

if [ ! -d "$WT" ]; then git -C "$main" worktree add --detach "$WT" "$BASE" >/dev/null || exit 1; fi
git -C "$WT" reset -q --hard && git -C "$WT" checkout -q --detach "$BASE" && git -C "$WT" reset -q --hard "$BASE" && git -C "$WT" clean -qfd -e target || exit 1

if [ $# -gt 0 ]; then classes=("$@"); else classes=($(ls "$here/${KPI8_PATCHES:-patches}" | sed 's/\.patch$//')); fi
rows="$LOGS/rows.jsonl"; touch "$rows"   # resumable: a class already recorded (not invalid) is skipped
# Debug info off: the link of ~120 test binaries is what makes a mutant slow.
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=${KPI8_INCR:-0}   # incremental off: the conformance crate compile was OOM-killed with it on

first_fail() { # log -> "<test target>::<first failing test>" (or a TIMEOUT / panic marker)
  local f
  f="$(grep -m1 -E '^TIMEOUT' "$1")"
  [ -z "$f" ] && f="$(awk '/^ *Running /{ t=$2; if (t=="unittests") t="lib"
        else { n=split(t,p,"/"); t=p[n]; if (t=="main.rs") t=p[n-1]; sub(/\.rs$/,"",t) } }
      /^test .* \.\.\. FAILED/{ sub(/^test /,""); sub(/ \.\.\. FAILED.*/,""); print t "::" $0; exit }' "$1")"
  [ -z "$f" ] && f="$(grep -m1 -E '^---- .* stdout ----' "$1" | sed -E 's/^---- (.*) stdout ----/\1/')"
  [ -z "$f" ] && f="$(grep -m1 -E 'panicked at|FAILED|failures:' "$1")"
  printf '%s' "$f"
}
suite() { # name, log, command... -> 0 pass, 1 test failure, 2 build failure
  local log="$1"; shift
  [ -n "${KPI8_FAST:-}" ] && [ -n "${DEADLINE:-}" ] && STAGE_TIMEOUT=$(( DEADLINE-SECONDS < 20 ? 20 : DEADLINE-SECONDS ))
  timeout "${STAGE_TIMEOUT:-${KPI8_TIMEOUT:-1500}}" "$@" >"$log" 2>&1
  local rc=$?
  if [ $rc -eq 124 ]; then   # a hang is a detection: the suite did not finish
    pkill -f "$CARGO_TARGET_DIR/debug/deps" 2>/dev/null
    hung="$(grep -E 'has been running for over' "$log" | head -1)"
    echo "TIMEOUT: ${hung:-stage timed out after ${STAGE_TIMEOUT:-${KPI8_TIMEOUT:-1500}}s}" >>"$log"
    # a timeout while still compiling (no test binary ever started) says nothing about the tests
    if ! grep -qE '^\s+Running |^test result' "$log"; then echo "INCONCLUSIVE: build did not finish" >>"$log"; return 3; fi
    return 1
  fi
  [ $rc -eq 0 ] && return 0
  if grep -qE 'error(\[E[0-9]+\])?: could not compile|^error(\[E[0-9]+\])?:' "$log" && ! grep -qE '^test result: FAILED|^test .* FAILED' "$log"; then return 2; fi
  return 1
}

# The `ui` trybuild test fails on the unmutated base in this environment (2 of 181 compile-fail
# cases, 208 s; the conformance crate's `ui` fails the same way, 284 s), so every mutant would count as caught by it; it is left out (and doc tests
# with it). Every other test target of loco-orm is run.
targets=(--lib)
for f in "$WT"/loco-orm/tests/*.rs; do n="$(basename "$f" .rs)"; [ "$n" = ui ] || [ "$n" = mu_features ] || [ "$n" = i1_features ] || targets+=(--test "$n"); done
for d in "$WT"/loco-orm/tests/*/main.rs; do [ -f "$d" ] && targets+=(--test "$(basename "$(dirname "$d")")"); done

cskip=(--skip associations_h3_gaps::associations__test_preload_can_group_separate_levels --skip associations_h3_gaps::associations__test_preload_with_instance_dependent_scope --skip associations_h3_gaps::associations__test_preload_with_through_instance_dependent_scope --skip associations_hb_gaps::associations__eager__test_including_associations_with_extensions_and_an_instance_dependent_scope_is_supported)
ctargets=(--lib)
for f in "$WT"/loco-orm-conformance/tests/*.rs; do n="$(basename "$f" .rs)"; [ "$n" = ui ] || ctargets+=(--test "$n"); done
for d in "$WT"/loco-orm-conformance/tests/*/main.rs; do ctargets+=(--test "$(basename "$(dirname "$d")")"); done

# Base control: the unpatched tree through the same stages, with each stage's duration. If it is
# not green apart from the excluded targets, every "caught" below is suspect.
if [ -n "${KPI8_FAST:-}" ] && ! grep -q '"class": "__base__"' "$rows"; then
  echo '{"class": "__base__", "status": "green", "caught": null, "first_failing_test": null, "stage": "", "stages": {"note": "last base verify used as control (KPI8_FAST)"}, "excluded": {}}' >>"$rows"
fi
if ! grep -q '"class": "__base__"' "$rows"; then
  git -C "$WT" reset -q --hard "$BASE"; git -C "$WT" clean -qfd -e target
  stage_json=""
  stage() { # name log timeout cmd...  (conformance gets ORM_DIALECT=sqlite from the caller)
    local name="$1" log="$2" to="$3"; shift 3
    local t0=$SECONDS rc
    ( cd "$WT"; [ "$name" = conformance ] && export ORM_DIALECT=sqlite; STAGE_TIMEOUT="$to" suite "$log" "$@" ); rc=$?
    stage_json="$stage_json${stage_json:+,}\"$name\":{\"seconds\":$((SECONDS-t0)),\"pass\":$([ $rc -eq 0 ] && echo true || echo false),\"exit\":$rc}"
    return $rc
  }
  ok=true
  stage lib "$LOGS/__base__.lib.log" 3000 cargo test -p loco-orm --lib || ok=false
  stage loco-orm "$LOGS/__base__.loco-orm.log" 3000 cargo test -p loco-orm "${targets[@]}" || ok=false
  stage conformance "$LOGS/__base__.conformance.log" 6000 cargo test -p loco-orm-conformance "${ctargets[@]}" -- "${cskip[@]}" || ok=false
  python3 - "$rows" "$ok" "{$stage_json}" <<'PY'
import json, sys
rows, ok, stages = sys.argv[1:4]
print(json.dumps({"class": "__base__", "status": "green" if ok == "true" else "red", "caught": None,
                  "first_failing_test": None, "stage": "", "stages": json.loads(stages),
                  "excluded": {"ui (loco-orm and loco-orm-conformance trybuild targets)":
                               "fail on the unmutated base in this environment (2 of 181 cases; compiler-output drift); doc tests are not run"}}),
      file=open(rows, "a"))
PY
fi

conf_for() { # patched file path -> conformance targets that cover that module (fast mode)
  case "$1" in
    *migrate/*|*render/ddl*) echo "migrations misc";;
    *write*|*validate*|*integration*) echo "persistence associations callbacks transactions validations";;
    *render/*|*query*|*expr*|*ast*) echo "querying arel associations";;
    *load*) echo "associations querying";;
    *) echo "persistence querying";;
  esac
}
for c in "${classes[@]}"; do
  if grep -q "\"class\": \"$c\", \"status\": \"\(caught\|missed\)\"" "$rows"; then continue; fi
  p="$here/${KPI8_PATCHES:-patches}/$c.patch"
  [ -f "$p" ] || { echo "no patch $c" >&2; continue; }
  git -C "$WT" apply "$p" || { echo "$c: does not apply" >&2; printf '{"class":"%s","status":"invalid","caught":null,"first_failing_test":"patch does not apply","stage":""}\n' "$c" >>"$rows"; continue; }
  status=missed; caught=false; ff=""; stage=""
  deadline=$((SECONDS+${KPI8_BUDGET:-900})); export DEADLINE=$deadline
  left() { local l=$((deadline-SECONDS)); [ $l -lt 20 ] && l=20; echo $l; }
  if [ -n "${KPI8_FAST:-}" ]; then
    cfiles="$(grep -m1 '^+++ ' "$p" | sed 's#^+++ b/##')"
    ctargets=(); for t in $(conf_for "$cfiles"); do ctargets+=(--test "$t"); done
  fi
  ( cd "$WT"; [ -n "${KPI8_FAST:-}" ] && export STAGE_TIMEOUT_FAST=1
    if [ -n "${KPI8_PG:-}" ]; then export ORM_PG_URL="$KPI8_PG"; fi
    # the unit tests of the crate first: one link, and the render layer's snapshots live there
    suite "$LOGS/$c.loco-orm.log" cargo test -p loco-orm --lib; rc=$?
    # then the targeted assertions of this unit alone (cargo runs targets in its own order, so a
    # defect that also hangs an older test is still caught by assertion), then everything else
    if [ $rc -eq 0 ]; then suite "$LOGS/$c.loco-orm.log" cargo test -p loco-orm --test mu_features; rc=$?; fi
    if [ $rc -eq 0 ] && [ -n "${KPI8_MAP:-}" ]; then
      # file->tests map: only the integration targets that mention the patched module
      # (its file stem, as a word), at most KPI8_MAP_MAX; the full suite is KPI8_FULLORM's job
      pf="$(grep -m1 '^+++ ' "$p" | sed 's#^+++ b/##')"; stem="$(basename "$pf" .rs)"
      mt=(); for t in $(grep -liw -- "$stem" tests/*.rs 2>/dev/null | head -"${KPI8_MAP_MAX:-12}"); do n="$(basename "$t" .rs)"; case "$n" in ui|mu_features|i1_features) ;; *) mt+=(--test "$n");; esac; done
      echo "map $pf -> ${mt[*]:-none}" >>"$LOGS/$c.loco-orm.log"
      if [ ${#mt[@]} -gt 0 ]; then suite "$LOGS/$c.loco-orm.log" cargo test -p loco-orm "${mt[@]}"; rc=$?; fi
    elif [ $rc -eq 0 ] && { [ -z "${KPI8_FAST:-}" ] || [ -n "${KPI8_FULLORM:-}" ]; }; then suite "$LOGS/$c.loco-orm.log" cargo test -p loco-orm "${targets[@]}"; rc=$?; fi
    echo $rc >"$LOGS/$c.rc1" )
  rc1="$(cat "$LOGS/$c.rc1" 2>/dev/null || echo 9)"
  if [ "$rc1" = 1 ]; then status=caught; caught=true; stage=loco-orm; ff="$(first_fail "$LOGS/$c.loco-orm.log")"
  elif [ "$rc1" = 2 ]; then status=invalid; stage=loco-orm; ff="$(grep -m1 -E '^error' "$LOGS/$c.loco-orm.log")"
  elif [ "$rc1" = 3 ]; then status=invalid; stage=loco-orm; ff="inconclusive: build did not finish"
  elif [ "$rc1" != 0 ]; then status=invalid; stage=loco-orm; ff="unexpected exit $rc1"
  elif [ -n "${KPI8_NOCONF:-}" ]; then :   # loco-orm-only mode: lib + mu_features decide
  else
    ( cd "$WT"; export ORM_DIALECT=sqlite STAGE_TIMEOUT="${KPI8_CONF_TIMEOUT:-3000}"; [ -n "${KPI8_FAST:-}" ] && unset STAGE_TIMEOUT; suite "$LOGS/$c.conformance.log" cargo test -p loco-orm-conformance "${ctargets[@]}" -- "${cskip[@]}"; echo $? >"$LOGS/$c.rc2" )
    rc2="$(cat "$LOGS/$c.rc2" 2>/dev/null || echo 9)"
    if [ "$rc2" = 1 ]; then status=caught; caught=true; stage=conformance; ff="$(first_fail "$LOGS/$c.conformance.log")"
    elif [ "$rc2" = 2 ]; then status=invalid; stage=conformance; ff="$(grep -m1 -E '^error' "$LOGS/$c.conformance.log")"
    elif [ "$rc2" = 3 ]; then status=invalid; stage=conformance; ff="inconclusive: conformance build did not finish in the budget"
    elif [ "$rc2" != 0 ]; then status=invalid; stage=conformance; ff="unexpected exit $rc2"; fi
  fi
  git -C "$WT" checkout -q -- . 
  python3 - "$c" "$status" "$caught" "$stage" "$ff" "$BASE" >>"$rows" <<'PY'
import json, sys
c, status, caught, stage, ff, base = sys.argv[1:7]
print(json.dumps({"class": c, "base": base, "status": status, "caught": {"true": True, "false": False}[caught] if status != "invalid" else None,
                  "first_failing_test": ff or None, "stage": stage}))
PY
  echo "$c: $status ${ff:+($ff)}" >&2
done

python3 - "$rows" "$RESULT" "$BASE" <<'PY'
import json, sys
rows, out, base = sys.argv[1:4]
res, base_row = {}, None
for line in open(rows):
    r = json.loads(line)
    if r["class"] == "__base__":
        base_row = {k: r[k] for k in ("status", "stages", "excluded")}
        continue
    ff = r["first_failing_test"] or ""
    res[r["class"]] = {"caught": r["caught"], "first_failing_test": r["first_failing_test"],
                       "stage": r["stage"], "status": r["status"], "measured_on": r.get("base", "ac49267")}
    if ff.startswith("TIMEOUT"):
        res[r["class"]]["weak"] = "caught by a hang or a stage timeout, not by an assertion"
classes = [v for k, v in res.items()]
valid = sum(1 for v in classes if v["status"] != "invalid")
caught = sum(1 for v in classes if v["status"] != "invalid" and v["caught"])
res["_base"] = base_row
res["_summary"] = {"base": base, "measured_on": sorted({v["measured_on"] for v in classes}), "classes": len(classes), "valid": valid, "caught": caught,
                   "rate": round(caught / valid, 4) if valid else None}
json.dump(res, open(out, "w"), indent=2, sort_keys=True)
print(json.dumps(res["_summary"]))
PY

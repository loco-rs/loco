#!/usr/bin/env bash
# verify.sh N — the verification tiers of PLAN §4.4 / §6, recorded in
# research/orm-eval/state/verify/N/. Every cargo call goes through cargo.sh.
# A tier runs only if every earlier tier passed. V5 is the gate tier.
#
#   V0  static: rustfmt --check, layers.py, oracle_lint.py, manifest.py lint,
#       banned.sh, guide_cov.py (reported only), sha256sum -c oracle/TRACES.sha256
#   V1  cargo check (json) of the three crates -> check.json, bucket.py
#   V2  clippy (CI flags; runtime crates also deny panic/unwrap/expect/todo/unimplemented)
#   V3  cargo test --all-targets (proofs, brief, ui) for loco-orm and -macros; conformance on sqlite and sqlite-rev,
#       then ORACLE_PERTURB=1 -> perturb.txt
#   V4  the same tests with ORM_PG_URL set, plus conformance on Postgres
#   V5  guide_cov.py check, mutants.sh, api_scan, 3x repeat, loco-rs suites,
#       eval.sh, and round.sh when STATE.json says maturity is M3
# Afterwards: features.py -> features.json, summary.json {tiers, repeat_identical, mutation}.
#
#   verify.sh unit [--through V4]  a unit's check before handing back: not recorded, output in
#                                  target/unit-verify/ of the checkout the script lives in
#   verify.sh N [--through V3]     stop after the named tier (default V5)
#   verify.sh N --strict           rustfmt and clippy fail their tier. Without it (the default
#                                  until hardening, D94) rustfmt is reported in fmt.log
#                                  without failing V0, and clippy (V2) is skipped.
#   verify.sh --help
#
# Conformance runs also write ORACLE_REPORT jsonl (oracle-conformance-*.jsonl,
# oracle-perturb.jsonl), which kpi.py reads to keep skip-only tests out of the passes.
# UNVERIFIED (not run when written): the rustdoc-json invocation, and
# the output formats of mutants.sh / eval.sh / round.sh, which do not exist yet.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
E="$L/research/orm-eval"
CARGO="$HERE/cargo.sh"
PY="python3 -I"

case "${1:-}" in ''|-h|--help) sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;; esac
N="$1"; shift
THROUGH=V5
STRICT=0
while [ $# -gt 0 ]; do
  case "$1" in
    --through) THROUGH="${2:?--through needs a tier}"; shift 2 ;;
    --strict) STRICT=1; shift ;;
    *) echo "verify.sh: unknown argument $1" >&2; exit 2 ;;
  esac
done
if [ "$N" = unit ]; then
  # A unit's pre-handback check: same tiers, unrecorded, in the worktree's own target dir.
  FINAL="$L/target/unit-verify"; rm -rf "$FINAL" "$FINAL.running"
else
  [[ "$N" =~ ^[0-9]+$ ]] || { echo "verify.sh: N must be a number or 'unit'" >&2; exit 2; }
  FINAL="$E/state/verify/$N"
fi
# Written to an ignored N.running/ and moved into place on exit, so a run in
# progress never leaves the tree dirty and a committed verify/N is always complete.
D="$FINAL.running"
[ -e "$FINAL" ] && { echo "verify.sh: $FINAL exists; verify runs are never overwritten" >&2; exit 2; }
[ -e "$D" ] && { echo "verify.sh: $D exists (another run, or a crashed one: remove it)" >&2; exit 2; }
mkdir -p "$D"
trap 'mv "$D" "$FINAL"' EXIT
cd "$L" || exit 2

CRATES=(loco-orm loco-orm-macros loco-orm-conformance)
RUNTIME=(loco-orm loco-orm-macros)
CI_LINTS=(-D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms)
RUNTIME_LINTS=(-D clippy::panic -D clippy::unwrap_used -D clippy::expect_used -D clippy::todo -D clippy::unimplemented)
TIERS=()
CONF=loco-orm-conformance

# have_conf: is the conformance crate built? It is first built in phase 2, so while STATE.json
# says phase == "1" its absence is a printed SKIP (return 1); in any later phase it is a failure.
have_conf() {
  [ -f "$L/$CONF/Cargo.toml" ] && return 0
  if python3 -I -c 'import json,sys; sys.exit(0 if str(json.load(open(sys.argv[1])).get("phase"))=="1" else 1)' "$E/state/STATE.json"; then
    echo "  SKIP (crate not built: phase 1)"
    return 1
  fi
  echo "  $CONF has no Cargo.toml and phase is not 1" >&2
  return 2
}
# conf_or_skip: 0 = run the conformance step, 1 = skipped (phase 1); fails the tier otherwise.
conf_or_skip() { have_conf; local r=$?; [ $r -eq 2 ] && FAILED=1; return $r; }
FAILED=0

step() {  # step NAME CMD...: run, log to $D/NAME.log, return its status
  local name="$1"; shift
  echo "  - $name"
  "$@" >"$D/$name.log" 2>&1
  local rc=$?
  [ $rc -eq 0 ] || echo "    FAILED ($rc), see $D/$name.log"
  return $rc
}

conformance() {  # conformance DIALECT [VARIANT]: libtest output -> tests-conformance-...txt
  local out="$D/tests-conformance-$1${2:+-$2}.txt"
  have_conf >&2; local r=$?; [ $r -eq 1 ] && return 0; [ $r -eq 2 ] && return 1
  # --no-fail-fast: one failing binary must not hide the results of the others (KPI 1/2 count them).
  ORACLE_REPORT="$D/oracle-conformance-$1${2:+-$2}.jsonl" ORM_DIALECT="$1" \
    "$CARGO" test -p loco-orm-conformance --all-features --no-fail-fast -- --test-threads=1 >"$out" 2>&1
}

v0() {
  local rc=0
  local fmt_crates=("${RUNTIME[@]}")
  if conf_or_skip; then fmt_crates=("${CRATES[@]}"); fi
  [ $FAILED -eq 0 ] || rc=1
  if [ $STRICT -eq 1 ]; then
    step fmt "$CARGO" fmt --check "${fmt_crates[@]/#/-p}" || rc=1
  else
    step fmt "$CARGO" fmt --check "${fmt_crates[@]/#/-p}" || echo "  fmt: not clean (reported only; --strict enforces)"
  fi
  step layers sh -c "$PY '$HERE/layers.py' >'$D/layers.txt'" || rc=1
  if conf_or_skip; then step oracle_lint $PY "$HERE/oracle_lint.py" || rc=1; fi
  [ $FAILED -eq 0 ] || rc=1
  step manifest_lint $PY "$HERE/manifest.py" lint || rc=1
  step banned sh -c "'$HERE/banned.sh' >'$D/banned.txt'" || rc=1
  # Guide chapters are finished per area at the G3 exits (PLAN §2), so V0 only reports
  # coverage while waves are still building it; the gate tier V5 enforces it.
  $PY "$HERE/guide_cov.py" check --json "$D/guide_cov.json" >"$D/guide_cov.log" 2>&1
  echo "  - guide_cov: reported, gated in V5 -- $(tail -1 "$D/guide_cov.log")"
  step traces sh -c "cd '$L/loco-orm-conformance/oracle' && sha256sum -c TRACES.sha256" || rc=1
  return $rc
}

v1() {
  local crates=("${RUNTIME[@]}")
  if conf_or_skip; then crates=("${CRATES[@]}"); fi
  [ $FAILED -eq 0 ] || return 1
  "$CARGO" check "${crates[@]/#/-p}" --all-features --tests --message-format=json >"$D/check.json" 2>"$D/check.stderr"
  local rc=$?
  $PY "$HERE/bucket.py" "$D/check.json" --json "$D/buckets.json" >"$D/buckets.txt" || rc=1
  cat "$D/buckets.txt"
  return $rc
}

v2() {
  local rc=0
  # Until hardening (D94) clippy does not run at all: V1's cargo check catches compile errors.
  [ $STRICT -eq 1 ] || { echo "  clippy: skipped (--strict runs it)"; echo "skipped (not --strict)" >"$D/clippy.txt"; return 0; }
  # Each step sets rc on its own: a trailing `if` returning 0 must not mask a clippy failure.
  "$CARGO" clippy "${RUNTIME[@]/#/-p}" --all-features --all-targets -- "${CI_LINTS[@]}" "${RUNTIME_LINTS[@]}" \
    >"$D/clippy.txt" 2>&1 || rc=1
  if have_conf 2>/dev/null; then
    "$CARGO" clippy -p loco-orm-conformance --all-features --all-targets -- "${CI_LINTS[@]}" \
      >>"$D/clippy.txt" 2>&1 || rc=1
  fi
  grep -q '^error' "$D/clippy.txt" && rc=1
  grep -c '^error' "$D/clippy.txt" | sed 's/^/  clippy errors: /'
  return $rc
}

v3() {  # proofs proof_pa..pg, brief and the trybuild `ui` target are all test targets of loco-orm
  local rc=0
  "$CARGO" test -p loco-orm --all-targets >"$D/tests-loco-orm-sqlite.txt" 2>&1 || rc=1
  "$CARGO" test -p loco-orm-macros --all-targets >"$D/tests-loco-orm-macros.txt" 2>&1 || rc=1
  if conf_or_skip; then
    conformance sqlite || rc=1
    ORM_REVERSE_UNORDERED_SELECTS=1 conformance sqlite rev || rc=1
    # Perturbed oracle: every check must fail; the outcome is scored by kpi.py, not here.
    ORACLE_PERTURB=1 ORACLE_REPORT="$D/oracle-perturb.jsonl" ORM_DIALECT=sqlite \
      "$CARGO" test -p loco-orm-conformance --all-features --no-fail-fast -- --test-threads=1 \
      >"$D/perturb.txt" 2>&1 || true
  fi
  [ $FAILED -eq 0 ] || rc=1
  return $rc
}

v4() {  # the same tests against Postgres; `brief` switches to it when ORM_PG_URL is set
  [ -n "${ORM_PG_URL:-}" ] || { echo "  ORM_PG_URL is not set"; return 1; }
  local rc=0
  "$CARGO" test -p loco-orm --all-targets >"$D/tests-loco-orm-postgres.txt" 2>&1 || rc=1
  "$CARGO" test -p loco-orm-macros --all-targets >"$D/tests-loco-orm-macros-postgres.txt" 2>&1 || rc=1
  if conf_or_skip; then conformance postgres || rc=1; fi
  [ $FAILED -eq 0 ] || rc=1
  return $rc
}

v5() {
  local rc=0
  step guide_cov $PY "$HERE/guide_cov.py" check --json "$D/guide_cov.json" || rc=1
  if [ -x "$HERE/mutants.sh" ]; then step mutants "$HERE/mutants.sh" "$D" || rc=1; else echo "  mutants.sh missing"; rc=1; fi
  RUSTC_BOOTSTRAP=1 "$CARGO" rustdoc -p loco-orm --all-features -- -Z unstable-options --output-format json \
    >"$D/rustdoc.log" 2>&1 || rc=1
  $PY "$HERE/api_scan.py" "$L/target/doc/loco_orm.json" --json "$D/api_scan.json" \
    --index-out "$D/api-index.txt" >"$D/api_scan.txt" || rc=1
  local i
  for i in 1 2 3; do  # determinism: three identical sqlite runs
    ORM_DIALECT=sqlite "$CARGO" test -p loco-orm-conformance --all-features -- --test-threads=1 2>&1 \
      | grep -E '^test .* \.\.\. ' | sort >"$D/repeat-$i.txt"
  done
  "$CARGO" test -p loco-rs --all-features >"$D/tests-loco_rs-sqlite.txt" 2>&1 || rc=1
  if [ -n "${ORM_PG_URL:-}" ]; then
    DATABASE_URL="$ORM_PG_URL" "$CARGO" test -p loco-rs --all-features >"$D/tests-loco_rs-postgres.txt" 2>&1 || rc=1
  fi
  if [ -x "$HERE/eval.sh" ]; then step eval "$HERE/eval.sh" || rc=1; else echo "  eval.sh missing"; rc=1; fi
  if grep -q '"maturity"[[:space:]]*:[[:space:]]*"M3' "$E/STATE.json" 2>/dev/null; then
    if [ -x "$HERE/round.sh" ]; then step round "$HERE/round.sh" || rc=1; else echo "  round.sh missing"; rc=1; fi
  fi
  return $rc
}

for t in V0 V1 V2 V3 V4 V5; do
  echo "== $t"
  fn="$(echo "$t" | tr 'V' 'v')"
  if "$fn"; then TIERS+=("$t:pass"); else TIERS+=("$t:fail"); echo "== $t failed; later tiers skipped"; break; fi
  [ "$t" = "$THROUGH" ] && break
done

$PY "$HERE/features.py" --verify "$D" --json "$D/features.json" >"$D/features.txt" || true

$PY - "$D" "${TIERS[@]}" <<'EOF'
import json, os, sys
d, tiers = sys.argv[1], dict(t.split(":") for t in sys.argv[2:])
out = {"tiers": tiers}
reps = [os.path.join(d, f"repeat-{i}.txt") for i in (1, 2, 3)]
if all(os.path.exists(r) for r in reps):
    texts = [open(r).read() for r in reps]
    out["repeat_identical"] = bool(texts[0]) and texts.count(texts[0]) == 3
m = os.path.join(d, "mutants.json")  # written by mutants.sh: {caught, total}
if os.path.exists(m):
    out["mutation"] = json.load(open(m))
open(os.path.join(d, "summary.json"), "w").write(json.dumps(out, indent=1, sort_keys=True) + "\n")
print("summary:", json.dumps(tiers))
EOF
if [ "$N" = unit ]; then
  # The unit's KPI view: written into its own output dir, no history line, so a branch never
  # carries KPI.md / kpi-history.jsonl changes. KPI 4 must read "0 of N still pass".
  mv "$D" "$FINAL"; trap - EXIT
  $PY "$HERE/kpi.py" --verify "$FINAL" --state "$FINAL" --manifest "$L/loco-orm-conformance/manifest" --no-history 2>&1 | sed -n '1,5p'
fi
for t in "${TIERS[@]}"; do [ "${t#*:}" = pass ] || exit 1; done

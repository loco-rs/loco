#!/usr/bin/env bash
# verify.sh N — the verification tiers of PLAN §4.4 / §6, recorded in
# research/orm-eval/state/verify/N/. Every cargo call goes through cargo.sh.
# A tier runs only if every earlier tier passed. V5 is the gate tier.
#
#   V0  static: rustfmt --check, layers.py, oracle_lint.py, manifest.py lint,
#       banned.sh, guide_cov.py check, sha256sum -c oracle/TRACES.sha256
#   V1  cargo check (json) of the three crates -> check.json, bucket.py
#   V2  clippy (CI flags; runtime crates also deny panic/unwrap/expect/todo/unimplemented)
#   V3  unit tests, trybuild, doctests, conformance on sqlite and sqlite-rev,
#       then ORACLE_PERTURB=1 -> perturb.txt
#   V4  conformance on Postgres (needs ORM_PG_URL)
#   V5  MySQL (ORM_MYSQL_URL), mutants.sh, api_scan, 3x repeat, loco-rs suites,
#       eval.sh, and round.sh when STATE.json says maturity is M3
# Afterwards: features.py -> features.json, summary.json {tiers, repeat_identical, mutation}.
#
#   verify.sh N [--through V3]     stop after the named tier (default V5)
#   verify.sh --help
#
# UNVERIFIED (not run when written): the conformance feature/env names
# (ORM_DIALECT, ORM_REVERSE_UNORDERED_SELECTS), the rustdoc-json invocation, and
# the output formats of mutants.sh / eval.sh / round.sh, which do not exist yet.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L=/home/user/loco
E="$L/research/orm-eval"
CARGO="$HERE/cargo.sh"
PY="python3 -I"

case "${1:-}" in ''|-h|--help) sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;; esac
N="$1"; shift
THROUGH=V5
[ "${1:-}" = "--through" ] && THROUGH="${2:?--through needs a tier}"
[[ "$N" =~ ^[0-9]+$ ]] || { echo "verify.sh: N must be a number" >&2; exit 2; }
D="$E/state/verify/$N"
[ -e "$D" ] && { echo "verify.sh: $D exists; verify runs are never overwritten" >&2; exit 2; }
mkdir -p "$D"
cd "$L" || exit 2

CRATES=(loco-orm loco-orm-macros loco-orm-conformance)
RUNTIME=(loco-orm loco-orm-macros)
CI_LINTS=(-D warnings -W clippy::pedantic -W clippy::nursery -W rust-2018-idioms)
RUNTIME_LINTS=(-D clippy::panic -D clippy::unwrap_used -D clippy::expect_used -D clippy::todo -D clippy::unimplemented)
TIERS=()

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
  ORM_DIALECT="$1" "$CARGO" test -p loco-orm-conformance --all-features -- --test-threads=1 >"$out" 2>&1
}

v0() {
  local rc=0
  step fmt "$CARGO" fmt --check "${CRATES[@]/#/-p}" || rc=1
  step layers sh -c "$PY '$HERE/layers.py' >'$D/layers.txt'" || rc=1
  step oracle_lint $PY "$HERE/oracle_lint.py" || rc=1
  step manifest_lint $PY "$HERE/manifest.py" lint || rc=1
  step banned sh -c "'$HERE/banned.sh' >'$D/banned.txt'" || rc=1
  step guide_cov $PY "$HERE/guide_cov.py" check --json "$D/guide_cov.json" || rc=1
  step traces sh -c "cd '$L/loco-orm-conformance/oracle' && sha256sum -c TRACES.sha256" || rc=1
  return $rc
}

v1() {
  "$CARGO" check "${CRATES[@]/#/-p}" --all-features --tests --message-format=json >"$D/check.json" 2>"$D/check.stderr"
  local rc=$?
  $PY "$HERE/bucket.py" "$D/check.json" --json "$D/buckets.json" >"$D/buckets.txt" || rc=1
  cat "$D/buckets.txt"
  return $rc
}

v2() {
  local rc=0
  { "$CARGO" clippy "${RUNTIME[@]/#/-p}" --all-features --all-targets -- "${CI_LINTS[@]}" "${RUNTIME_LINTS[@]}"
    "$CARGO" clippy -p loco-orm-conformance --all-features --all-targets -- "${CI_LINTS[@]}"
  } >"$D/clippy.txt" 2>&1 || rc=1
  grep -c '^error' "$D/clippy.txt" | sed 's/^/  clippy errors: /'
  return $rc
}

v3() {
  local rc=0
  "$CARGO" test "${RUNTIME[@]/#/-p}" --all-features --lib --bins >"$D/tests-unit-sqlite.txt" 2>&1 || rc=1
  "$CARGO" test -p loco-orm-macros --test trybuild >"$D/trybuild.txt" 2>&1 || rc=1
  "$CARGO" test "${RUNTIME[@]/#/-p}" --all-features --doc >"$D/doctests.txt" 2>&1 || rc=1
  conformance sqlite || rc=1
  ORM_REVERSE_UNORDERED_SELECTS=1 conformance sqlite rev || rc=1
  # Perturbed oracle: every check must fail; the outcome is scored by kpi.py, not here.
  ORACLE_PERTURB=1 ORM_DIALECT=sqlite "$CARGO" test -p loco-orm-conformance --all-features -- --test-threads=1 \
    >"$D/perturb.txt" 2>&1 || true
  return $rc
}

v4() {
  [ -n "${ORM_PG_URL:-}" ] || { echo "  ORM_PG_URL is not set"; return 1; }
  conformance postgres
}

v5() {
  local rc=0
  if [ -n "${ORM_MYSQL_URL:-}" ]; then conformance mysql || rc=1; else echo "  ORM_MYSQL_URL is not set"; rc=1; fi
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
for t in "${TIERS[@]}"; do [ "${t#*:}" = pass ] || exit 1; done

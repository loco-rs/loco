#!/usr/bin/env bash
# round.sh N [--calibrate] [--novelty new-app|review|none] [--out DIR]
#
# One maturity round (PLAN §5A.8), sized by loco-orm-corpus/maturity/round.toml.
# Writes state/maturity/rounds/<N>/: seeds.json, steps.jsonl (one line per step:
# step, instrument, dialect, status, rc, seconds, units), corpus-results.txt,
# round.json and summary.json (the keys kpi.py reads for KPIs 13-15).
#
# Steps whose instrument is not built yet (qgen, fault matrix, edge matrix) are
# recorded as status "missing", never as "pass". A round with a missing step is
# "incomplete": it cannot count as clean, and the exit code is 3.
#
# --calibrate (M1): same steps; additionally writes calibration.json with the
# measured throughput of each step that ran (units per second), for setting the
# `calibrate` numbers in round.toml. It never edits round.toml or sets frozen.
#
# Exit: 0 every step ran and passed; 1 a step failed; 2 usage/setup error;
# 3 no failure, but a step's instrument is missing.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
L="$(cd "$HERE/../.." && pwd)"
E="$L/research/orm-eval"
M="$L/loco-orm-corpus/maturity"
PY="python3 -I"
CARGO="$HERE/cargo.sh"

N="${1:-}"; shift || true
case "$N" in ''|*[!0-9]*) echo "usage: round.sh N [--calibrate] [--novelty new-app|review|none] [--out DIR]" >&2; exit 2;; esac
CAL=0; NOV=none; OUT="$E/state/maturity/rounds/$N"
while [ $# -gt 0 ]; do
  case "$1" in
    --calibrate) CAL=1;;
    --novelty) NOV="${2:-}"; shift;;
    --out) OUT="${2:-}"; shift;;
    *) echo "round.sh: unknown argument $1" >&2; exit 2;;
  esac; shift
done
case "$NOV" in new-app|review|none) ;; *) echo "round.sh: --novelty must be new-app|review|none" >&2; exit 2;; esac
[ -e "$OUT" ] && { echo "round.sh: $OUT exists; a round is never re-run into the same directory" >&2; exit 2; }
mkdir -p "$OUT/logs"
S="$OUT/steps.jsonl"; : >"$S"

# Round parameters and derived seeds (round.toml [seeds]: sha256(base||round||instrument||dialect)[0..8]).
$PY - "$M/round.toml" "$N" "$OUT" <<'EOF' || exit 2
import hashlib, json, sys, tomllib
toml, n, out = sys.argv[1], sys.argv[2], sys.argv[3]
r = tomllib.load(open(toml, "rb"))
base = r["seeds"]["base"]
seeds = {f"{i}/{d}": hashlib.sha256(f"{base}{n}{i}{d}".encode()).hexdigest()[:16]
         for i in ("corpus", "qgen", "fault", "edge") for d in r["meta"]["dialects"]}
json.dump({"round": int(n), "round_toml_version": r["meta"]["version"], "frozen": r["meta"]["frozen"],
           "taxonomy_version": r["meta"]["taxonomy_version"], "seeds": seeds},
          open(f"{out}/seeds.json", "w"), indent=2)
EOF

now() { date +%s; }
rec() { # step instrument dialect status rc seconds units
  printf '{"step":%s,"instrument":"%s","dialect":"%s","status":"%s","rc":%s,"seconds":%s,"units":%s}\n' "$@" >>"$S"
  echo "  - step $1 $2 $3: $4 (rc $5, ${6}s, $7 units)"
}

PG_ADMIN="${ORM_PG_ADMIN_URL:-postgres://orm:orm@localhost/postgres}"

# Step 1: corpus diff, every app, both dialects (CORPUS_BIN defaults to target/debug/<app>).
echo "== step 1 corpus"
t0=$(now)
if ! "$CARGO" build -q -p loco-orm-corpus --bins >"$OUT/logs/corpus-build.log" 2>&1; then
  rec 1 corpus all fail 1 $(( $(now) - t0 )) 0
else
  for d in sqlite postgres; do
    t=$(now); n=0; f=0
    for app in $(cd "$L/loco-orm-corpus/apps" && ls -d */ | tr -d /); do
      [ -f "$L/loco-orm-corpus/apps/$app/SPEC.md" ] || continue
      n=$((n + 1)); extra=""; [ "$d" = postgres ] && extra="--pg $PG_ADMIN"
      # shellcheck disable=SC2086
      # Same pass rule as loco-orm/tests/suite_l/kpi12_apps.rs: rc 0 and " 0 differences".
      if ! $PY "$L/loco-orm-corpus/scripts/corpus_diff.py" "$app" $extra >"$OUT/logs/corpus-$d-$app.log" 2>&1 \
        || ! grep -q " 0 differences" "$OUT/logs/corpus-$d-$app.log"; then
        f=$((f + 1)); echo "    diff: $app ($d)"; echo "$app $d fail" >>"$OUT/corpus-results.txt"
      else echo "$app $d pass" >>"$OUT/corpus-results.txt"; fi
    done
    st=pass; rc=0; [ $f -gt 0 ] && { st=fail; rc=1; }
    rec 1 corpus "$d" $st $rc $(( $(now) - t )) $n
  done
fi
# corpus_diff.py takes no data seed: each app runs on its fixed gen.rs snapshot, so
# round.toml data_seeds_per_app is not honoured yet. Recorded, not hidden.
rec 1 corpus-data-seeds all missing 0 0 0

# Steps 2-4: instruments not built yet (qgen/, faultproxy/, edge generators; PLAN §5A.5-5A.6).
echo "== steps 2-4"
for x in "2 qgen" "3 fault" "4 edge"; do set -- $x
  for d in sqlite postgres; do rec "$1" "$2" "$d" missing 0 0 0; done
done

# Step 5: novelty item, as declared by the caller (the item itself is agent work, not this script).
rec 5 "novelty-$NOV" all "$([ "$NOV" = none ] && echo missing || echo declared)" 0 0 0

# Step 7: coverage and curve.
echo "== step 7 curve"
t=$(now)
$PY "$HERE/coverage.py" --out "$OUT/coverage.json" >"$OUT/logs/coverage.log" 2>&1; crc=$?
$PY "$HERE/curve.py" append --round "$N" --novelty "$NOV" --curve "$OUT/curve-line.jsonl" >"$OUT/logs/curve.log" 2>&1; vrc=$?
st=pass; rc=0; [ $crc -ne 0 ] || [ $vrc -ne 0 ] && { st=fail; rc=1; }
rec 7 curve all $st $rc $(( $(now) - t )) 0

$PY - "$S" "$OUT" "$CAL" <<'EOF'
import json, sys
steps = [json.loads(l) for l in open(sys.argv[1])]
out, cal = sys.argv[2], sys.argv[3] == "1"
fail = any(s["status"] == "fail" for s in steps)
missing = sorted({s["instrument"] for s in steps if s["status"] == "missing"})
verdict = "fail" if fail else ("incomplete" if missing else "pass")
json.dump({"verdict": verdict, "missing": missing,
           "seconds": sum(s["seconds"] for s in steps)}, open(f"{out}/round.json", "w"), indent=2)
if cal:
    json.dump({f'{s["instrument"]}/{s["dialect"]}': {"units": s["units"], "seconds": s["seconds"],
               "per_second": round(s["units"] / s["seconds"], 4) if s["seconds"] else None}
               for s in steps if s["status"] in ("pass", "fail") and s["units"]},
              open(f"{out}/calibration.json", "w"), indent=2)
# summary.json: the keys scripts/orm/kpi.py reads for KPIs 13-15. Only instruments that ran
# write keys; a missing instrument leaves its KPI "not yet measured". No triage exists yet,
# so every app that does not agree on every dialect counts as unexplained.
summ = {"round": json.load(open(f"{out}/seeds.json"))["round"], "verdict": verdict}
try:
    rows = [l.split() for l in open(f"{out}/corpus-results.txt") if l.strip()]
except FileNotFoundError:
    rows = []
if rows:
    apps = sorted({a for a, _, _ in rows})
    bad = sorted({a for a, _, v in rows if v != "pass"})
    summ.update(corpus_apps=len(apps), corpus_apps_agree=len(apps) - len(bad),
                corpus_unexplained=len(bad), corpus_disagree=bad)
json.dump(summ, open(f"{out}/summary.json", "w"), indent=2)
print(f"round verdict: {verdict}" + (f" (missing: {', '.join(missing)})" if missing else ""))
sys.exit(1 if fail else (3 if missing else 0))
EOF

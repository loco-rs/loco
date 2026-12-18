#!/usr/bin/env bash
# round.sh N [--calibrate] [--novelty new-app|review|none] [--verify-run K] [--out DIR]
#
# One maturity round (PLAN §5A.8), sized by loco-orm-corpus/maturity/round.toml.
# Writes state/maturity/rounds/<N>/: seeds.json, steps.jsonl (one line per step:
# step, instrument, dialect, status, rc, seconds, units), corpus-results.txt,
# round.json and summary.json (the keys kpi.py reads for KPIs 13-15).
#
# Steps 2-4 (D3830) run loco-orm-corpus/maturity/instruments/<qgen|fault|edge>/run per
# maturity/INSTRUMENTS.md. An instrument not built yet (no executable run) is recorded as
# status "missing", never as "pass". A round with a missing step is "incomplete": it
# cannot count as clean, and the exit code is 3.
#
# Step 1 data seeds (D3830): [corpus].data_seeds_per_app - 1 derived seeds (seeds.json
# corpus_data_seeds); apps whose setup varies with the seed are diffed once per extra seed.
#
# --calibrate (M1): same steps; additionally writes calibration.json with the
# measured throughput of each step that ran (units per second), for setting the
# `calibrate` numbers in round.toml. It never edits round.toml or sets frozen.
#
# Step 6 (traces, D3827): the loco-orm test logs of a verify run at this HEAD (the newest
# state/verify/<K> whose HEAD file matches, or --verify-run K) are joined with maturity/tags.toml by
# loco-orm-corpus/maturity/tools/report.py; its traces.jsonl goes to traces/, which step 7's
# coverage.py reads. No matching run, a missing dialect log, a tag error or a failing tagged test
# fails the step.
#
# Step 7 (D3831) first writes traces/corpus-<dialect>.jsonl from the step-1 logs and the SPEC `Cov:`
# ids (loco-orm-corpus/maturity/tools/corpus_traces.py); a failure there fails step 7.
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
case "$N" in ''|*[!0-9]*) echo "usage: round.sh N [--calibrate] [--novelty new-app|review|none] [--verify-run K] [--out DIR]" >&2; exit 2;; esac
CAL=0; NOV=none; VRUN=""; OUT="$E/state/maturity/rounds/$N"
while [ $# -gt 0 ]; do
  case "$1" in
    --calibrate) CAL=1;;
    --novelty) NOV="${2:-}"; shift;;
    --out) OUT="${2:-}"; shift;;
    --verify-run) VRUN="${2:-}"; shift;;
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
# Corpus data seeds: the fixed snapshot (seed 1) plus data_seeds_per_app - 1 derived ones, the
# same on both dialects. 60 bits, so the u64 seed parameter of every gen.rs takes it.
data = [int(hashlib.sha256(f"{base}{n}corpus-data{k}".encode()).hexdigest()[:15], 16)
        for k in range(1, int(r["corpus"]["data_seeds_per_app"]))]
json.dump({"round": int(n), "round_toml_version": r["meta"]["version"], "frozen": r["meta"]["frozen"],
           "taxonomy_version": r["meta"]["taxonomy_version"], "seeds": seeds, "corpus_data_seeds": data,
           "budget_seconds": int(float(r["budget"]["max_hours"]) * 3600)},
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
# Data seeds (D3830). An app is seed-sensitive when its setup builds different tables from
# seed 1 and from the first derived seed (corpus_diff --seed-check, sqlite). Only those apps
# are diffed again, once per derived seed and dialect: an insensitive app would repeat the
# seed-1 run. The sensitive count goes to summary.json, so insensitive apps stay visible.
seedjs() { $PY -c 'import json,sys; print(*json.load(open(sys.argv[1]))[sys.argv[2]])' "$OUT/seeds.json" "$1"; }
DSEEDS=$(seedjs corpus_data_seeds)
if [ -z "$DSEEDS" ]; then
  rec 1 corpus-data-seeds all pass 0 0 0
elif [ ! -s "$OUT/corpus-results.txt" ]; then
  rec 1 corpus-data-seeds all fail 1 0 0
else
  t=$(now); first=${DSEEDS%% *}; sens=""
  for app in $(cut -d' ' -f1 "$OUT/corpus-results.txt" | sort -u); do
    v=$($PY "$L/loco-orm-corpus/scripts/corpus_diff.py" "$app" --seed-check "$first" 2>>"$OUT/logs/corpus-seed-check.log" \
      | sed -n "s/^$app: seed_sensitive \([a-z]*\).*/\1/p")
    echo "$app ${v:-error}" >>"$OUT/corpus-seed-sensitive.txt"
    case "$v" in no) ;; *) sens="$sens $app";; esac
  done
  rec 1 corpus-seed-check sqlite pass 0 $(( $(now) - t )) "$(wc -l <"$OUT/corpus-seed-sensitive.txt")"
  for d in sqlite postgres; do
    t=$(now); n=0; f=0
    for s in $DSEEDS; do for app in $sens; do
      n=$((n + 1)); extra=""; [ "$d" = postgres ] && extra="--pg $PG_ADMIN"
      lg="$OUT/logs/corpus-$d-$app-seed$s.log"
      # shellcheck disable=SC2086
      if $PY "$L/loco-orm-corpus/scripts/corpus_diff.py" "$app" --seed "$s" $extra >"$lg" 2>&1 \
        && grep -q " 0 differences" "$lg"; then echo "$app $d $s pass" >>"$OUT/corpus-seed-results.txt"
      else f=$((f + 1)); echo "    diff: $app ($d, seed $s)"; echo "$app $d $s fail" >>"$OUT/corpus-seed-results.txt"; fi
    done; done
    st=pass; rc=0; [ $f -gt 0 ] && { st=fail; rc=1; }
    rec 1 corpus-data-seeds "$d" $st $rc $(( $(now) - t )) $n
  done
fi

# Steps 2-4: instruments, per maturity/INSTRUMENTS.md (D3830). An instrument without an
# executable run stays missing; so does the postgres leg without ORM_PG_URL. Each gets an
# equal share of [budget].max_hours: 3 instruments x 2 dialects, plus the corpus step.
echo "== steps 2-4"
BUDGET=$(( $($PY -c 'import json,sys; print(json.load(open(sys.argv[1]))["budget_seconds"])' "$OUT/seeds.json") / 7 ))
for x in "2 qgen" "3 fault" "4 edge"; do set -- $x
  for d in sqlite postgres; do
    run="$M/instruments/$2/run"
    if [ ! -x "$run" ] || { [ "$d" = postgres ] && [ -z "${ORM_PG_URL:-}" ]; }; then rec "$1" "$2" "$d" missing 0 0 0; continue; fi
    t=$(now); od="$OUT/$2/$d"; mkdir -p "$od" "$OUT/traces"
    seed=$($PY -c 'import json,sys; print(json.load(open(sys.argv[1]))["seeds"][sys.argv[2]])' "$OUT/seeds.json" "$2/$d")
    extra=""; [ "$d" = postgres ] && extra="--pg-url $PG_ADMIN"; [ "$CAL" = 1 ] && extra="$extra --calibrate"
    # shellcheck disable=SC2086
    (cd "$L" && "$run" --round "$N" --dialect "$d" --seed "$seed" --out "$od" --round-toml "$M/round.toml" \
      --budget-seconds "$BUDGET" $extra) >"$OUT/logs/$2-$d.log" 2>&1; irc=$?
    units=$($PY -c 'import json,sys; print(int(json.load(open(sys.argv[1]))["units"]))' "$od/result.json" 2>/dev/null || echo 0)
    [ -f "$od/traces.jsonl" ] && cp "$od/traces.jsonl" "$OUT/traces/$2-$d.jsonl"
    [ -f "$od/findings.jsonl" ] && cat "$od/findings.jsonl" >>"$OUT/findings.jsonl"
    st=pass; rc=0; [ $irc -ne 0 ] && { st=fail; rc=$irc; }
    [ $irc -eq 0 ] && [ ! -f "$od/result.json" ] && { st=fail; rc=2; echo "    $2 ($d): no result.json"; }
    rec "$1" "$2" "$d" $st $rc $(( $(now) - t )) "$units"
  done
done

# Step 5: novelty item, as declared by the caller (the item itself is agent work, not this script).
rec 5 "novelty-$NOV" all "$([ "$NOV" = none ] && echo missing || echo declared)" 0 0 0

# Step 6: execution traces from the tagged tests (see the header).
echo "== step 6 traces"
t=$(now); mkdir -p "$OUT/traces" "$OUT/report"
head=$(git -C "$L" rev-parse HEAD)
vdir=""
if [ -n "$VRUN" ]; then vdir="$E/state/verify/$VRUN"
else
  for k in $(ls "$E/state/verify" | grep -E '^[0-9]+$' | sort -rn); do
    h=$(cat "$E/state/verify/$k/HEAD" 2>/dev/null) || continue
    [ -n "$h" ] && case "$head" in "$h"*) vdir="$E/state/verify/$k"; break;; esac
  done
fi
vh=$(cat "$vdir/HEAD" 2>/dev/null || true)
if [ -z "$vdir" ] || [ -z "$vh" ] || case "$head" in "$vh"*) false;; *) true;; esac; then
  echo "  no verify run at HEAD $head (run verify.sh V3 V4 first, or pass --verify-run K)" | tee "$OUT/logs/traces.log"
  rec 6 traces all fail 2 $(( $(now) - t )) 0
elif [ ! -s "$vdir/tests-loco-orm-sqlite.txt" ] || [ ! -s "$vdir/tests-loco-orm-postgres.txt" ]; then
  echo "  $vdir lacks tests-loco-orm-{sqlite,postgres}.txt" | tee "$OUT/logs/traces.log"
  rec 6 traces all fail 2 $(( $(now) - t )) 0
else
  echo "$vdir" >"$OUT/traces/source.txt"
  cat "$vdir/tests-loco-orm-sqlite.txt" "$vdir/tests-loco-orm-postgres.txt" >"$OUT/logs/traces-tests.log"
  $PY "$M/tools/report.py" --log "$OUT/logs/traces-tests.log" --out-dir "$OUT/report" --run "round-$N" \
    --sha "$head" >"$OUT/logs/traces.log" 2>&1; rrc=$?
  cp "$OUT/report/traces.jsonl" "$OUT/traces/tests.jsonl" 2>/dev/null || rrc=1
  nfail=$($PY -c 'import json,sys; print(sum(v["failing"] for v in json.load(open(sys.argv[1]))["levels"].values()))' \
    "$OUT/report/report.json" 2>/dev/null || echo 1)
  units=$(wc -l <"$OUT/traces/tests.jsonl" 2>/dev/null || echo 0)
  st=pass; rc=0; { [ $rrc -ne 0 ] || [ "$nfail" != 0 ]; } && { st=fail; rc=1; }
  rec 6 traces all $st $rc $(( $(now) - t )) "$units"
fi

# Step 7: coverage and curve.
echo "== step 7 curve"
t=$(now)
$PY "$M/tools/corpus_traces.py" --logs "$OUT/logs" --run "round-$N" --out-dir "$OUT/traces" \
  >"$OUT/logs/corpus-traces.log" 2>&1; trc=$?
$PY "$HERE/coverage.py" --traces "$OUT/traces" --out "$OUT/coverage.json" >"$OUT/logs/coverage.log" 2>&1; crc=$?
$PY "$HERE/curve.py" append --round "$N" --novelty "$NOV" --curve "$OUT/curve-line.jsonl" >"$OUT/logs/curve.log" 2>&1; vrc=$?
st=pass; rc=0; [ $trc -ne 0 ] || [ $crc -ne 0 ] || [ $vrc -ne 0 ] && { st=fail; rc=1; }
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
try:
    sens = [l.split() for l in open(f"{out}/corpus-seed-sensitive.txt") if l.strip()]
except FileNotFoundError:
    sens = []
if sens:
    summ.update(corpus_seed_sensitive=sum(v != "no" for _, v in sens),
                corpus_seed_insensitive=sorted(a for a, v in sens if v == "no"),
                corpus_seed_check_errors=sorted(a for a, v in sens if v not in ("yes", "no")))
json.dump(summ, open(f"{out}/summary.json", "w"), indent=2)
print(f"round verdict: {verdict}" + (f" (missing: {', '.join(missing)})" if missing else ""))
sys.exit(1 if fail else (3 if missing else 0))
EOF

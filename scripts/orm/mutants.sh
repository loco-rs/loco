#!/usr/bin/env bash
# KPI 5 (mutation score): a sampled shard of cargo-mutants over loco-orm's SQL renderer (`render/`) and the write path
# (`write.rs`). The loco-orm lib tests plus a fixed set of integration-test binaries (MUTANTS_TESTS) have to notice a
# mutant; the conformance suite is far too slow to run once per mutant. Lib tests alone caught 3 of 15 viable mutants
# (verify 151); with the integration set, 12 of 13 (D3803). Set ORM_PG_URL, or PostgreSQL-only rendering goes untested.
#
#   mutants.sh <verify-dir>      writes <verify-dir>/mutants.json {caught, total, ...} and mutants.txt (the log)
#
# Environment:
#   MUTANTS_SHARD    k/n   which shard of the shuffled mutant list to run (default 0/50: about a fiftieth, `k` counts
#                          from 0). Raise the share by lowering n; the score of a shard is a sample of the whole.
#   MUTANTS_TIMEOUT  secs  per-mutant test timeout (default 120); a mutant that times out is counted as missed
#                          (cargo-mutants does not count a hang as caught, and neither does the score).
#   MUTANTS_JOBS     n     mutants tested in parallel (default 1; each copy's build tree peaks near 20 GB).
#   MUTANTS_TESTS    names integration-test binaries run with --lib (default: suite_a..suite_f and suite_k, which hold exactly
#                          the render/write-heavy groups qgen_sr, st_w4, a1_au, m2_q5, d1838_dy, correlated_d176,
#                          xc_xe, x1_xb and enc_rows_*; suite_k adds the write-path fault and driver tests).
#
# `caught` is the number of viable mutants the tests failed on; `total` is caught + missed + timed out. Unviable mutants
# (they do not compile) are in neither. KPI 5 reads {caught, total} from summary.json (verify.sh copies mutants.json).
# cargo-mutants exits 2 when it finds a missed mutant and 3 when a mutant timed out: both are results, not failures.
# Trial (D3803): shard 0/100 with ORM_PG_URL set, 12/13 caught, 11 unviable, about 1.5 min per mutant, 22 GB peak.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$HERE" rev-parse --show-toplevel)"
D="${1:?usage: mutants.sh <verify-dir>}"
SHARD="${MUTANTS_SHARD:-0/50}"
TIMEOUT="${MUTANTS_TIMEOUT:-120}"
JOBS="${MUTANTS_JOBS:-1}"
mkdir -p "$D"
OUT="$D/mutants.out"
TESTS=""
for t in ${MUTANTS_TESTS:-suite_a suite_b suite_c suite_d suite_e suite_f suite_k}; do
  TESTS="$TESTS --test $t"
done

if ! command -v cargo-mutants >/dev/null 2>&1; then
  echo "mutants.sh: cargo-mutants is not installed (cargo install cargo-mutants --locked)" >&2
  exit 1
fi

cd "$L" || exit 1
# cargo-mutants copies the tree and builds every mutant in its own target dir, so cargo.sh (one shared CARGO_TARGET_DIR,
# one build at a time) is not used here; the copy is the point.
# Incremental inside each copy: a mutant rebuilds only loco-orm, about 55 s instead of several minutes (D3803).
export CARGO_INCREMENTAL=1 RUST_BACKTRACE=0
unset CARGO_TARGET_DIR
# bootstrap.sh's ~/.cargo/config.toml sets `build.target-dir` to the one shared tree, which would put every copy's
# build there: parallel mutants then overwrite each other's test binary (verify 150: 0 caught of 52). A relative
# `--config` path resolves against each copy's own directory, so every copy builds into its own target (D3801).
cargo +1.100 mutants \
  --package loco-orm \
  --cargo-arg=--config --cargo-arg='build.target-dir="target"' \
  --cargo-arg=--config --cargo-arg='profile.dev.debug=0' \
  --cargo-arg=--config --cargo-arg='profile.test.debug=0' \
  --file 'loco-orm/src/render/**/*.rs' \
  --file 'loco-orm/src/write.rs' \
  --exclude-re 'impl (Debug|Display)|fmt' \
  --shard "$SHARD" --shuffle \
  --timeout "$TIMEOUT" --minimum-test-timeout 20 --build-timeout 900 \
  --jobs "$JOBS" \
  --output "$OUT" \
  -- --lib $TESTS \
  >"$D/mutants.txt" 2>&1
rc=$?
case "$rc" in 0|2|3) ;; *) echo "mutants.sh: cargo-mutants failed (exit $rc), see $D/mutants.txt" >&2; exit 1 ;; esac

python3 - "$OUT/mutants.out/outcomes.json" "$D/mutants.json" "$SHARD" <<'PY'
import json, sys
src, dst, shard = sys.argv[1:4]
try:
    o = json.load(open(src))
except OSError as e:
    sys.exit(f"mutants.sh: no outcomes ({e})")
caught, missed, timeout = o.get("caught", 0), o.get("missed", 0), o.get("timeout", 0)
total = caught + missed + timeout
out = {"caught": caught, "total": total, "missed": missed, "timeout": timeout,
       "unviable": o.get("unviable", 0), "shard": shard}
json.dump(out, open(dst, "w"), indent=1, sort_keys=True)
print(f"mutants: {caught}/{total} caught ({(100.0 * caught / total) if total else 0.0:.1f}%), shard {shard}, "
      f"{out['unviable']} unviable")
PY

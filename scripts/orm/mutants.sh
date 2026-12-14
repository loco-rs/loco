#!/usr/bin/env bash
# KPI 5 (mutation score): a sampled shard of cargo-mutants over loco-orm's SQL renderer (`render/`) and the write path
# (`write.rs`). The loco-orm lib tests (the render snapshot tests, the write unit tests) are the suite that has to
# notice a mutant; the conformance suite is far too slow to run once per mutant.
#
#   mutants.sh <verify-dir>      writes <verify-dir>/mutants.json {caught, total, ...} and mutants.txt (the log)
#
# Environment:
#   MUTANTS_SHARD    k/n   which shard of the shuffled mutant list to run (default 0/12: about a twelfth, `k` counts
#                          from 0). Raise the share by lowering n; the score of a shard is a sample of the whole.
#   MUTANTS_TIMEOUT  secs  per-mutant test timeout (default 120); a mutant that times out is counted as missed
#                          (cargo-mutants does not count a hang as caught, and neither does the score).
#   MUTANTS_JOBS     n     mutants tested in parallel (default 2; each needs its own build tree).
#
# `caught` is the number of viable mutants the tests failed on; `total` is caught + missed + timed out. Unviable mutants
# (they do not compile) are in neither. KPI 5 reads {caught, total} from summary.json (verify.sh copies mutants.json).
# cargo-mutants exits 2 when it finds a missed mutant and 3 when a mutant timed out: both are results, not failures.
# UNVERIFIED (not run when written, D3792).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$HERE" rev-parse --show-toplevel)"
D="${1:?usage: mutants.sh <verify-dir>}"
SHARD="${MUTANTS_SHARD:-0/12}"
TIMEOUT="${MUTANTS_TIMEOUT:-120}"
JOBS="${MUTANTS_JOBS:-2}"
mkdir -p "$D"
OUT="$D/mutants.out"

if ! command -v cargo-mutants >/dev/null 2>&1; then
  echo "mutants.sh: cargo-mutants is not installed (cargo install cargo-mutants --locked)" >&2
  exit 1
fi

cd "$L" || exit 1
# cargo-mutants copies the tree and builds every mutant in its own target dir, so cargo.sh (one shared CARGO_TARGET_DIR,
# one build at a time) is not used here; the copy is the point.
export CARGO_INCREMENTAL=0 RUST_BACKTRACE=0
unset CARGO_TARGET_DIR
# bootstrap.sh's ~/.cargo/config.toml sets `build.target-dir` to the one shared tree, which would put every copy's
# build there: parallel mutants then overwrite each other's test binary (verify 150: 0 caught of 52). A relative
# `--config` path resolves against each copy's own directory, so every copy builds into its own target (D3801).
cargo mutants \
  --package loco-orm \
  --cargo-arg=--config --cargo-arg='build.target-dir="target"' \
  --file 'loco-orm/src/render/**/*.rs' \
  --file 'loco-orm/src/write.rs' \
  --exclude-re 'impl (Debug|Display)|fmt' \
  --shard "$SHARD" --shuffle \
  --timeout "$TIMEOUT" --minimum-test-timeout 20 --build-timeout 900 \
  --jobs "$JOBS" \
  --output "$OUT" \
  -- --lib \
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

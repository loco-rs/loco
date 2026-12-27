#!/usr/bin/env bash
# verify_merge.sh N n — D133: combine the shard dirs written by `verify.sh N --through V4 --shard i/n`
# (research/orm-eval/state/verify/N.shard-1 .. N.shard-n) into verify/N/, so that
# `kpi.py --verify verify/N` reads what an unsharded run would have produced.
#
#   - tests-*.txt, perturb.txt, oracle-*.jsonl are concatenated in shard order (each test runs in
#     exactly one shard, so every test line appears once; kpi.py and features.py only read test lines)
#   - every other file (V0/V1 output, check.json, ...) is the same in all shards: shard 1's copy is used
#   - features.json is recomputed from the merged dir
#   - summary.json: a tier fails if any shard failed it; tiers after the first failed tier are
#     dropped, as in an unsharded run. Prints the same `summary:` line and exits 1 if a tier failed.
# The shard dirs are left in place (the coordinator removes them once N is committed).
# VERIFY_ROOT overrides the verify directory (for tests).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
V="${VERIFY_ROOT:-$L/research/orm-eval/state/verify}"
case "${1:-}" in ''|-h|--help) sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;; esac
N="${1:?N}"; NS="${2:?n (number of shards)}"
[[ "$N" =~ ^[0-9]+$ && "$NS" =~ ^[0-9]+$ && "$NS" -ge 1 ]] || { echo "verify_merge.sh: N and n must be numbers" >&2; exit 2; }
[ -e "$V/$N" ] && { echo "verify_merge.sh: $V/$N exists; verify runs are never overwritten" >&2; exit 2; }
for i in $(seq 1 "$NS"); do
  [ -f "$V/$N.shard-$i/summary.json" ] || { echo "verify_merge.sh: $V/$N.shard-$i is missing or incomplete (no summary.json)" >&2; exit 2; }
done
D="$V/$N.merging"; rm -rf "$D"; mkdir -p "$D"
for i in $(seq 1 "$NS"); do
  for f in "$V/$N.shard-$i"/*; do
    b="$(basename "$f")"
    case "$b" in
      summary.json) ;;
      tests-*.txt|perturb.txt|oracle-*.jsonl) cat "$f" >>"$D/$b" ;;
      *) [ -e "$D/$b" ] || cp -a "$f" "$D/$b" ;;
    esac
  done
done
python3 -I "$HERE/features.py" --verify "$D" --json "$D/features.json" >"$D/features.txt" || true
python3 -I - "$V/$N" "$D" "$NS" <<'PYEOF'
import json, os, sys
v, d, ns = sys.argv[1], sys.argv[2], int(sys.argv[3])
shards = [json.load(open(f"{v}.shard-{i}/summary.json"))["tiers"] for i in range(1, ns + 1)]
tiers = {}
for t in ("V0", "V1", "V2", "V3", "V4", "V5"):
    seen = [s[t] for s in shards if t in s]
    if not seen:
        break
    status = "pass" if len(seen) == ns and all(x == "pass" for x in seen) else "fail"
    tiers[t] = status
    if status == "fail":
        break
open(os.path.join(d, "summary.json"), "w").write(json.dumps({"tiers": tiers}, indent=1, sort_keys=True) + "\n")
print("summary:", json.dumps(tiers))
sys.exit(0 if all(x == "pass" for x in tiers.values()) else 1)
PYEOF
rc=$?
mv "$D" "$V/$N"
exit $rc

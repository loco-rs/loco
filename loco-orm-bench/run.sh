#!/usr/bin/env bash
# KPI 17 (D136/D226): run the whole benchmark and write DIR/bench.json.
#   loco-orm-bench/run.sh [DIR]        (default: the current directory)
# SQLite always; Postgres when ORM_PG_URL is set (default: the local orm_test cluster if it answers).
# Release build, median of 5 runs per op (inside the binary), clean-build time of the 30-model crate.
# Writes DIR/bench.json: {sqlite:{op:{contender:us}}, postgres:{...}, ratio:{dialect:{op:loco/sqlx}},
#                         extra:{sqlite|postgres:{concurrent:{op:{tasks:{loco-orm|sqlx:{ops_per_s,p50_us,p99_us}}}}, bulk_insert_1000}},
#                         compile_time_s, machine:{cores,mem}} plus DIR/bench-raw.json (all samples).
set -euo pipefail
L=$(cd "$(dirname "$0")/.." && pwd)
OUT=$(mkdir -p "${1:-.}" && cd "${1:-.}" && pwd)
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
if [ -z "${ORM_PG_URL:-}" ] && pg_isready -q 2>/dev/null; then
  export ORM_PG_URL=postgres://orm:orm@localhost/orm_test
fi
cd "$L"
CARGO="$L/scripts/orm/cargo.sh"
"$CARGO" build --release --manifest-path loco-orm-bench/Cargo.toml -p loco-orm-bench
BIN=$(git rev-parse --show-toplevel)/target/release/loco-orm-bench
"$BIN" --out "$OUT/bench-raw.json"
# Concurrency (8/32/128 tasks on one pool, b1-b4) and a 1,000-row bulk insert: loco-orm vs raw sqlx.
"$BIN" --extra --out "$OUT/bench-extra.json" >/dev/null
python3 loco-orm-bench/compile_time.py --runs "${COMPILE_RUNS:-3}" --out "$OUT/compile-time.json" >/dev/null
python3 - "$OUT" <<'PY'
import json, os, sys
out = sys.argv[1]
raw = json.load(open(f"{out}/bench-raw.json"))
ct = json.load(open(f"{out}/compile-time.json"))
res = {"ratio": {}}
for dialect, d in raw["results"].items():
    ops = {}
    for contender, per_op in d["medians"].items():
        for op, us in per_op.items():
            ops.setdefault(op, {})[contender] = round(us, 2)
    res[dialect] = ops
    res["ratio"][dialect] = {op: round(c["loco-orm"] / c["sqlx"], 3) for op, c in ops.items() if "loco-orm" in c and "sqlx" in c}
res["compile_time_s"] = ct["build_seconds_median"]
mem = next((int(l.split()[1]) for l in open("/proc/meminfo") if l.startswith("MemTotal")), 0)
res["machine"] = {"cores": os.cpu_count(), "mem": f"{mem/1048576:.1f} GiB"}
res["unit"] = raw["unit"]
res["extra"] = json.load(open(f"{out}/bench-extra.json"))
json.dump(res, open(f"{out}/bench.json", "w"), indent=2)
print(json.dumps(res["ratio"], indent=1), "compile_time_s", res["compile_time_s"])
PY

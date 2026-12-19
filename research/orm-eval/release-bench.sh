#!/bin/bash
# Release benchmark: loco-orm vs raw sqlx, SQLite + Postgres, find/list/insert/update (b1-b4) and the c-cells.
# usage: research/orm-eval/release-bench.sh [PASSES=3]   (run from a checkout of the release SHA)
# Needs a local Postgres with role orm/orm; creates and drops DB orm_release_bench. Output: $OUT/table.md
set -euo pipefail
ROOT=$(git rev-parse --show-toplevel); PASSES=${1:-3}
OUT=${OUT:-/tmp/release-bench-$(git rev-parse --short HEAD)}; T=${CARGO_TARGET_BASE:-/tmp/release-bench-target}
mkdir -p "$OUT"; export BENCH_RAW_TUNED=1 BENCH_POOL_CHECK=off
cd "$ROOT/research/orm-eval"
CARGO_TARGET_DIR=$T/loco cargo +1.98 build -q --release --manifest-path loco-orm/Cargo.toml --bin bench
CARGO_TARGET_DIR=$T/raw cargo +1.98 build -q --release --manifest-path sqlx-raw/Cargo.toml --bin bench --bin bench_pg --bin bench_extra --bin bench_direct
L=$T/loco/release/bench; R=$T/raw/release
PG=postgres://orm:orm@localhost/orm_release_bench
psql() { PGPASSWORD=orm command psql -h localhost -U orm -d postgres -qtAc "$1" >/dev/null; }
for p in $(seq "$PASSES"); do
  rm -f "$OUT"/w.db*; export BENCH_BACKEND=sqlite BENCH_SQLITE=$OUT/w.db
  taskset -c 0 $L > "$OUT/sqlite_loco_b.$p" 2>&1;  rm -f "$OUT"/w.db*
  taskset -c 0 $R/bench > "$OUT/sqlite_raw_b.$p" 2>&1; rm -f "$OUT"/w.db*
  BENCH_MODE=extra taskset -c 0 $L > "$OUT/sqlite_loco_c.$p" 2>&1; rm -f "$OUT"/w.db*
  BENCH_MODE=extra taskset -c 0 $R/bench_extra > "$OUT/sqlite_raw_c.$p" 2>&1
  rm -f "$OUT"/w.db*; BENCH_SQLITE=$OUT/w.db taskset -c 0 $R/bench_direct > "$OUT/sqlite_direct_b.$p" 2>&1; rm -f "$OUT"/w.db*
  psql "drop database if exists orm_release_bench"; psql "create database orm_release_bench"
  export BENCH_BACKEND=postgres BENCH_PG_URL=$PG
  $L > "$OUT/pg_loco_b.$p" 2>&1;  $R/bench_pg > "$OUT/pg_raw_b.$p" 2>&1
  BENCH_MODE=extra $L > "$OUT/pg_loco_c.$p" 2>&1; BENCH_MODE=extra $R/bench_extra > "$OUT/pg_raw_c.$p" 2>&1
done
psql "drop database if exists orm_release_bench"
python3 - "$OUT" "$PASSES" > "$OUT/table.md" <<'P'
import sys, json, statistics as st, re
out, n = sys.argv[1], int(sys.argv[2])
def load(f):
    t = open(f).read(); i = t.index('{\n'); d = json.JSONDecoder().raw_decode(t[i:])[0]
    return {k: v for k, v in d.items() if isinstance(v, (int, float))}
def med(be, who, kind):
    runs = [load(f"{out}/{be}_{who}_{kind}.{p}") for p in range(1, n + 1)]
    return {k: st.median(r[k] for r in runs) for k in runs[0]}
key = lambda k: k.split('_')[0]
print("SQLite note: raw sqlx has loco's connection settings (pragmas, statement cache 100, busy timeout 5s, pool 32, row buffer 50, no ping) but not loco's own-connection reads (driver/sqlite.rs, P1): multi-row/find reads run on the calling thread, raw sqlx's cross the worker thread. SQLite read ratios against raw sqlx measure that architecture, not tuning; the direct column (plain C API, one thread, reused prepared statements, same pragmas, values copied to owned Rust values, no chrono parse) is the engine yardstick for b1-b5.\n")
print("| backend | cell | loco-orm us | raw sqlx us | loco/raw sqlx (<1 = loco faster) | direct SQLite C API us | loco/direct (<1 = loco faster) |\n|---|---|---|---|---|---|---|")
direct = med("sqlite", "direct", "b")
dk = {key(k): v for k, v in direct.items()}
for be in ("sqlite", "pg"):
    for kind in ("b", "c"):
        l, r = med(be, "loco", kind), med(be, "raw", kind)
        rk = {key(k): v for k, v in r.items()}
        for k, v in l.items():
            if 'hooked' in k or key(k) not in rk: continue
            d = dk.get(key(k)) if be == "sqlite" and kind == "b" else None
            print(f"| {be} | {k} | {v:,.1f} | {rk[key(k)]:,.1f} | {v / rk[key(k)]:.2f}x | " + (f"{d:,.1f} | {v / d:.2f}x |" if d else "- | - |"))
P
echo "table: $OUT/table.md"

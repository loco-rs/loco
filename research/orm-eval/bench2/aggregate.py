#!/usr/bin/env python3
"""Turn bench2/results/<date>/*.json into the markdown tables of RESULTS.md.

usage: python3 -I aggregate.py results/<date> > tables.md
Cell = mean of the passes (us/op); `spread` = |pass1-pass2| / mean, so noisy cells are visible.
Ratio = stack / sqlx-raw (same backend, same pinning, pool ping at the stack's default).
"""
import glob, json, os, sys
from collections import defaultdict

d = sys.argv[1]
STACKS = ["sqlx-raw", "sqlx-raw-nocheck", "loco-orm", "sea-orm", "sea-orm-nocheck", "laravel", "activerecord", "activerecord-yjit"]
LABEL = {"sqlx-raw": "sqlx 0.9.1 (raw)", "sqlx-raw-nocheck": "sqlx raw, pool ping off", "loco-orm": "loco-orm",
         "sea-orm": "SeaORM 2.0.4", "sea-orm-nocheck": "SeaORM, pool ping off", "laravel": "Laravel for Rust",
         "activerecord": "ActiveRecord 8.1.4.1, YJIT off", "activerecord-yjit": "ActiveRecord 8.1.4.1, YJIT on"}
BENCH = [("b1_find_by_pk", "b1 find by pk"), ("b2_list_100", "b2 list 100"), ("b3_insert", "b3 insert"),
         ("b4_update_one_column", "b4 update"), ("b5_eager_100_users_posts", "b5 eager 100x10")]

data = defaultdict(list)  # (stack, backend, pin) -> [json per pass]
conc = defaultdict(list)
for f in sorted(glob.glob(os.path.join(d, "*.json"))):
    name = os.path.basename(f)[:-5]
    parts = name.split(".")
    if len(parts) != 4:
        continue
    stack, backend, pin, _ = parts
    try:
        j = json.load(open(f))
    except Exception:
        continue
    (conc if pin == "concurrent" else data)[(stack, backend, pin)].append(j)

def mean(xs): return sum(xs) / len(xs)
def fmt(v): return f"{v:,.0f}" if v >= 100 else f"{v:,.1f}"

out = []
for backend in ["sqlite", "postgres"]:
    for pin in ["pinned", "unpinned"]:
        if not any(k[1] == backend and k[2] == pin for k in data):
            continue
        out.append(f"\n#### {backend} — {'pinned to one core (`taskset -c 0`)' if pin == 'pinned' else 'unpinned (4 vCPU)'} — µs/op, ratio vs raw sqlx in brackets\n")
        out.append("| stack | " + " | ".join(b[1] for b in BENCH) + " |")
        out.append("|---|" + "---:|" * len(BENCH))
        base = {}
        for key, _ in BENCH:
            runs = data.get(("sqlx-raw", backend, pin), [])
            if runs: base[key] = mean([r[key] for r in runs])
        for s in STACKS:
            runs = data.get((s, backend, pin))
            if not runs:
                continue
            cells = []
            for key, _ in BENCH:
                vals = [r[key] for r in runs if key in r]
                if not vals: cells.append("n/a"); continue
                m = mean(vals)
                spread = (max(vals) - min(vals)) / m * 100 if len(vals) > 1 else 0
                ratio = f" ({m / base[key]:.2f}×)" if key in base else ""
                cells.append(f"{fmt(m)}{ratio}" + (f" ±{spread:.0f}%" if spread >= 10 else ""))
            out.append(f"| {LABEL[s]} | " + " | ".join(cells) + " |")

out.append("\n#### Concurrency — postgres, b1 from N tasks/threads, pool of 32, ops/s (higher is better; ratio vs raw sqlx)\n")
out.append("| stack | N=1 | N=8 | N=32 |")
out.append("|---|---:|---:|---:|")
cb = {}
for k in ("1", "8", "32"):
    runs = conc.get(("sqlx-raw", "postgres", "concurrent"), [])
    if runs: cb[k] = mean([r["concurrent_b1_ops_per_s"][k] for r in runs])
for s in STACKS:
    runs = conc.get((s, "postgres", "concurrent"))
    if not runs: continue
    cells = []
    for k in ("1", "8", "32"):
        vals = [r["concurrent_b1_ops_per_s"][k] for r in runs]
        m = mean(vals)
        sp = (max(vals) - min(vals)) / m * 100 if len(vals) > 1 else 0
        cells.append(f"{m:,.0f}" + (f" ({m / cb[k]:.2f}×)" if k in cb else "") + (f" ±{sp:.0f}%" if sp >= 10 else ""))
    out.append(f"| {LABEL[s]} | " + " | ".join(cells) + " |")
print("\n".join(out))

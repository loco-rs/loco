#!/usr/bin/env python3
"""Median-of-passes table from pg-table.sh output. Usage: pg-table.py OUTDIR"""
import json, glob, re, sys, statistics as st
d = sys.argv[1]
def load(pat):
    out = {}
    for f in sorted(glob.glob(f"{d}/{pat}")):
        j = json.load(open(f))
        for k, v in j.items():
            m = re.match(r"^(b[1-5]|c(?:[1-9]|1[01]))_", k)
            if m and isinstance(v, (int, float)) and not k.endswith("_us") and "variant" not in k and "hooked" not in k:
                out.setdefault(m.group(1), []).append(v)
    return out
rows = {}
for tag, name in (("lo", "loco-orm"), ("sq", "raw sqlx"), ("se", "SeaORM")):
    r = {}
    for pre in ("b", "c"):
        for k, v in load(f"{pre}_{tag}_*.json").items(): r[k] = v
    rows[name] = r
ops = [f"b{i}" for i in range(1, 6)] + [f"c{i}" for i in range(1, 12)]
print("| op | loco-orm | raw sqlx | SeaORM | loco/raw |\n|---|---|---|---|---|")
for o in ops:
    cells = []; med = {}
    for n in rows:
        v = rows[n].get(o)
        if v: med[n] = st.median(v); cells.append(" / ".join(f"{x:.0f}" for x in v) + f" (m {med[n]:.0f})")
        else: cells.append("-")
    ratio = f"{med['loco-orm']/med['raw sqlx']:.2f}" if "loco-orm" in med and "raw sqlx" in med else "-"
    print(f"| {o} | " + " | ".join(cells) + f" | {ratio} |")

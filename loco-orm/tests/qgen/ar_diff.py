#!/usr/bin/env python3
"""ActiveRecord leg of the random query tests: diff loco's dumped answers against ar_check.rb's.
usage: ar_diff.py dump.json ar.json   (exit 0 = no differences)"""
import json, sys
d = json.load(open(sys.argv[1])); ar = json.load(open(sys.argv[2]))
bad = total = 0
for dialect, rows in ar.items():
    for r in rows:
        tr = d["trees"][r["n"]]
        loco = tr[dialect]
        total += 1
        for k in ("ids", "not", "ord", "count", "grouped", "b_nl", "s_nf"):
            if loco[k] != r[k]:
                bad += 1
                print(f"DIFF {dialect} tree {r['n']} {k}: loco={loco[k]} ar={r[k]}\n  p={json.dumps(tr['p'])}")
                break
print(f"{total} (tree, dialect) pairs compared, {bad} differ")
sys.exit(1 if bad else 0)

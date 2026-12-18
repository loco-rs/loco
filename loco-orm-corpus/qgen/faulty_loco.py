#!/usr/bin/env python3
"""Self-test shim: runs the real qgen-loco on a deliberately wrong tree, as a defect in the ORM would.
usage: faulty_loco.py <db>   (mode in $QGEN_FAULT)"""
import json, os, subprocess, sys
mode = os.environ["QGEN_FAULT"]
def mut(f):
    if isinstance(f, list): return [mut(x) for x in f]
    if not isinstance(f, dict): return f
    out = {}
    for k, v in f.items():
        if mode == "ge_as_gt" and k == "cmp" and v["op"] == "ge": v = {**v, "op": "gt"}
        if mode == "null_flip" and k == "null": v = {**v, "is": not v["is"]}
        if mode == "not_dropped" and k == "not": return mut(v)
        if mode == "in_first_dropped" and k == "in" and v["vals"]: v = {**v, "vals": v["vals"][1:]}
        out[k] = mut(v) if isinstance(v, (dict, list)) else v
    return out
def mtree(t):
    t = dict(t)
    if "where" in t: t["where"] = mut(t["where"])
    if mode == "limit_off_by_one" and t.get("limit"): t["limit"] += 1
    if mode == "offset_ignored": t.pop("offset", None)
    return t
real = os.environ.get("QGEN_REAL", "/var/tmp/uit/debug/qgen-loco")
data = "".join(json.dumps(mtree(json.loads(l))) + "\n" for l in sys.stdin if l.strip())
sys.stdout.write(subprocess.run([real, sys.argv[1]], input=data, capture_output=True, text=True).stdout)

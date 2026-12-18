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
        if mode == "missing_as_exists" and k == "rel" and isinstance(v, dict) and v.get("kind") == "missing": v = {**v, "kind": "exists"}
        if mode == "insub_neg_dropped" and k == "insub" and isinstance(v, dict) and v.get("neg"): v = {**v, "neg": False}
        if mode == "ts_cmp_negated" and k == "cmp" and v["col"] == "published_at": return {"not": {"cmp": v}}
        if mode == "enum_eq_swapped" and k == "cmp" and v["col"] == "status" and v["op"] in ("eq", "ne"): v = {**v, "op": "ne" if v["op"] == "eq" else "eq"}
        if mode == "in_first_dropped" and k == "in" and v["vals"]: v = {**v, "vals": v["vals"][1:]}
        out[k] = mut(v) if isinstance(v, (dict, list)) else v
    return out
def mstep(x):
    x = dict(x)
    if x["w"] == "tx":
        x["steps"] = [mstep(y) for y in x["steps"]]
        if mode == "rollback_commits" and x["end"] == "rollback": x["end"] = "commit"
        return x
    if "where" in x: x["where"] = mut(x["where"])
    if mode == "destroy_as_delete" and x["w"] == "destroy": x["w"] = "delete"
    if mode == "reassign_target_shifted" and x["w"] == "reassign" and isinstance(x["to"], int): x["to"] = x["to"] % 24 + 1
    if mode == "update_drops_set" and x["w"] == "update" and len(x["set"]) > 1: x["set"] = dict(list(x["set"].items())[:-1])
    if mode == "inc_off_by_one" and x["w"] == "update":
        x["set"] = {c: ({"inc": v["inc"] + 1} if isinstance(v, dict) else v) for c, v in x["set"].items()}
    return x
def mtree(t):
    t = dict(t)
    if "seq" in t: t["seq"] = [mstep(x) for x in t["seq"]]
    if "where" in t: t["where"] = mut(t["where"])
    if mode == "limit_off_by_one" and t.get("limit"): t["limit"] += 1
    if mode == "keyset_dir_ignored" and t.get("op") == "keyset": t["dir"] = "asc"
    if mode == "agg_fn_swapped" and t.get("op") in ("agg", "gagg"): t["fn"] = {"min": "max", "max": "min", "sum": "max", "avg": "min"}[t["fn"]]
    if mode == "agg_having_dropped" and t.get("op") == "gagg": t.pop("having", None)
    if mode == "join_left_as_inner" and t.get("join"): t["join"] = {**t["join"], "kind": "inner"}
    if mode == "offset_ignored": t.pop("offset", None)
    return t
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qgen
real = qgen.binary("QGEN_REAL")
data = "".join(json.dumps(mtree(json.loads(l))) + "\n" for l in sys.stdin if l.strip())
sys.stdout.write(subprocess.run([real, sys.argv[1]], input=data, capture_output=True, text=True).stdout)

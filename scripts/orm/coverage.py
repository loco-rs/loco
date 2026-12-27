#!/usr/bin/env python3
"""Maturity-space coverage (KPI 12, PLAN §5A.2).

Joins execution traces with maturity/taxonomy.toml and applicability.toml and
writes state/maturity/coverage.json. Levels: 1-way (every value of every axis),
2-way (every pair of values from two different axes), 3-way designated (F×D×S).
A cell is covered when at least one trace line that touched it has outcome
"pass"; it is applicable unless an [[exclude]] rule matches it.

Trace line: {"run", "step", "F": [..], "D": "sqlite", "S": [..], "C": [..], "E": "none",
             "A": "saas", "outcome": "pass"|"fail"}   (scalars or lists on any axis)
Exclude rule: [[exclude]] with one or more axis keys (value or list of values) and
  reason = dialect-lacks-feature | shape-meaningless | fault-not-injectable | context-not-applicable
A rule excludes every cell that has all of its axes with matching values, so a
rule on F alone removes that F value at every level; a rule on F and D removes
the pair and the F×D×S triples containing it.

With a [pairs] table in applicability.toml (the real maturity space), applicability follows each
pair's mode (cross / facet / declared / uses / carrier) exactly as maturity/tools/count.py does.

  coverage.py [--taxonomy F] [--applicability F] [--traces PATH ...] [--out F]
  coverage.py --self-test
"""
import argparse
import collections
import fnmatch
import itertools
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ormlib as O  # noqa: E402

AXES = "FDSCEA"
REASONS = {"dialect-lacks-feature", "shape-meaningless", "fault-not-injectable", "context-not-applicable"}
MAT = f"{O.L}/loco-orm-corpus/maturity"
OUT = f"{O.STATE}/maturity/coverage.json"


def as_list(v):
    return [] if v is None else list(v) if isinstance(v, (list, tuple)) else [v]


def load_rules(path):
    rules, errs = [], []
    for i, r in enumerate(O.load_toml(path).get("exclude", []) if path and os.path.exists(path) else []):
        if r.get("reason") not in REASONS:
            errs.append(f"exclude #{i + 1}: reason {r.get('reason')!r} is not in the closed list")
        keys = {a: set(as_list(r[a])) for a in AXES if a in r}
        if not keys:
            errs.append(f"exclude #{i + 1}: names no axis")
            continue
        rules.append(keys)
    return rules, errs


def excluded(cell, rules):
    """cell: tuple of (axis, value) pairs."""
    d = dict(cell)
    return any(all(a in d and d[a] in vs for a, vs in r.items()) for r in rules)


# ---- applicability with [pairs] modes (the same rules as loco-orm-corpus/maturity/tools/count.py,
# the reference implementation; the two must give the same totals) --------------------------------
DIA = ["sqlite", "postgres"]


def need(cond, *msg):
    if not cond:
        raise ValueError(" ".join(str(m) for m in msg))


def is_pairs_space(tax, app):
    return "facet_alias" in tax and "pairs" in app


def build_space(T, A):
    """(V, applicable) for a taxonomy with value tables and an applicability file with [pairs].
    V[axis] maps full value id -> attributes; applicable(pair, x, y) -> (True|False|None, reason),
    None meaning the cell waits for a pending app."""
    alias, facets = T["facet_alias"], set(T["facets"])
    V = {ax: {f"{ax}.{k}": dict(v) for k, v in T[ax]["values"].items()} for ax in "FDCEA"}
    V["S"] = {"S." + s["id"]: dict(s) for s in T["S"]}
    for i, v in V["F"].items():
        e = set()
        for f in v["in"]:
            e |= set(alias.get(f, [f]))
        if v["op"] != "type":
            e.add("ident")
        need(e <= facets, i, e - facets)
        v["in"] = sorted(e)
    for i, v in V["S"].items():
        need(set(v["facets"]) <= facets, i)
        need(v["members"] and v["expect"], i)

    def sel(ax, lst):
        out = set()
        for s in lst:
            a, rest = s[0], s[2:]
            need(a == ax, ax, s)
            if s[1] == ":":
                if rest == "*":
                    out |= set(V[ax])
                    continue
                need(rest[0] == "@", s)
                kv = rest[1:].split("=", 1)
                for i, v in V[ax].items():
                    x = v.get(kv[0])
                    ok = bool(x) if len(kv) == 1 else ((kv[1] in x) if isinstance(x, list) else x == kv[1])
                    if ok:
                        out.add(i)
            else:
                m = [i for i in V[ax] if fnmatch.fnmatchcase(i, s)]
                need(m, "selector matches nothing", s)
                out |= set(m)
        return out

    def expand(r):
        a, b = r["axes"]
        xs = sel(a, r["a"]) - sel(a, r.get("a_not", []))
        ys = sel(b, r["b"]) - sel(b, r.get("b_not", []))
        return {(x, y) for x in xs for y in ys}

    EX, AL = collections.defaultdict(dict), collections.defaultdict(set)
    for r in A.get("exclude", []):
        need(r["reason"] in A["reasons"], "exclude", r.get("id"), "reason", r["reason"], "is not in the closed list")
        for p in expand(r):
            EX["".join(r["axes"])].setdefault(p, (r["id"], r["reason"]))
    for r in A.get("allow", []):
        AL["".join(r["axes"])] |= expand(r)
    pend = {i for i, v in V["A"].items() if v.get("pending")}
    core, bc, bf = set(T["A"]["core_groups"]), T["A"]["base_contexts"], T["A"]["base_faults"]

    def dset(ax, i):
        return {i[2:]} if ax == "D" else set(V[ax][i].get("d", DIA))

    def applicable(pair, x, y):
        a, b = pair
        mode, dr = A["pairs"][pair]["mode"], A["pairs"][pair].get("default_reason")
        if "A" in pair and pair != "DA" and y in pend:
            return None, "pending"
        if (x, y) in EX[pair]:
            return False, EX[pair][(x, y)][1]
        if a in "DSCE" and b in "DSCE" and not (dset(a, x) & dset(b, y)):
            return False, "dialect-disjoint"
        if mode == "cross":
            return True, None
        if mode == "facet":
            return (True, None) if set(V["F"][x]["in"]) & set(V["S"][y]["facets"]) else (False, dr)
        if mode == "uses":
            return (True, None) if x.split(".")[1] in core | set(V["A"][y]["uses"]) else (False, dr)
        if mode == "carrier":
            return (True, None) if set(V["S"][x].get("requires", [])) <= set(V["A"][y]["has"]) else (False, dr)
        if pair == "FE":
            ok = (y[2:] in V["F"][x].get("faults", [])) or (x, y) in AL[pair]
        elif pair == "CA":
            ok = x[2:] in bc + V["A"][y]["contexts"]
        elif pair == "EA":
            ok = x[2:] in bf + V["A"][y]["faults"]
        else:
            ok = (x, y) in AL[pair]
        return (True, None) if ok else (False, dr)

    return V, applicable


def pairs_levels(V, applicable, lines):
    """Levels 1/2/3 for a [pairs] space. 1-way: every value. 2-way: every value pair of an axis
    pair, applicable per its mode (pending-app cells are neither). 3-way: F x D x S, applicable
    when F x D, D x S and F x S all are and F is not Unsupported on that dialect."""
    covered = passed_cells(lines)
    order = AXES
    app2 = {}
    for a, b in itertools.combinations(order, 2):
        app2[a + b] = {(x, y) for x in V[a] for y in V[b] if applicable(a + b, x, y)[0]}
    unsup = {(i, "D." + d) for i, v in V["F"].items() for d in v.get("unsup", [])}
    app3 = [((("F", f), ("D", d), ("S", s))) for f, s in sorted(app2["FS"]) for d in V["D"]
            if (f, d) not in unsup and (d, s) in app2["DS"]]
    cl = {
        1: ([((a, v),) for a in order for v in V[a]], [((a, v),) for a in order for v in V[a]]),
        2: ([((a, x), (b, y)) for a, b in itertools.combinations(order, 2) for x in V[a] for y in V[b]],
            [((a, x), (b, y)) for a, b in itertools.combinations(order, 2) for x, y in sorted(app2[a + b])]),
        3: ([(("F", f), ("D", d), ("S", s)) for f in V["F"] for d in V["D"] for s in V["S"]], app3),
    }
    out = {}
    for lv, (cells, appl) in cl.items():
        hit = [c for c in appl if c in covered[lv]]
        missing = sorted(set(appl) - set(hit))[:20]
        out[str(lv)] = {"cells": len(cells), "applicable": len(appl), "covered": len(hit),
                        "missing_sample": [" × ".join(f"{a}={v}" for a, v in c) for c in missing]}
    return out


def level_cells(axes, level):
    if level == 1:
        return [((a, v),) for a in AXES for v in axes.get(a, [])]
    if level == 2:
        return [((a, va), (b, vb)) for a, b in itertools.combinations(AXES, 2)
                for va in axes.get(a, []) for vb in axes.get(b, [])]
    return [(("F", f), ("D", d), ("S", s)) for f in axes.get("F", []) for d in axes.get("D", []) for s in axes.get("S", [])]


def passed_cells(lines):
    covered = {1: set(), 2: set(), 3: set()}
    for t in lines:
        if t.get("outcome") != "pass":
            continue
        vals = {a: as_list(t.get(a)) for a in AXES}
        for a in AXES:
            covered[1].update(((a, v),) for v in vals[a])
        for a, b in itertools.combinations(AXES, 2):
            covered[2].update(((a, va), (b, vb)) for va in vals[a] for vb in vals[b])
        covered[3].update((("F", f), ("D", d), ("S", s)) for f in vals["F"] for d in vals["D"] for s in vals["S"])
    return covered


def levels(axes, rules, lines):
    covered, out = passed_cells(lines), {}
    for lv in (1, 2, 3):
        cells = level_cells(axes, lv)
        appl = [c for c in cells if not excluded(c, rules)]
        hit = [c for c in appl if c in covered[lv]]
        missing = sorted(set(appl) - set(hit))[:20]
        out[str(lv)] = {"cells": len(cells), "applicable": len(appl), "covered": len(hit),
                        "missing_sample": [" × ".join(f"{a}={v}" for a, v in c) for c in missing]}
    return out


def read_traces(paths):
    files = []
    for p in paths:
        if os.path.isdir(p):
            files += sorted(os.path.join(d, f) for d, _, fs in os.walk(p) for f in fs if f.endswith(".jsonl"))
        elif os.path.exists(p):
            files.append(p)
    return [l for f in files for l in O.read_jsonl(f)]


def compute(taxonomy, applicability, trace_paths):
    tax, app = O.load_toml(taxonomy), (O.load_toml(applicability) if applicability and os.path.exists(applicability) else {})
    if is_pairs_space(tax, app):
        V, applicable = build_space(tax, app)
        lines = read_traces(trace_paths)
        known = {a: set(V[a]) for a in AXES}
        unknown = sorted({f"{a}={v}" for t in lines for a in AXES for v in as_list(t.get(a)) if v not in known[a]})
        return {"taxonomy_version": tax.get("meta", {}).get("version"), "trace_lines": len(lines), "errors": [],
                "unknown_values": unknown, "levels": pairs_levels(V, applicable, lines)}
    version, axes = O.load_taxonomy(taxonomy)
    rules, errs = load_rules(applicability)
    lines = read_traces(trace_paths)
    known = {a: set(axes.get(a, [])) for a in AXES}
    unknown = sorted({f"{a}={v}" for t in lines for a in AXES for v in as_list(t.get(a)) if v not in known[a]})
    return {"taxonomy_version": version, "trace_lines": len(lines), "errors": errs, "unknown_values": unknown,
            "levels": levels(axes, rules, lines)}


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "coverage")
    r = compute(os.path.join(fx, "taxonomy.toml"), os.path.join(fx, "applicability.toml"), [os.path.join(fx, "traces")])
    # taxonomy: F 2, D 2, S 2, C 1, E 1, A 1 -> 10 single cells; F=upsert excluded on sqlite only as a pair
    lv = r["levels"]
    assert (lv["1"]["cells"], lv["1"]["applicable"]) == (9, 9), lv["1"]
    assert lv["1"]["covered"] == 9 and lv["1"]["missing_sample"] == [], lv["1"]
    pairs = 2 * 2 + 2 * 2 + 2 + 2 + 2 + 2 * 2 + 2 + 2 + 2 + 2 + 2 + 2 + 1 + 1 + 1
    assert lv["2"]["cells"] == pairs and lv["2"]["applicable"] == pairs - 1, lv["2"]
    assert lv["3"]["cells"] == 8 and lv["3"]["applicable"] == 6, lv["3"]
    assert "F=find × D=postgres × S=empty" in lv["3"]["missing_sample"]
    assert r["unknown_values"] == ["S=emoji"] and r["errors"] == ["exclude #2: reason 'because' is not in the closed list"]
    with tempfile.TemporaryDirectory() as tmp:
        assert compute(os.path.join(fx, "taxonomy.toml"), None, [tmp])["levels"]["1"]["covered"] == 0
    print("coverage.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--taxonomy", default=f"{MAT}/taxonomy.toml")
    ap.add_argument("--applicability", default=f"{MAT}/applicability.toml")
    ap.add_argument("--traces", nargs="*", default=[f"{O.STATE}/maturity"], help="trace .jsonl files or dirs")
    ap.add_argument("--out", default=OUT)
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    r = compute(a.taxonomy, a.applicability, a.traces)
    O.write_text(a.out, json.dumps(r, indent=1, sort_keys=True) + "\n")
    for k, v in r["levels"].items():
        print(f"{k}-way: {v['covered']}/{v['applicable']} applicable cells covered ({v['cells']} total)")
    for e in r["errors"] + [f"unknown value in traces: {u}" for u in r["unknown_values"]]:
        print(e)
    sys.exit(1 if r["errors"] or r["unknown_values"] else 0)


if __name__ == "__main__":
    main()

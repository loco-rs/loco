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
The figure is also given without MySQL (PLAN §5A.11).

  coverage.py [--taxonomy F] [--applicability F] [--traces PATH ...] [--out F]
  coverage.py --self-test
"""
import argparse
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
    version, axes = O.load_taxonomy(taxonomy)
    rules, errs = load_rules(applicability)
    lines = read_traces(trace_paths)
    known = {a: set(axes.get(a, [])) for a in AXES}
    unknown = sorted({f"{a}={v}" for t in lines for a in AXES for v in as_list(t.get(a)) if v not in known[a]})
    no_mysql = dict(axes, D=[d for d in axes.get("D", []) if d != "mysql"])
    return {"taxonomy_version": version, "trace_lines": len(lines), "errors": errs, "unknown_values": unknown,
            "levels": levels(axes, rules, lines),
            "without_mysql": levels(no_mysql, rules, [t for t in lines if "mysql" not in as_list(t.get("D"))])}


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "coverage")
    r = compute(os.path.join(fx, "taxonomy.toml"), os.path.join(fx, "applicability.toml"), [os.path.join(fx, "traces")])
    # taxonomy: F 2, D 3, S 2, C 1, E 1, A 1 -> 10 single cells; F=upsert excluded on sqlite only as a pair
    lv = r["levels"]
    assert (lv["1"]["cells"], lv["1"]["applicable"]) == (10, 10), lv["1"]
    assert lv["1"]["covered"] == 9 and lv["1"]["missing_sample"] == ["D=mysql"], lv["1"]  # mysql only in a failing line
    pairs = 2 * 3 + 2 * 2 + 2 + 2 + 2 + 3 * 2 + 3 + 3 + 3 + 2 + 2 + 2 + 1 + 1 + 1
    assert lv["2"]["cells"] == pairs and lv["2"]["applicable"] == pairs - 1, lv["2"]
    assert lv["3"]["cells"] == 12 and lv["3"]["applicable"] == 10, lv["3"]
    assert "F=find × D=postgres × S=empty" in lv["3"]["missing_sample"]
    assert r["unknown_values"] == ["S=emoji"] and r["errors"] == ["exclude #2: reason 'because' is not in the closed list"]
    wm = r["without_mysql"]
    assert wm["1"]["cells"] == 9 and wm["1"]["covered"] == 9, wm["1"]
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

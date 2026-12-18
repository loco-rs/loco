#!/usr/bin/env python3
"""Check one instrument output directory against maturity/INSTRUMENTS.md §2.

  check_instrument.py DIR [--taxonomy PATH]
  check_instrument.py --self-test

Checks result.json (required keys and types, cases_failed == findings lines), findings.jsonl
(required keys, family names, severity hints, full taxonomy ids, case files present) and
traces.jsonl (full taxonomy ids, outcome pass|fail). Exit 0 = conforms; 1 = problems, one per line.
"""
import json, os, sys, tempfile, tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
TAX = os.path.join(os.path.dirname(HERE), "taxonomy.toml")
AXES = "FDSCEA"
FAMILIES = {"qgen": {"qgen-ar", "qgen-dialect", "qgen-meta"}, "fault": {"fault", "cancel"}, "edge": {"edge"}}
RESULT = {"instrument": str, "dialect": str, "round": int, "seed": str, "version": str, "volume": dict,
          "units": int, "cases_run": int, "cases_failed": int, "seconds": (int, float), "truncated": bool}
FINDING = ("id", "instrument", "dialect", "seed", "case", "cells", "severity_hint", "summary", "replay", "case_file")


def taxonomy_ids(path):
    t = tomllib.load(open(path, "rb"))
    return {f"{ax}.{k}" for ax in "FDCEA" for k in t[ax]["values"]} | {"S." + s["id"] for s in t["S"]}


def jsonl(path, errs):
    out = []
    if not os.path.exists(path):
        return out
    for n, line in enumerate(open(path, encoding="utf-8"), 1):
        if not line.strip():
            continue
        try:
            out.append((n, json.loads(line)))
        except json.JSONDecodeError as e:
            errs.append(f"{os.path.basename(path)}:{n}: not JSON ({e})")
    return out


def cells_errs(where, cells, ids):
    errs = []
    if not isinstance(cells, dict):
        return [f"{where}: cells must be an object keyed by axis"]
    for ax, vals in cells.items():
        if ax not in AXES:
            errs.append(f"{where}: unknown axis {ax}")
            continue
        for v in vals if isinstance(vals, list) else [vals]:
            if v not in ids:
                errs.append(f"{where}: {v!r} is not a full taxonomy id")
    return errs


def check(d, ids):
    errs = []
    rp = os.path.join(d, "result.json")
    try:
        r = json.load(open(rp, encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as e:
        return [f"result.json: {e}"]
    for k, ty in RESULT.items():
        if k not in r:
            errs.append(f"result.json: missing {k}")
        elif not isinstance(r[k], ty) or (ty is int and isinstance(r[k], bool)):
            errs.append(f"result.json: {k} has type {type(r[k]).__name__}")
    name = r.get("instrument")
    if name not in FAMILIES:
        errs.append(f"result.json: instrument {name!r} is not one of {sorted(FAMILIES)}")
    if r.get("dialect") not in ("sqlite", "postgres"):
        errs.append(f"result.json: dialect {r.get('dialect')!r}")
    findings = jsonl(os.path.join(d, "findings.jsonl"), errs)
    if isinstance(r.get("cases_failed"), int) and r["cases_failed"] != len(findings):
        errs.append(f"result.json: cases_failed {r['cases_failed']} but findings.jsonl has {len(findings)} lines")
    seen = set()
    for n, f in findings:
        w = f"findings.jsonl:{n}"
        errs += [f"{w}: missing {k}" for k in FINDING if k not in f]
        if f.get("id") in seen:
            errs.append(f"{w}: duplicate id {f.get('id')}")
        seen.add(f.get("id"))
        if name in FAMILIES and f.get("instrument") not in FAMILIES[name]:
            errs.append(f"{w}: instrument {f.get('instrument')!r} is not a {name} family ({sorted(FAMILIES[name])})")
        if f.get("severity_hint") not in ("S1", "S2", "S3"):
            errs.append(f"{w}: severity_hint {f.get('severity_hint')!r}")
        errs += cells_errs(w, f.get("cells", {}), ids)
        cf = f.get("case_file")
        if cf and not os.path.isfile(os.path.join(d, cf)):
            errs.append(f"{w}: case_file {cf} not in DIR")
    traces = jsonl(os.path.join(d, "traces.jsonl"), errs)
    if not traces:
        errs.append("traces.jsonl: missing or empty")
    for n, t in traces:
        w = f"traces.jsonl:{n}"
        errs += [f"{w}: missing {k}" for k in ("run", "step", "outcome") if k not in t]
        if t.get("outcome") not in ("pass", "fail"):
            errs.append(f"{w}: outcome {t.get('outcome')!r}")
        errs += cells_errs(w, {a: t[a] for a in AXES if a in t}, ids)
    return errs


def self_test():
    ids = taxonomy_ids(TAX)
    with tempfile.TemporaryDirectory() as d:
        os.makedirs(os.path.join(d, "cases"))
        open(os.path.join(d, "cases", "0001.json"), "w").write("{}")
        res = {"instrument": "qgen", "dialect": "sqlite", "round": 1, "seed": "00" * 8, "version": "t",
               "volume": {}, "units": 2, "cases_run": 2, "cases_failed": 1, "seconds": 0.5, "truncated": False}
        json.dump(res, open(os.path.join(d, "result.json"), "w"))
        f = {"id": "q-1", "instrument": "qgen-ar", "dialect": "sqlite", "seed": "00" * 8, "case": 1,
             "cells": {"F": ["F.find.first"], "D": ["D.sqlite"]}, "severity_hint": "S1", "summary": "x",
             "replay": "run --replay cases/0001.json", "case_file": "cases/0001.json"}
        open(os.path.join(d, "findings.jsonl"), "w").write(json.dumps(f) + "\n")
        tr = [{"run": "round-1", "step": "q-0", "F": ["F.find.first"], "D": ["D.sqlite"], "outcome": "pass"},
              {"run": "round-1", "step": "q-1", "F": ["F.find.first"], "D": ["D.sqlite"], "outcome": "fail"}]
        open(os.path.join(d, "traces.jsonl"), "w").write("".join(json.dumps(t) + "\n" for t in tr))
        assert check(d, ids) == [], check(d, ids)
        f.update(instrument="edge", cells={"F": ["find.first"]})
        open(os.path.join(d, "findings.jsonl"), "a").write(json.dumps({**f, "id": "q-2"}) + "\n")
        e = check(d, ids)
        assert any("cases_failed 1 but" in x for x in e), e
        assert any("not a qgen family" in x for x in e), e
        assert any("'find.first' is not a full taxonomy id" in x for x in e), e
    print("ok")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    args = sys.argv[1:]
    tax = TAX
    if "--taxonomy" in args:
        i = args.index("--taxonomy")
        tax = args[i + 1]
        del args[i:i + 2]
    if len(args) != 1:
        sys.exit(__doc__)
    errs = check(args[0], taxonomy_ids(tax))
    for e in errs:
        print(e)
    print(f"{args[0]}: {'conforms' if not errs else f'{len(errs)} problems'}")
    sys.exit(1 if errs else 0)


if __name__ == "__main__":
    main()

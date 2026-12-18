#!/usr/bin/env python3
"""Proposed round.toml volumes from one or more calibration rounds (round.sh --calibrate).

Reads steps.jsonl (and calibration.json) of each round dir given, plus round.toml, and prints a
proposal. It never edits round.toml: the numbers go to the coordinator, who sets and freezes them.

Model:
- Steps 1-4 must fit in [budget].max_hours, with --margin headroom (default 0.8 of it).
- Fixed cost: step 1 (corpus, its data seeds and seed check) and step 4 (edge, whose matrix is
  "every applicable cell", not a number). Their measured seconds are taken as they are.
- Scalable: qgen and fault. Each volume key marked `# calibrate` in their section scales
  linearly with seconds (units = qgen trees + sequences, fault row repeats + schedules), so one
  factor k = (budget - fixed) / (measured scalable seconds) applies to the count keys of both. Shape
  keys (max_tree_depth, max_write_sequence_len, rss_ceiling_mib) are not volumes and are kept.
- round.sh also gives each instrument/dialect leg max_hours / 7 (--budget-seconds) and the
  instrument truncates there, so each instrument's k is capped at margin * leg / its slowest
  dialect. This cap usually binds before the total does.
- An instrument with no measurement (missing, or failed without units) is reported as not
  measured; its draft numbers stay, and its draft time is unknown, so the proposal says the
  budget check is incomplete.
- When several round dirs are given, the newest measurement per instrument/dialect wins (later
  arguments are newer), so a rerun of only qgen and fault updates just those.

  calibrate.py ROUND_DIR [ROUND_DIR ...] [--round-toml F] [--margin 0.8] [--json]
  calibrate.py --self-test
"""
import argparse
import json
import math
import os
import sys
import tempfile
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
MAT = os.path.dirname(HERE)
FIXED = ("corpus", "corpus-seed-check", "corpus-data-seeds", "edge")
SCALABLE = {"qgen": ("read_trees_per_dialect", "write_sequences_per_dialect"),
            "fault": ("repeats_per_row", "random_schedules_per_dialect")}


def load_steps(dirs):
    """{(instrument, dialect): step record} for steps 1-4, newest dir wins."""
    out = {}
    for d in dirs:
        for line in open(os.path.join(d, "steps.jsonl")):
            r = json.loads(line)
            if 1 <= int(r["step"]) <= 4:
                out[(r["instrument"], r["dialect"])] = r
    return out


def propose(steps, toml, margin):
    budget = float(toml["budget"]["max_hours"]) * 3600 * margin
    fixed = sum(r["seconds"] for (i, _), r in steps.items() if i in FIXED)
    measured, unmeasured = {}, []
    for inst in SCALABLE:
        for d in toml["meta"]["dialects"]:
            r = steps.get((inst, d))
            if r and r["status"] in ("pass", "fail") and r["units"] and r["seconds"]:
                measured[(inst, d)] = r
            else:
                unmeasured.append(f"{inst}/{d}" + (f" ({r['status']}, rc {r['rc']})" if r else " (no step)"))
    scal = sum(r["seconds"] for r in measured.values())
    k = (budget - fixed) / scal if scal else None
    leg = float(toml["budget"]["max_hours"]) * 3600 / 7 * margin
    keys, kinst = {}, {}
    for inst, names in SCALABLE.items():
        secs = [r["seconds"] for (i, _), r in measured.items() if i == inst]
        if not secs:
            continue
        ki = min(k, leg / max(secs)) if k is not None else None
        kinst[inst] = round(ki, 3) if ki is not None else None
        for n in names:
            cur = toml[inst][n]
            # Scale per dialect volume by the same k; the slower dialect sets the floor of a key
            # that applies to both, so the round fits on either.
            keys[f"{inst}.{n}"] = {"draft": cur, "proposed": max(1, math.floor(cur * ki)) if ki and ki > 0 else None}
    return {"budget_seconds": round(budget), "fixed_seconds": fixed, "scalable_seconds": scal,
            "factor": round(k, 3) if k is not None else None, "leg_seconds": round(leg),
            "instrument_factor": kinst, "keys": keys,
            "unmeasured": unmeasured, "complete": not unmeasured,
            "over_budget_fixed": fixed > budget,
            "per_step": {f"{i}/{d}": {"status": r["status"], "seconds": r["seconds"], "units": r["units"]}
                         for (i, d), r in sorted(steps.items())}}


def show(p):
    print(f"budget (steps 1-4, with margin): {p['budget_seconds']} s")
    for k, v in p["per_step"].items():
        print(f"  {k:28} {v['status']:8} {v['seconds']:>7} s {v['units']:>9} units")
    print(f"fixed (corpus + edge): {p['fixed_seconds']} s; scalable measured: {p['scalable_seconds']} s")
    if p["over_budget_fixed"]:
        print("fixed cost alone exceeds the budget: max_hours or the corpus/edge scope must change")
    if p["factor"] is None:
        print("no scalable instrument measured: no volume proposal")
    else:
        print(f"total-budget factor k = {p['factor']}; per-leg cap {p['leg_seconds']} s; "
              f"per-instrument k = {p['instrument_factor']}")
        for n, v in p["keys"].items():
            print(f"  {n} = {v['proposed']}   (draft {v['draft']})")
    for u in p["unmeasured"]:
        print(f"not measured: {u}; draft kept, budget check incomplete")


def self_test():
    toml = {"meta": {"dialects": ["sqlite", "postgres"]}, "budget": {"max_hours": 1},
            "qgen": {"read_trees_per_dialect": 1000, "write_sequences_per_dialect": 100},
            "fault": {"repeats_per_row": 3, "random_schedules_per_dialect": 200}}
    with tempfile.TemporaryDirectory() as tmp:
        a, b = os.path.join(tmp, "a"), os.path.join(tmp, "b")
        os.makedirs(a)
        os.makedirs(b)
        rec = lambda s, i, d, st, sec, u: json.dumps({"step": s, "instrument": i, "dialect": d, "status": st,
                                                       "rc": 0, "seconds": sec, "units": u})
        open(os.path.join(a, "steps.jsonl"), "w").write("\n".join([
            rec(1, "corpus", "sqlite", "pass", 600, 202), rec(1, "corpus", "postgres", "pass", 600, 202),
            rec(2, "qgen", "sqlite", "fail", 0, 0), rec(4, "edge", "sqlite", "pass", 300, 2000),
            rec(6, "traces", "all", "pass", 9999, 0)]) + "\n")
        p = propose(load_steps([a]), toml, 1.0)
        assert p["fixed_seconds"] == 1500 and p["factor"] is None and not p["complete"], p
        assert len(p["unmeasured"]) == 4 and p["keys"] == {}, p
        open(os.path.join(b, "steps.jsonl"), "w").write("\n".join([
            rec(2, "qgen", "sqlite", "pass", 500, 1100), rec(2, "qgen", "postgres", "pass", 1000, 1100),
            rec(3, "fault", "sqlite", "pass", 50, 10), rec(3, "fault", "postgres", "pass", 50, 10)]) + "\n")
        p = propose(load_steps([a, b]), toml, 1.0)
        # budget 3600, fixed 1500, scalable 1600 -> k = 2100/1600 = 1.3125; leg cap 3600/7 = 514 s
        # binds qgen (slowest 1000 s -> 0.514) but not fault (50 s)
        assert p["complete"] and p["factor"] == 1.312, p
        assert p["instrument_factor"] == {"qgen": 0.514, "fault": 1.312}, p
        assert p["keys"]["qgen.read_trees_per_dialect"] == {"draft": 1000, "proposed": 514}, p["keys"]
        assert p["keys"]["fault.repeats_per_row"]["proposed"] == 3, p["keys"]
        toml["budget"]["max_hours"] = 0.3
        p = propose(load_steps([a, b]), toml, 1.0)
        assert p["over_budget_fixed"] and all(v["proposed"] is None for v in p["keys"].values()), p
    print("calibrate self-test: ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="*")
    ap.add_argument("--round-toml", default=os.path.join(MAT, "round.toml"))
    ap.add_argument("--margin", type=float, default=0.8)
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not a.dirs:
        ap.error("give at least one round dir")
    p = propose(load_steps(a.dirs), tomllib.load(open(a.round_toml, "rb")), a.margin)
    print(json.dumps(p, indent=2)) if a.json else show(p)
    sys.exit(0 if p["complete"] and not p["over_budget_fixed"] else 1)


if __name__ == "__main__":
    main()

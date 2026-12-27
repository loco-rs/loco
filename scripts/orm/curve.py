#!/usr/bin/env python3
"""Maturity curve (KPI 16) and the Lincoln–Petersen residual (PLAN §5A.8).

Reads maturity/bugs.jsonl (one line per distinct defect: id, round, instrument,
severity S1|S2|S3, cross = true|false|null — whether the other instrument family
also caught it on the pre-fix re-test; null = not re-tested) and appends one
line per round to state/maturity/curve.jsonl:

  {round, s1, s2, s3, n_a, n_b, m, unretested, estimate, hidden, chapman_hidden, novelty, clean}

Families: (a) oracle-diff: corpus, holdout, qgen-ar.
          (b) self-consistency: qgen-meta, qgen-dialect, edge, fault, cancel.
Other instruments (changelog-class, friction, reviewer) count toward severity
totals but not toward the estimate. Lincoln–Petersen: N = n_a·n_b/m, hidden =
N − (n_a + n_b − m); undefined when m = 0, and then the round is not clean.
Chapman's estimate ((n_a+1)(n_b+1)/(m+1) − 1) is reported alongside, for
information only (see the report: at m = 0 the plan's rule makes a round with
no defects at all unclean).

  curve.py append --round N --novelty new-app|review|none [--bugs F] [--curve F]
  curve.py show [--curve F]
  curve.py --self-test
"""
import argparse
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ormlib as O  # noqa: E402

BUGS = f"{O.L}/loco-orm-corpus/maturity/bugs.jsonl"
CURVE = f"{O.STATE}/maturity/curve.jsonl"
FAMILY_A = {"corpus", "holdout", "qgen-ar"}
FAMILY_B = {"qgen-meta", "qgen-dialect", "edge", "fault", "cancel"}
NOVELTY = ("new-app", "review", "none")


def counts(bugs):
    """(n_a, n_b, m, unretested) over the defects of the two families."""
    n_a = n_b = m = un = 0
    for b in bugs:
        fam = "a" if b["instrument"] in FAMILY_A else "b" if b["instrument"] in FAMILY_B else None
        if fam is None:
            continue
        both = b.get("cross") is True
        un += b.get("cross") is None
        n_a += fam == "a" or both
        n_b += fam == "b" or both
        m += both
    return n_a, n_b, m, un


def estimate(n_a, n_b, m):
    if m == 0:
        return None, None
    n = n_a * n_b / m
    return round(n, 3), round(n - (n_a + n_b - m), 3)


def chapman_hidden(n_a, n_b, m):
    return round((n_a + 1) * (n_b + 1) / (m + 1) - 1 - (n_a + n_b - m), 3)


def round_line(bugs, rnd, novelty):
    rb = [b for b in bugs if b["round"] == rnd]
    sev = {s: sum(b["severity"] == s for b in rb) for s in ("S1", "S2", "S3")}
    n_a, n_b, m, un = counts(rb)
    est, hidden = estimate(n_a, n_b, m)
    clean = (sev["S1"] == 0 and sev["S2"] == 0 and sev["S3"] <= 1 and novelty != "none"
             and est is not None and un == 0)
    return {"round": rnd, "s1": sev["S1"], "s2": sev["S2"], "s3": sev["S3"], "n_a": n_a, "n_b": n_b, "m": m,
            "unretested": un, "estimate": est, "hidden": hidden, "chapman_hidden": chapman_hidden(n_a, n_b, m),
            "novelty": novelty, "clean": clean}


def stop_status(lines):
    """Curve-side stop conditions 1, 2 and 6 of PLAN §5A.8 (3, 4, 5 are KPIs 12, 13, 8)."""
    rs = [l for l in lines if l["round"] > 0]  # round 0 is excluded
    last = rs[-3:]
    consecutive = len(last) == 3 and [l["round"] for l in last] == list(range(last[0]["round"], last[0]["round"] + 3))
    clean3 = consecutive and all(l["clean"] for l in last)
    new_app = any(l["novelty"] == "new-app" for l in last)
    n_a, n_b, m = (sum(l[k] for l in last) for k in ("n_a", "n_b", "m"))
    _, hidden = estimate(n_a, n_b, m)
    run = 0
    for l in reversed(rs):
        if not l["clean"]:
            break
        run += 1
    stop = clean3 and new_app and hidden is not None and hidden < 1
    text = (f"{len(rs)} rounds; {run} consecutive clean; new app in last 3: {'yes' if new_app else 'no'}; "
            f"residual (last 3) {'undefined (m=0)' if hidden is None else hidden}")
    return {"stop": stop, "consecutive_clean": run, "hidden_last3": hidden, "text": text}


def table(lines):
    out = ["| round | S1 | S2 | S3 | n_a | n_b | m | hidden (LP) | hidden (Chapman) | novelty | clean |",
           "|---|---|---|---|---|---|---|---|---|---|---|"]
    for l in lines:
        h = "undefined" if l["hidden"] is None else l["hidden"]
        out.append(f"| {l['round']} | {l['s1']} | {l['s2']} | {l['s3']} | {l['n_a']} | {l['n_b']} | {l['m']} | "
                   f"{h} | {l['chapman_hidden']} | {l['novelty']} | {'yes' if l['clean'] else 'no'} |")
    return out


def append(bugs_path, curve_path, rnd, novelty):
    line = round_line(O.read_jsonl(bugs_path), rnd, novelty)
    lines = O.read_jsonl(curve_path)
    old = [l for l in lines if l["round"] == rnd]
    if old:
        if old[0] != line:
            sys.exit(f"curve.py: round {rnd} already recorded with different values; curve.jsonl is append-only")
        return line
    if lines and rnd < lines[-1]["round"]:
        sys.exit(f"curve.py: round {rnd} is older than the last recorded round {lines[-1]['round']}")
    os.makedirs(os.path.dirname(curve_path), exist_ok=True)
    with open(curve_path, "a", encoding="utf-8") as f:
        f.write(json.dumps(line, sort_keys=True) + "\n")
    return line


def self_test():
    def bug(i, rnd, inst, sev, cross):
        return {"id": f"B{i}", "round": rnd, "instrument": inst, "severity": sev, "cross": cross}
    bugs = [  # round 1: a-only 2, b-only 1, both 2  -> n_a=4, n_b=3, m=2, N=6, found=5, hidden=1
        bug(1, 1, "corpus", "S1", False), bug(2, 1, "qgen-ar", "S2", False), bug(3, 1, "edge", "S3", False),
        bug(4, 1, "holdout", "S1", True), bug(5, 1, "fault", "S2", True), bug(6, 1, "reviewer", "S3", None),
        # rounds 2-4: one S3 each, found by both families -> n_a=n_b=m=1, hidden 0
        bug(7, 2, "corpus", "S3", True), bug(8, 3, "qgen-meta", "S3", True), bug(9, 4, "corpus", "S3", True),
        bug(10, 0, "corpus", "S1", None)]
    l1 = round_line(bugs, 1, "review")
    assert (l1["n_a"], l1["n_b"], l1["m"], l1["estimate"], l1["hidden"]) == (4, 3, 2, 6.0, 1.0), l1
    assert l1["s1"] == 2 and l1["s3"] == 2 and not l1["clean"]
    assert estimate(3, 2, 0) == (None, None) and chapman_hidden(0, 0, 0) == 0.0
    assert not round_line([], 5, "review")["clean"]  # m = 0: undefined, not clean (plan rule)
    with tempfile.TemporaryDirectory() as tmp:
        bp, cp = os.path.join(tmp, "bugs.jsonl"), os.path.join(tmp, "m", "curve.jsonl")
        with open(bp, "w") as f:
            f.writelines(json.dumps(b) + "\n" for b in bugs)
        for r, nov in ((0, "none"), (1, "review"), (2, "new-app"), (3, "review"), (4, "review")):
            append(bp, cp, r, nov)
        append(bp, cp, 4, "review")  # idempotent
        try:
            append(bp, cp, 4, "new-app")
            raise AssertionError("expected refusal")
        except SystemExit:
            pass
        lines = O.read_jsonl(cp)
        assert [l["round"] for l in lines] == [0, 1, 2, 3, 4]
        st = stop_status(lines)
        assert st["stop"] and st["consecutive_clean"] == 3 and st["hidden_last3"] == 0.0, st
        assert not stop_status(lines[:4])["stop"]  # only two clean rounds
        assert len(table(lines)) == 7
    print("curve.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", nargs="?", choices=["append", "show"])
    ap.add_argument("--round", type=int)
    ap.add_argument("--novelty", choices=NOVELTY)
    ap.add_argument("--bugs", default=BUGS)
    ap.add_argument("--curve", default=CURVE)
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if a.cmd == "append":
        if a.round is None or a.novelty is None:
            ap.error("append needs --round and --novelty")
        print(json.dumps(append(a.bugs, a.curve, a.round, a.novelty), sort_keys=True))
    elif a.cmd == "show":
        lines = O.read_jsonl(a.curve)
        print("\n".join(table(lines)))
        print(stop_status(lines)["text"] if lines else "no rounds")
    else:
        ap.print_help()
        sys.exit(2)


if __name__ == "__main__":
    main()

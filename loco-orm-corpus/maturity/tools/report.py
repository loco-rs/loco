#!/usr/bin/env python3
"""Maturity-space run report (KPI 12, D12, D632).

Joins one `cargo test` log (what executed, what passed) with `tags.toml` (which cells a named
test exercises) and with the applicable-cell list expanded from taxonomy.toml and
applicability.toml (the same expansion `tools/count.py` prints). Writes, into --out-dir:

  traces.jsonl      one trace line per tagged test: {run, step, F, D, S, C, E, A, outcome};
                    values are full taxonomy ids ("F.find.first"), the form coverage.py reads
  report.json       counts per level and pair, uncovered and failing cells
  report.md         the human report: what ran, what is covered, the work queue
  queue.tsv         every uncovered applicable cell, one per line: level, pair, a, b[, c]

A cell is COVERED when a test that passed in this log carries tags for it; FAILING when a test
that failed carries them (it stays failing until a later run passes every test that hit it);
UNCOVERED otherwise. Tags are claims; the log is the measurement: a tag on a test that did not
run, or ran ignored, counts for nothing and is listed as stale. Cells the space itself excludes
carry exactly one reason from applicability.toml [reasons] (six, closed); a tag on an excluded
cell is an error. Nothing else is excluded.

  report.py --log cargo.log [--tags tags.toml] [--out-dir DIR] [--run ID]
  report.py --self-test
"""
import argparse
import collections
import contextlib
import fnmatch
import io
import itertools
import json
import os
import re
import runpy
import sys
import tempfile
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
MAT = os.path.dirname(HERE)
AXES = "FDSCEA"
PAIRS = ["".join(p) for p in itertools.combinations(AXES, 2)]


def space():
    """Expand the space exactly as count.py does, without its output or its app.json write."""
    old = os.getcwd()
    with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
        os.chdir(tmp)
        try:
            g = runpy.run_path(os.path.join(HERE, "count.py"))
        finally:
            os.chdir(old)
    return {k: g[k] for k in ("V", "APP", "EX", "A", "pend", "T", "AL")}


def parse_log(text):
    """-> {test_id: 'ok'|'FAILED'|'ignored'}, id = '<binary>::<test>'.

    Also reads libtest logs of the grouped suites (`Running .../deps/suite_x-<hash> (grp_y::)`,
    tests named `grp_y::kpi12_z::name`): each test is also recorded under its bare name and, for a
    `grp_` group, under the tag form `kpi12_z::name`. One log may hold several dialect runs of the same test; the worst outcome
    wins (FAILED over ok over ignored), so a failure on one dialect is never hidden by a pass."""
    rank = {"ignored": 0, "ok": 1, "FAILED": 2}
    out, binary = {}, None

    def put(k, v):
        if k not in out or rank[v] > rank[out[k]]:
            out[k] = v

    for line in text.splitlines():
        m = re.match(r"\s*Running (?:unittests )?(?:src/\S+|tests/(\S+?)\.rs|benches/\S+)", line)
        if m:
            binary = m.group(1) or "lib"
            continue
        m = re.match(r"\s*Running \S*/deps/([A-Za-z0-9_]+)-[0-9a-f]+", line)
        if m:
            binary = m.group(1)
            continue
        if line.strip().startswith("Doc-tests"):
            binary = "doctest"
            continue
        m = re.match(r"test (.+?) \.\.\. (ok|FAILED|ignored)", line)
        if m and binary:
            name, st = m.group(1), m.group(2)
            put(f"{binary}::{name}", st)
            if "::" in name:
                put(name, st)
            parts = name.split("::")
            if len(parts) > 2 and parts[0].startswith("grp_"):
                put("::".join(parts[1:]), st)
    return out


def load_tags(path, V):
    rules, errs = [], []
    data = tomllib.load(open(path, "rb")) if os.path.exists(path) else {}
    for i, r in enumerate(data.get("tag", [])):
        if "test" not in r:
            errs.append(f"tag #{i + 1}: no `test` pattern")
            continue
        vals = {}
        for a in AXES:
            raw = r.get(a, [])
            raw = [raw] if isinstance(raw, str) else list(raw)
            for k in raw:
                if f"{a}.{k}" not in V[a]:
                    errs.append(f"tag #{i + 1} ({r['test']}): {a}.{k} is not a value of the taxonomy")
            vals[a] = [f"{a}.{k}" for k in raw if f"{a}.{k}" in V[a]]
        vals["implicit_E"] = not vals["E"]
        if not vals["E"]:
            vals["E"] = ["E.none"]
        if len(vals["D"]) == 0:
            errs.append(f"tag #{i + 1} ({r['test']}): no D; every claim names its database")
        rules.append((r["test"], vals))
    return rules, errs


def traces(results, rules, run):
    lines, stale, matched = [], [], set()
    for pat, vals in rules:
        hits = [t for t in results if fnmatch.fnmatchcase(t, pat)]
        if not hits:
            stale.append(pat)
        for t in hits:
            matched.add(t)
            st = results[t]
            if st == "ignored":
                continue
            lines.append({"run": run, "step": t, "implicit_E": vals["implicit_E"], **{a: list(vals[a]) for a in AXES if vals[a]},
                          "outcome": "pass" if st == "ok" else "fail"})
    return lines, stale, matched


def cells_of(line):
    """Every cell a trace line touches: level -> set of tuples of full ids."""
    v = {a: [k if k.startswith(a + ".") else f"{a}.{k}" for k in line.get(a, [])] for a in AXES}
    one = {(x,) for a in AXES for x in v[a]}
    two = {(a + b, x, y) for a, b in itertools.combinations(AXES, 2) for x in v[a] for y in v[b]}
    three = {("FDS", f, d, s) for f in v["F"] for d in v["D"] for s in v["S"]}
    return one, two, three


def three_way(S):
    unsup = {(i, "D." + d) for i, vv in S["V"]["F"].items() for d in vv.get("unsup", [])}
    return {("FDS", f, d, s) for (f, s) in S["APP"]["FS"] for d in S["V"]["D"]
            if (f, d) not in unsup and (d, s) in S["APP"]["DS"]}


def compute(S, lines):
    appl1 = {(x,) for a in "FDSCEA" for x in S["V"][a] if not (a == "A")} | {(x,) for x in S["V"]["A"]}
    appl2 = {(p, x, y) for p in PAIRS for (x, y) in S["APP"][p]}
    appl3 = three_way(S)
    hit = [collections.defaultdict(set) for _ in range(3)]  # cell -> set of outcomes
    bad = []
    for ln in lines:
        for lv, cs in enumerate(cells_of(ln)):
            allowed = (appl1, appl2, appl3)[lv]
            for c in cs:
                if c in allowed:
                    hit[lv][c].add(ln["outcome"])
                elif lv == 1:
                    # an unstated E is E.none by default: a pair it makes with a fault-less F is not a claim
                    if ln.get("implicit_E") and "E.none" in c:
                        continue
                    bad.append((ln["step"], c))
    res = {}
    for lv, appl in enumerate((appl1, appl2, appl3)):
        cov = {c for c in appl if hit[lv].get(c) == {"pass"}}
        fail = {c for c in appl if "fail" in hit[lv].get(c, set())}
        res[lv + 1] = {"applicable": appl, "covered": cov, "failing": fail, "uncovered": appl - cov - fail}
    return res, bad


def fmt(c):
    return " × ".join(c[1:] if len(c[0]) > 1 else c)


def report(S, results, rules, tag_errs, run, sha):
    lines, stale, matched = traces(results, rules, run)
    res, bad = compute(S, lines)
    n = collections.Counter(results.values())
    untagged = sorted(t for t, s in results.items() if s == "ok" and t not in matched and not t.startswith("doctest"))
    reasons = collections.Counter()
    for p in PAIRS:
        for (_, why) in S["EX"][p].values():
            reasons[why] += 1
    out = {"run": run, "sha": sha, "tests": dict(n), "tagged_tests": len(matched), "untagged_passing": len(untagged),
           "stale_tags": stale, "errors": tag_errs + [f"{t}: tag on cell the space excludes: {fmt(c)}" for t, c in bad],
           "levels": {str(lv): {k: len(v) for k, v in r.items()} for lv, r in res.items()},
           "pairs": {p: {"applicable": sum(1 for c in res[2]["applicable"] if c[0] == p),
                         "covered": sum(1 for c in res[2]["covered"] if c[0] == p),
                         "failing": sum(1 for c in res[2]["failing"] if c[0] == p)} for p in PAIRS},
           "excluded_by_reason": dict(reasons)}
    return out, lines, res, untagged


def render(out, res, untagged, S):
    md = [f"# Maturity report, run `{out['run']}` @ {out['sha']}", ""]
    t = out["tests"]
    md += [f"Executed: {t.get('ok', 0)} passed, {t.get('FAILED', 0)} failed, {t.get('ignored', 0)} ignored. "
           f"{out['tagged_tests']} tests carry tags; {out['untagged_passing']} passing tests carry none "
           f"(their cells are not claimed). {len(out['stale_tags'])} tag patterns match no test in this log.", ""]
    md += ["| Level | Applicable | Covered | Failing | Uncovered |", "|---|---|---|---|---|"]
    for lv, name in (("1", "1-way"), ("2", "2-way"), ("3", "3-way F×D×S")):
        r = out["levels"][lv]
        md.append(f"| {name} | {r['applicable']} | {r['covered']} | {r['failing']} | {r['uncovered']} |")
    md += ["", "## Pairs", "", "| Pair | Applicable | Covered | Failing |", "|---|---|---|---|"]
    md += [f"| {p} | {r['applicable']} | {r['covered']} | {r['failing']} |" for p, r in out["pairs"].items()]
    md += ["", "## Excluded cells by reason (closed list, from applicability.toml)", ""]
    md += [f"- {k}: {v}" for k, v in sorted(out["excluded_by_reason"].items())]
    md += ["", "## Work queue", "",
           "`queue.tsv` lists every uncovered applicable cell. Uncovered 1-way values, by axis:", ""]
    for a in AXES:
        miss = sorted(c[0][2:] for c in res[1]["uncovered"] if c[0][0] == a)
        tot = len(S["V"][a])
        md.append(f"- **{a}** {tot - len(miss)}/{tot} covered; uncovered: " + (", ".join(miss) if miss else "none"))
    md += ["", "Uncovered 2-way cells, by F group (a test per group closes most of its row):", ""]
    byg = collections.Counter()
    for c in res[2]["uncovered"]:
        for k in (1, 2):
            if c[k].startswith("F."):
                byg[c[k].split(".")[1]] += 1
    md += [f"- {g}: {n}" for g, n in byg.most_common()]
    if out["errors"]:
        md += ["", "## Errors", ""] + [f"- {e}" for e in out["errors"]]
    if out["stale_tags"]:
        md += ["", "## Stale tags (no such test in the log)", ""] + [f"- `{p}`" for p in out["stale_tags"]]
    return "\n".join(md) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--log")
    ap.add_argument("--tags", default=os.path.join(MAT, "tags.toml"))
    ap.add_argument("--out-dir", default=os.path.join(MAT, "reports", "latest"))
    ap.add_argument("--run", default="local")
    ap.add_argument("--sha", default="")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    S = space()
    rules, errs = load_tags(a.tags, S["V"])
    results = parse_log(open(a.log).read())
    out, lines, res, untagged = report(S, results, rules, errs, a.run, a.sha)
    os.makedirs(a.out_dir, exist_ok=True)
    with open(os.path.join(a.out_dir, "traces.jsonl"), "w") as f:
        f.writelines(json.dumps(l, sort_keys=True) + "\n" for l in lines)
    json.dump({**out, "untagged_passing_tests": untagged}, open(os.path.join(a.out_dir, "report.json"), "w"), indent=1, sort_keys=True)
    open(os.path.join(a.out_dir, "report.md"), "w").write(render(out, res, untagged, S))
    with open(os.path.join(a.out_dir, "queue.tsv"), "w") as f:
        for lv in (1, 2, 3):
            for c in sorted(res[lv]["uncovered"]):
                f.write("\t".join([str(lv)] + ([c[0]] if len(c[0]) > 1 else ["-"]) + [x for x in (c[1:] if len(c[0]) > 1 else c)]) + "\n")
    for lv, r in out["levels"].items():
        print(f"{lv}-way: {r['covered']}/{r['applicable']} covered, {r['failing']} failing")
    for e in out["errors"]:
        print("error:", e)
    sys.exit(1 if out["errors"] else 0)


def self_test():
    log = ("     Running tests/a_x.rs (target/x)\ntest one ... ok\ntest two ... FAILED\ntest three ... ignored\n"
           "   Doc-tests loco_orm\ntest src/lib.rs - f (line 1) ... ok\n")
    r = parse_log(log)
    assert r == {"a_x::one": "ok", "a_x::two": "FAILED", "a_x::three": "ignored", "doctest::src/lib.rs - f (line 1)": "ok"}, r
    g = parse_log("     Running /t/debug/deps/suite_l-0a1b (grp_q::)\ntest grp_q::kpi12_x::t ... ok\n"
                  "     Running /t/debug/deps/suite_l-0a1b (grp_q::)\ntest grp_q::kpi12_x::t ... FAILED\n"
                  "     Running /t/debug/deps/suite_i-0a1b (kpi15_p::)\ntest kpi15_p::u ... ok\n")
    assert g == {"suite_l::grp_q::kpi12_x::t": "FAILED", "grp_q::kpi12_x::t": "FAILED", "kpi12_x::t": "FAILED",
                 "suite_i::kpi15_p::u": "ok", "kpi15_p::u": "ok"}, g
    S = space()
    f0, s0 = sorted(S["APP"]["FS"])[0]
    assert len(S["V"]["F"]) == 177 and sum(len(S["APP"][p]) for p in PAIRS) == 7650
    with tempfile.NamedTemporaryFile("w", suffix=".toml", delete=False) as f:
        f.write(f'[[tag]]\ntest = "a_x::one"\nF = ["{f0[2:]}"]\nD = ["sqlite"]\nS = ["{s0[2:]}"]\n'
                '[[tag]]\ntest = "a_x::two"\nF = ["find.first"]\nD = ["sqlite"]\n'
                '[[tag]]\ntest = "a_x::none"\nF = ["nope"]\nD = ["sqlite"]\n')
    rules, errs = load_tags(f.name, S["V"])
    assert errs == ["tag #3 (a_x::none): F.nope is not a value of the taxonomy"], errs
    out, lines, res, _ = report(S, r, rules, errs, "t", "x")
    assert [l["outcome"] for l in lines] == ["pass", "fail"] and out["stale_tags"] == ["a_x::none"]
    assert lines[0]["F"] == [f0] and lines[0]["D"] == ["D.sqlite"], lines[0]
    assert (f0,) in res[1]["covered"] and ("F.find.first",) in res[1]["failing"]
    assert ("FDS", f0, "D.sqlite", s0) in res[3]["covered"]
    assert ("FD", f0, "D.sqlite") in res[2]["covered"]
    assert ("E.none",) in res[1]["failing"]  # one passing and one failing test hit it
    print("report.py self-test: ok")


if __name__ == "__main__":
    main()

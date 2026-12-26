#!/usr/bin/env python3
"""Per-step traces from the corpus differential (D3827 "not yet" item).

Joins each step-1 log (logs/corpus-<dialect>-<app>.log, written by corpus_diff.py) with the
taxonomy ids its SPEC.md declares, and writes one trace line per step:

  {"run", "step": "<app>.<NN>", "D": ["D.<dialect>"], "S"/"C"/"E": [...], "A": ["A.<app>"],
   "outcome": "pass" | "fail"}

Tags (CONVENTIONS.md §8): the full taxonomy ids on a step's `Cov:` line (a `**<app>.<NN> name**`
paragraph), plus those on an app-level `Cov:` line outside any step, which apply to every step.
A is set when the app name is an A value. E defaults to E.none (the corpus injects no faults).
`ok` is pass; DIFF and XDIFF are fail; an XPASS step is pass. Values whose D×S or D×C cell
applicability.toml excludes are dropped. Ids that are not in taxonomy.toml are reported on
stderr and not emitted. A log without its summary line yields no lines for that app.

Exit 1 when no trace line is written, when any `Cov:` id is not a taxonomy id, or when an app is
skipped (no summary line or no SPEC.md) and is not listed in SKIP_OK. Exit 0 otherwise.

  corpus_traces.py --logs DIR --apps DIR --run round-N --out-dir DIR
  corpus_traces.py --self-test
"""
import argparse
import collections
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
MAT = os.path.dirname(HERE)
ROOT = os.path.abspath(os.path.join(MAT, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "scripts", "orm"))

# Apps whose step-1 log may lack a summary line without failing the step: "<app>" -> reason.
SKIP_OK = {}

LOG = re.compile(r"^corpus-(sqlite|postgres)-(.+)\.log$")
LINE = re.compile(r"^(ok  |DIFF|XDIFF|XPASS) (\S+?):?(?:\s|$)")
TABLE_ROW = re.compile(r"^\|\s*[A-Za-z_]*?(\d+)[a-z]?\s*\|")
ID = re.compile(r"\b([SCE])\.[a-z0-9_]+(?:\.[a-z0-9_]+)*")


def taxonomy():
    return tomllib.load(open(os.path.join(MAT, "taxonomy.toml"), "rb"))


def values(T, ax):
    v = T[ax] if isinstance(T[ax], list) else T[ax]["values"]
    return [x["id"] if isinstance(x, dict) else x for x in v]


def known(T):
    return {f"{ax}.{v}" for ax in "SCE" for v in values(T, ax)}


def space(T):
    import coverage as C
    A = tomllib.load(open(os.path.join(MAT, "applicability.toml"), "rb"))
    _, app = C.build_space(T, A)
    return lambda pair, x, y: app(pair, x, y)[0] is not False


def ids(text):
    return [m.group(0).rstrip(".") for m in ID.finditer(text)]


def spec_tags(path, app):
    """(app-level ids, {step number: ids}) from one SPEC.md."""
    head = re.compile(rf"^\*\*{re.escape(app)}\.(\d+)[a-z]?\b")
    common, steps, cur = [], collections.defaultdict(list), None
    for line in open(path, encoding="utf-8"):
        m = head.match(line)
        row = TABLE_ROW.match(line)
        if m:
            cur = int(m.group(1))
        elif line.startswith("#") or line.startswith("|"):
            cur = None
        i = line.find("Cov:")
        if i < 0:
            cell = line.split("|")[2] if row and line.count("|") > 2 else ""
            toks = [t.strip() for t in cell.split(",")]
            if row and cell.strip() and all(re.fullmatch(ID.pattern, t) for t in toks):
                steps[int(row.group(1))].extend(toks)  # `| B01 | S.x, S.y | pool | |`
            continue
        found = ids(line[i + 4:])
        if row and not m:
            # `| A05 | what. Cov: S.x |`: the id cell names the step, the tags belong to it.
            steps[int(row.group(1))].extend(found)
        else:
            (steps[cur] if cur is not None else common).extend(found)
    return common, steps


def parse_log(path):
    """{step id: "pass"|"fail"}, or None when the run did not finish (no summary line)."""
    out, done = {}, False
    for line in open(path, encoding="utf-8", errors="replace"):
        if re.match(r"^\S+: \d+ steps, \d+ differences", line):
            done = True
        m = LINE.match(line)
        if not m or m.group(2) == "table":
            continue
        out[m.group(2)] = "fail" if m.group(1) in ("DIFF", "XDIFF") else "pass"
    return out if done else None


def number(step):
    m = re.search(r"(\d+)[a-z]?$", step)
    return int(m.group(1)) if m else None


def build(logs, apps, run, T, ok):
    lines, unknown, skipped = [], collections.Counter(), []
    K, avals = known(T), set(values(T, "A"))
    for name in sorted(os.listdir(logs)):
        m = LOG.match(name)
        if not m:
            continue
        dialect, app = m.groups()
        res = parse_log(os.path.join(logs, name))
        spec = os.path.join(apps, app, "SPEC.md")
        if res is None or not os.path.exists(spec):
            skipped.append((app, dialect))
            continue
        common, steps = spec_tags(spec, app)
        d = f"D.{dialect}"
        for step, outcome in sorted(res.items()):
            tags = common + steps.get(number(step), [])
            for t in tags:
                if t not in K:
                    unknown[t] += 1
            ax = {a: sorted({t for t in tags if t in K and t[0] == a}) for a in "SCE"}
            ax["S"] = [s for s in ax["S"] if ok("DS", d, s)]
            ax["C"] = [c for c in ax["C"] if ok("DC", d, c)]
            ax["E"] = [e for e in ax["E"] if ok("DE", d, e)]
            line = {"run": run, "step": step if step.startswith(app + ".") else f"{app}.{step}", "D": [d], "E": ax["E"] or ["E.none"],
                    "outcome": outcome}
            line.update({a: ax[a] for a in "SC" if ax[a]})
            if app in avals:
                line["A"] = [f"A.{app}"]
            lines.append(line)
    return lines, unknown, skipped


def problems(lines, unknown, skipped):
    errs = [] if lines else ["no trace lines written"]
    errs += [f"unknown id {t} ({n} lines)" for t, n in sorted(unknown.items())]
    errs += [f"no summary line or SPEC: {a} ({d})" for a, d in skipped if a not in SKIP_OK]
    return errs


def write(out_dir, lines):
    os.makedirs(out_dir, exist_ok=True)
    by = collections.defaultdict(list)
    for l in lines:
        by[l["D"][0][2:]].append(l)
    for d, ls in by.items():
        with open(os.path.join(out_dir, f"corpus-{d}.jsonl"), "w") as f:
            f.writelines(json.dumps(l, sort_keys=True) + "\n" for l in ls)
    return {d: len(ls) for d, ls in by.items()}


def self_test():
    T = taxonomy()
    with tempfile.TemporaryDirectory() as tmp:
        apps, logs = os.path.join(tmp, "apps"), os.path.join(tmp, "logs")
        os.makedirs(os.path.join(apps, "saas"))
        os.makedirs(logs)
        open(os.path.join(apps, "saas", "SPEC.md"), "w").write(
            "# saas\n\nCov: C.replica.\n\n**saas.01 a**. Does: x. Cov: S.rows.empty, S.nope.\n\n"
            "**saas.02 b**. Does: y.\n\n### Writes\n\nCov: prose only.\n\n| id | what |\n|---|---|\n| T03 | z. Cov: S.rows.single |\n")
        assert spec_tags(os.path.join(apps, "saas", "SPEC.md"), "saas")[1][3] == ["S.rows.single"]
        open(os.path.join(logs, "corpus-sqlite-saas.log"), "w").write(
            "ok   saas.01\nDIFF saas.02\n  loco: 1\n  ar:   2\nXDIFF table t (expected until x)\n"
            "saas: 2 steps, 1 differences\n")
        open(os.path.join(logs, "corpus-postgres-saas.log"), "w").write("ok   saas.01\n")
        lines, unknown, skipped = build(logs, apps, "round-0", T, lambda *_: True)
        assert [l["outcome"] for l in lines] == ["pass", "fail"], lines
        assert lines[0]["S"] == ["S.rows.empty"] and lines[0]["C"] == ["C.replica"], lines[0]
        assert "S" not in lines[1] and lines[1]["A"] == ["A.saas"] and lines[1]["E"] == ["E.none"], lines[1]
        assert unknown == {"S.nope": 1} and skipped == [("saas", "postgres")], (unknown, skipped)
        assert write(os.path.join(tmp, "t"), lines) == {"sqlite": 2}
        errs = problems(lines, unknown, skipped)
        assert errs == ["unknown id S.nope (1 lines)", "no summary line or SPEC: saas (postgres)"], errs
        assert problems(lines, {}, []) == []
        assert problems([], {}, []) == ["no trace lines written"]
        SKIP_OK["saas"] = "self-test"
        try:
            assert problems(lines, {}, skipped) == []
        finally:
            del SKIP_OK["saas"]
        empty = os.path.join(tmp, "empty")
        os.makedirs(empty)
        assert build(empty, apps, "round-0", T, lambda *_: True) == ([], {}, [])
        r = subprocess.run([sys.executable, __file__, "--logs", logs, "--apps", apps, "--run", "round-0",
                            "--out-dir", os.path.join(tmp, "o")], capture_output=True, text=True)
        assert r.returncode == 1 and "unknown id S.nope" in r.stderr, (r.returncode, r.stderr)
        r = subprocess.run([sys.executable, __file__, "--logs", empty, "--apps", apps, "--run", "round-0",
                            "--out-dir", os.path.join(tmp, "o2")], capture_output=True, text=True)
        assert r.returncode == 1 and "no trace lines" in r.stderr, (r.returncode, r.stderr)
    assert number("A05") == 5 and number("cms.12") == 12 and number("07") == 7
    print("corpus_traces self-test: ok")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--logs")
    p.add_argument("--apps", default=os.path.join(ROOT, "loco-orm-corpus", "apps"))
    p.add_argument("--run")
    p.add_argument("--out-dir")
    p.add_argument("--self-test", action="store_true")
    a = p.parse_args()
    if a.self_test:
        return self_test()
    if not (a.logs and a.run and a.out_dir):
        p.error("--logs, --run and --out-dir are required")
    T = taxonomy()
    lines, unknown, skipped = build(a.logs, a.apps, a.run, T, space(T))
    counts = write(a.out_dir, lines)
    tagged = sum(1 for l in lines if any(k in l for k in "SC"))
    print(f"corpus traces: {counts} lines, {tagged} with S/C tags")
    for a, d in skipped:
        if a in SKIP_OK:
            print(f"skipped (SKIP_OK: {SKIP_OK[a]}): {a} ({d})", file=sys.stderr)
    errs = problems(lines, unknown, skipped)
    for e in errs:
        print(e, file=sys.stderr)
    sys.exit(1 if errs else 0)


if __name__ == "__main__":
    main()

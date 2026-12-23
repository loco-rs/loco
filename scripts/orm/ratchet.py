#!/usr/bin/env python3
"""The ratchet (PLAN §6, §5A.10): things that may only move one way.

`check` compares the current tree with state/ratchet-baseline.json and fails if
  - any (area, dialect) pass count in the latest kpi-history.jsonl line dropped;
  - a row became na(...) from port/compile-fail/deferred without `decision = "D<n>"`
    naming an existing decision (untriaged -> na is ordinary triage);
  - a protected file changed (reasons.toml, oracle/mappings.toml, oracle/mappings.d/*.toml, oracle/TRACES.sha256,
    the guard scripts in scripts/orm/, state/api-index.txt) without a new decision
    (number above the baseline's) whose row mentions the file's name;
  - the taxonomy lost a value; round.toml changed once recorded; a bugs.jsonl line
    was edited or removed; a regression case was deleted.
It writes state/ratchet.json {ok, failures}. `update` records a new baseline
(only after a passing check, or with --init when there is none).

  ratchet.py check|update [--root DIR] [--init]
  ratchet.py --self-test
"""
import argparse
import glob
import hashlib
import json
import os
import re
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ormlib as O  # noqa: E402

STATE = "research/orm-eval/state"
MANIFEST = "loco-orm-conformance/manifest"
MATURITY = "loco-orm-corpus/maturity"
PROTECTED = [f"{MANIFEST}/reasons.toml", "loco-orm-conformance/oracle/mappings.toml",
             "loco-orm-conformance/oracle/TRACES.sha256", f"{STATE}/api-index.txt"]
GUARDS = "scripts/orm/*"
MAPPINGS_D = "loco-orm-conformance/oracle/mappings.d/*.toml"  # one file per porting group (D3855)


def sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def protected_files(root):
    files = [p for p in PROTECTED if os.path.exists(os.path.join(root, p))]
    files += sorted(os.path.relpath(p, root) for p in glob.glob(os.path.join(root, MAPPINGS_D)))
    files += sorted(os.path.relpath(p, root) for p in glob.glob(os.path.join(root, GUARDS))
                    if os.path.isfile(p) and re.search(r"\.(py|sh|rb)$", p))
    return files


def snapshot(root):
    """Everything the ratchet compares, from the current tree."""
    st = os.path.join(root, STATE)
    hist = O.read_jsonl(os.path.join(st, "kpi-history.jsonl"))
    rows = O.load_manifest(os.path.join(root, MANIFEST)) if os.path.isdir(os.path.join(root, MANIFEST)) else []
    mat = os.path.join(root, MATURITY)
    tax = os.path.join(mat, "taxonomy.toml")
    rnd = os.path.join(mat, "round.toml")
    bugs = os.path.join(mat, "bugs.jsonl")
    lines = open(bugs, encoding="utf-8").read().splitlines() if os.path.exists(bugs) else []
    regs = os.path.join(mat, "regressions")
    return {
        "pass_counts": hist[-1]["pass_counts"] if hist else {},
        "statuses": {r["id"]: r["status"] for r in rows if r["status"] != "untriaged"},
        "hashes": {p: sha(os.path.join(root, p)) for p in protected_files(root)},
        "max_decision": max(O.load_decisions(os.path.join(root, STATE, "DECISIONS.md")) or [0]),
        "taxonomy": O.load_taxonomy(tax)[1] if os.path.exists(tax) else {},
        "round_toml": sha(rnd) if os.path.exists(rnd) else None,
        "bugs": {"n": len(lines), "sha": hashlib.sha256("\n".join(lines).encode()).hexdigest()},
        "regressions": sorted(os.path.relpath(os.path.join(d, f), regs)
                              for d, _, fs in os.walk(regs) for f in fs) if os.path.isdir(regs) else [],
    }


def check(root):
    base = O.read_json(os.path.join(root, STATE, "ratchet-baseline.json"))
    if base is None:
        return ["no baseline: run `ratchet.py update --init` once"]
    cur, fails = snapshot(root), []
    decisions = O.load_decisions(os.path.join(root, STATE, "DECISIONS.md"))
    new_dec = {n: t for n, t in decisions.items() if n > base["max_decision"]}

    for k, n in base["pass_counts"].items():
        if cur["pass_counts"].get(k, 0) < n:
            fails.append(f"pass count dropped: {k} {n} -> {cur['pass_counts'].get(k, 0)}")

    rows = {r["id"]: r for r in O.load_manifest(os.path.join(root, MANIFEST))} if cur["statuses"] else {}
    for i, s in sorted(cur["statuses"].items()):
        old = base["statuses"].get(i, "untriaged")
        if s.startswith("na(") and not old.startswith("na(") and old != "untriaged":
            m = re.match(r"^D(\d+)$", str(rows[i].get("decision", "")))
            if not m or int(m.group(1)) not in decisions:
                fails.append(f"n/a grew without a decision: {i} {old} -> {s}")

    for p in sorted(set(base["hashes"]) | set(cur["hashes"])):
        if base["hashes"].get(p) == cur["hashes"].get(p):
            continue
        name = os.path.basename(p)
        if not any(name in t for t in new_dec.values()):
            what = "removed" if p not in cur["hashes"] else "added" if p not in base["hashes"] else "changed"
            fails.append(f"{p} {what} without a new decision mentioning `{name}`")

    for axis, vals in base["taxonomy"].items():
        gone = sorted(set(vals) - set(cur["taxonomy"].get(axis, [])))
        if gone:
            fails.append(f"taxonomy shrank on axis {axis}: {', '.join(gone)}")
    if base["round_toml"] and cur["round_toml"] != base["round_toml"]:
        fails.append("round.toml changed after it was frozen")
    b = base["bugs"]
    bugs = os.path.join(root, MATURITY, "bugs.jsonl")
    head = open(bugs, encoding="utf-8").read().splitlines()[:b["n"]] if os.path.exists(bugs) else []
    if hashlib.sha256("\n".join(head).encode()).hexdigest() != b["sha"] or len(head) < b["n"]:
        fails.append("bugs.jsonl: a recorded line was edited or removed (append-only)")
    gone = sorted(set(base["regressions"]) - set(cur["regressions"]))
    if gone:
        fails.append(f"regression cases deleted: {', '.join(gone)}")
    return fails


def run(root, cmd, init=False):
    st = os.path.join(root, STATE)
    if cmd == "update":
        exists = os.path.exists(os.path.join(st, "ratchet-baseline.json"))
        if exists or not init:
            fails = check(root)
            if fails:
                return fails
        O.write_text(os.path.join(st, "ratchet-baseline.json"), json.dumps(snapshot(root), indent=1, sort_keys=True) + "\n")
        return []
    fails = check(root)
    O.write_text(os.path.join(st, "ratchet.json"), json.dumps({"ok": not fails, "failures": fails}, indent=1) + "\n")
    return fails


def self_test():
    def w(root, rel, text):
        O.write_text(os.path.join(root, rel), text)

    def hist(root, n):
        w(root, f"{STATE}/kpi-history.jsonl", json.dumps({"pass_counts": {"arel/sqlite": n}}) + "\n")

    shard = ('source="x"\narea="arel"\nscope="in"\n[[test]]\nid="arel__x__test_a"\nsrc="arel/x_test.rb:1"\n'
             'area="arel"\nstatus="{s}"{extra}\n')
    with tempfile.TemporaryDirectory() as r:
        w(r, f"{STATE}/DECISIONS.md", "| # | Decision | Reason |\n|---|---|---|\n| D1 | x | y |\n")
        w(r, f"{MANIFEST}/reasons.toml", 'R01 = "lazy loading"\n')
        w(r, f"{MANIFEST}/arel/x_test.toml", shard.format(s="port", extra=""))
        w(r, "scripts/orm/g.py", "print(1)\n")
        w(r, f"{MATURITY}/taxonomy.toml", 'version = 1\n[axis.D]\nvalues = ["sqlite", "postgres"]\n')
        w(r, f"{MATURITY}/bugs.jsonl", '{"id": "B1"}\n')
        w(r, f"{MATURITY}/regressions/q1.json", "{}\n")
        hist(r, 5)
        assert check(r) and run(r, "update") and not run(r, "update", init=True)
        assert run(r, "check") == [] and O.read_json(os.path.join(r, STATE, "ratchet.json"))["ok"]

        def expect(fragment):
            f = check(r)
            assert any(fragment in x for x in f), (fragment, f)

        hist(r, 4)
        expect("pass count dropped: arel/sqlite 5 -> 4")
        hist(r, 6)
        w(r, f"{MANIFEST}/arel/x_test.toml", shard.format(s="na(R01)", extra=""))
        expect("n/a grew without a decision")
        w(r, f"{MANIFEST}/arel/x_test.toml", shard.format(s="na(R01)", extra='\ndecision = "D1"'))
        assert check(r) == []
        w(r, f"{MANIFEST}/reasons.toml", 'R01 = "lazy loading"\nR20 = "new"\n')
        expect("reasons.toml changed without a new decision")
        w(r, f"{STATE}/DECISIONS.md", "| D1 | x | y |\n| D2 | add R20 to reasons.toml | z |\n")
        assert check(r) == []
        # a group's own mappings are protected as mappings.toml is, and its own decision file counts
        mapped = "loco-orm-conformance/oracle/mappings.d/am_x.toml"
        w(r, mapped, "[exceptions]\n")
        expect("am_x.toml added without a new decision")
        w(r, f"{STATE}/DECISIONS.d/am_x.md", "| D3 | add am_x.toml | z |\n")
        assert check(r) == [], check(r)
        os.remove(os.path.join(r, mapped))
        os.remove(os.path.join(r, STATE, "DECISIONS.d/am_x.md"))
        # an ActiveModel row is ratcheted like the others
        am = shard.replace("arel", "activemodel")
        w(r, f"{MANIFEST}/am/x_test.toml", am.format(s="na(R01)", extra=""))
        assert "activemodel__x__test_a" in snapshot(r)["statuses"]
        os.remove(os.path.join(r, MANIFEST, "am/x_test.toml"))
        w(r, "scripts/orm/g.py", "print(2)\n")
        expect("scripts/orm/g.py changed")
        w(r, "scripts/orm/g.py", "print(1)\n")
        w(r, f"{MATURITY}/taxonomy.toml", 'version = 2\n[axis.D]\nvalues = ["sqlite"]\n')
        expect("taxonomy shrank on axis D: postgres")
        w(r, f"{MATURITY}/taxonomy.toml", 'version = 2\n[axis.D]\nvalues = ["sqlite", "postgres"]\n')
        w(r, f"{MATURITY}/bugs.jsonl", '{"id": "B1", "x": 1}\n')
        expect("bugs.jsonl")
        w(r, f"{MATURITY}/bugs.jsonl", '{"id": "B1"}\n{"id": "B2"}\n')
        os.remove(os.path.join(r, MATURITY, "regressions/q1.json"))
        expect("regression cases deleted: q1.json")
        w(r, f"{MATURITY}/regressions/q1.json", "{}\n")
        assert check(r) == [], check(r)
        w(r, f"{MATURITY}/round.toml", "reads = 20000\n")
        assert run(r, "update") == []
        w(r, f"{MATURITY}/round.toml", "reads = 1\n")
        expect("round.toml changed")
    print("ratchet.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", nargs="?", choices=["check", "update"])
    ap.add_argument("--root", default=O.L)
    ap.add_argument("--init", action="store_true", help="allow `update` to create the first baseline")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not a.cmd:
        ap.print_help()
        sys.exit(2)
    fails = run(a.root, a.cmd, a.init)
    print("\n".join(fails) or f"ratchet {a.cmd}: ok")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""List `port` manifest rows that do not pass yet, per Rails file (the port backlog).

  port_backlog.py [<verify dir>] [--file <substring>]...

Reads <verify dir>/oracle-conformance-sqlite.jsonl (default target/unit-verify) and the
manifest; prints `count file` per file, or with --file the row ids of matching files.
"""
import collections, glob, json, os, sys, tomllib

args = sys.argv[1:]
files = [args[i + 1] for i, a in enumerate(args) if a == "--file"]
pos = [a for i, a in enumerate(args) if a != "--file" and (i == 0 or args[i - 1] != "--file")]
vdir = pos[0] if pos else "target/unit-verify"
ok = set()
for line in open(os.path.join(vdir, "oracle-conformance-sqlite.jsonl")):
    r = json.loads(line)
    if not r["failed"] and r.get("checks", 0) > 0:
        ok.add(r["id"])
root = "loco-orm-conformance/manifest/ar"
per = collections.defaultdict(list)
for f in sorted(glob.glob(f"{root}/**/*.toml", recursive=True)):
    rel = os.path.relpath(f, root)
    for t in tomllib.load(open(f, "rb")).get("test", []):
        if t.get("status") == "port" and t["id"] not in ok:
            per[rel].append(t["id"])
if files:
    for rel, ids in per.items():
        if any(s in rel for s in files):
            print(f"# {rel} ({len(ids)})")
            print("\n".join(ids))
else:
    print(sum(map(len, per.values())), "total")
    for rel, ids in sorted(per.items(), key=lambda kv: -len(kv[1])):
        print(len(ids), rel)

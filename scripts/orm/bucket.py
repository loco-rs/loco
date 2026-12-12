#!/usr/bin/env python3
"""Group `cargo check --message-format=json` errors by file (PLAN §4.4).

Each error is attributed to its primary span's file and de-duplicated across
targets (the same error from lib and test builds counts once). A file is
`test` side when its path has a tests/ component or lies in
loco-orm-conformance/ or loco-orm-corpus/, else `impl` side.

  bucket.py CHECK_JSON                 table: side, errors, codes, file
  bucket.py CHECK_JSON --json OUT      {file: {side, errors: [{line, code, message, rendered}]}}
  bucket.py CHECK_JSON --file PATH     the rendered errors of one file (for a fixer brief)
  bucket.py --self-test
"""
import argparse
import json
import os
import sys


def side(path):
    parts = path.replace("\\", "/").split("/")
    return "test" if "tests" in parts or parts[0] in ("loco-orm-conformance", "loco-orm-corpus") else "impl"


def buckets(path):
    out = {}
    seen = set()
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.strip()
            if not line.startswith("{"):
                continue
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                continue
            m = msg.get("message") if msg.get("reason") == "compiler-message" else None
            if not m or m.get("level") not in ("error", "error: internal compiler error"):
                continue
            spans = [s for s in m.get("spans", []) if s.get("is_primary")] or m.get("spans", [])
            if not spans:
                continue  # "aborting due to N previous errors" and similar
            s = spans[0]
            code = (m.get("code") or {}).get("code") or "-"
            key = (s["file_name"], s["line_start"], code, m["message"])
            if key in seen:
                continue
            seen.add(key)
            b = out.setdefault(s["file_name"], {"side": side(s["file_name"]), "errors": []})
            b["errors"].append({"line": s["line_start"], "code": code, "message": m["message"],
                                "rendered": m.get("rendered") or ""})
    for b in out.values():
        b["errors"].sort(key=lambda e: (e["line"], e["code"], e["message"]))
    return dict(sorted(out.items()))


def table(bs):
    rows = sorted(bs.items(), key=lambda kv: (kv[1]["side"], -len(kv[1]["errors"]), kv[0]))
    lines = [f"{'side':5} {'errs':>4}  codes  file"]
    for f, b in rows:
        codes = sorted({e["code"] for e in b["errors"]})
        lines.append(f"{b['side']:5} {len(b['errors']):4}  {','.join(codes)}  {f}")
    n = {s: sum(len(b["errors"]) for b in bs.values() if b["side"] == s) for s in ("impl", "test")}
    lines.append(f"total: {n['impl']} impl errors, {n['test']} test errors in {len(bs)} files")
    return "\n".join(lines)


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "bucket", "check.json")
    bs = buckets(fx)
    assert list(bs) == ["loco-orm-conformance/tests/arel/select.rs", "loco-orm/src/query/mod.rs"], list(bs)
    q = bs["loco-orm/src/query/mod.rs"]
    assert q["side"] == "impl" and [e["line"] for e in q["errors"]] == [10, 42], q  # duplicate dropped
    t = bs["loco-orm-conformance/tests/arel/select.rs"]
    assert t["side"] == "test" and t["errors"][0]["code"] == "E0599"
    assert table(bs).splitlines()[-1] == "total: 2 impl errors, 1 test errors in 2 files", table(bs)
    print("bucket.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("check_json", nargs="?")
    ap.add_argument("--json", help="write buckets as JSON here")
    ap.add_argument("--file", help="print the rendered errors of this file only")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not a.check_json:
        ap.print_help()
        sys.exit(2)
    bs = buckets(a.check_json)
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(bs, f, indent=1)
    if a.file:
        print("".join(e["rendered"] for e in bs.get(a.file, {}).get("errors", [])), end="")
    else:
        print(table(bs))
    sys.exit(1 if bs else 0)


if __name__ == "__main__":
    main()

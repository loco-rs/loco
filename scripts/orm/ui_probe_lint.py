#!/usr/bin/env python3
"""Lint trybuild compile-fail probes: a probe must fail for its own reason (KPI 5).

For every `tests/ui*/<name>.stderr` that has a sibling `<name>.rs`, take the FIRST
`error[EXXXX]` (or first `error:`) diagnostic. It is an offender when it is
  - a name-resolution error (E0425 E0433 E0412 E0423 E0432 E0405 E0422 E0531), or
  - E0599 whose message says "no variant or associated item named",
    "no function or associated item named" or "no method named":
the probe then proves only that a name is missing, not the rule it claims to test.
Exception, explicit and reviewed: a line comment `// probe-expects: EXXXX` in the
probe .rs naming that code (put it at the END of the file so .stderr line numbers
stay valid).

  ui_probe_lint.py [DIR ...]    (default: every tests/ui* dir in the repo, outside target/ and research/)
  ui_probe_lint.py --self-test
Prints `file: CODE: message` per offender; exit 1 on any.
"""
import argparse
import os
import re
import sys
import tempfile

NAME_CODES = {"E0425", "E0433", "E0412", "E0423", "E0432", "E0405", "E0422", "E0531"}
E0599_RE = re.compile(r"no (variant or associated item|function or associated item|method) named")
FIRST_RE = re.compile(r"^error(?:\[(E\d{4})\])?: (.*)$")
EXPECTS_RE = re.compile(r"^\s*//\s*probe-expects:\s*(E\d{4})\b", re.M)
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def first_error(text):
    for line in text.splitlines():
        m = FIRST_RE.match(line)
        if m and not m.group(2).startswith("aborting due to"):
            return m.group(1) or "", m.group(2)
    return None


def offender(code, msg):
    return code in NAME_CODES or (code == "E0599" and E0599_RE.search(msg) is not None)


def lint_dir(d):
    bad = []
    for name in sorted(os.listdir(d)):
        if not name.endswith(".stderr"):
            continue
        rs = os.path.join(d, name[:-7] + ".rs")
        if not os.path.exists(rs):
            continue
        with open(os.path.join(d, name), encoding="utf-8", errors="replace") as f:
            fe = first_error(f.read())
        if not fe or not offender(*fe):
            continue
        with open(rs, encoding="utf-8", errors="replace") as f:
            if fe[0] in EXPECTS_RE.findall(f.read()):
                continue
        bad.append((os.path.join(d, name), fe[0], fe[1]))
    return bad


def default_dirs():
    out = []
    for dp, dns, _ in os.walk(ROOT):
        dns[:] = [x for x in dns if x not in ("target", "research", ".git", "node_modules", "worktrees")]
        if os.path.basename(dp).startswith("ui") and os.path.basename(os.path.dirname(dp)) == "tests":
            out.append(dp)
    return sorted(out)


def self_test():
    cases = [
        ("error[E0308]: mismatched types\n", "", False),
        ("error[E0425]: cannot find function `x`\n", "", True),
        ("error[E0425]: cannot find function `x`\n", "// probe-expects: E0425\n", False),
        ("error[E0425]: cannot find function `x`\n", "// probe-expects: E0599\n", True),
        ("error[E0599]: no method named `create` found\n", "", True),
        ("error[E0599]: no variant or associated item named `A` found\n", "", True),
        ("error[E0599]: the method `x` exists but its trait bounds were not satisfied\n", "", False),
        ("error[E0308]: mismatched\nerror[E0425]: later\n", "", False),
        ("error: cannot find macro `m` in this scope\n", "", False),
        ("error: aborting due to 1 previous error\n", "", False),
    ]
    with tempfile.TemporaryDirectory() as d:
        for i, (err, rs, _) in enumerate(cases):
            with open(os.path.join(d, f"c{i}.stderr"), "w") as f:
                f.write(err)
            with open(os.path.join(d, f"c{i}.rs"), "w") as f:
                f.write("fn main() {}\n" + rs)
        got = {os.path.basename(p) for p, _, _ in lint_dir(d)}
        want = {f"c{i}.stderr" for i, c in enumerate(cases) if c[2]}
        if got != want:
            print(f"self-test FAILED: got {sorted(got)} want {sorted(want)}")
            return 1
    print("ui_probe_lint self-test ok")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="*")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    bad = [b for d in (a.dirs or default_dirs()) for b in lint_dir(d)]
    for p, code, msg in bad:
        print(f"{os.path.relpath(p, ROOT)}: {code or 'error'}: {msg}")
    if bad:
        print(f"ui_probe_lint: {len(bad)} probe(s) fail for a missing name, not their rule "
              "(fix the probe, or add `// probe-expects: EXXXX` at the end of the .rs if the rule IS that)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

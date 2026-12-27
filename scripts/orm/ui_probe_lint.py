#!/usr/bin/env python3
"""Lint trybuild compile-fail probes: a probe must fail for its own reason (KPI 5, D5100).

A probe whose compiler messages are all about a name that does not exist (an unknown method, function, field, type
or path) proves that the name is missing and nothing else: a call to a made-up method always "passes". For every
`tests/ui*/<name>.stderr` with a sibling `<name>.rs` the lint reads all errors. When each of them is about an absent
name, the probe is an offender, unless the reviewed list `ui_probe_absent.toml` has it with
  - `names`: every absent name in the messages, no more and no fewer, and
  - `why`: the reason the absence itself is the refusal, e.g. that Rails raises `AssociationNotFoundError` for that name.
An entry whose probe is gone, or fails for another reason by now, is an offender too.

  ui_probe_lint.py [DIR ...]    (default: every tests/ui* dir in the repo, outside target/ and research/)
  ui_probe_lint.py --names      print the absent names of the probes that need an entry, as TOML
  ui_probe_lint.py --self-test
Prints one line per offender; exit 1 on any.
"""
import argparse
import os
import re
import sys
import tempfile
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ALLOWED = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ui_probe_absent.toml")
ERROR_RE = re.compile(r"^error(?:\[(E\d{4})\])?: (.*)$", re.M)
# Name resolution, unknown fields and unknown trait items.
ABSENT_CODES = {"E0026", "E0405", "E0407", "E0412", "E0422", "E0423", "E0425", "E0432", "E0433", "E0437",
                "E0438", "E0531", "E0560", "E0576", "E0609"}
# `no method named `x` found ..`, `no associated function or constant named `x` ..`, `no variant, .. named `x` ..`: the
# compiler lists other kinds of item from one version to the next. "the method `x` exists .., but its trait bounds were
# not satisfied" is another message, about a rule.
NO_ITEM_RE = re.compile(r"^no [a-z ,]+ named `")
NAME_RE = re.compile(r"`([^`]+)`")
# In these the first quoted text is the type, and the name comes after it.
NAME_LAST_RE = re.compile(r"(?:has no field named|does not have a field named) `([^`]+)`")


def errors(text):
    """`(code, message)` of every error but the closing count."""
    return [(m[1] or "", m[2]) for m in ERROR_RE.finditer(text) if not m[2].startswith("aborting due to")]


def absent_name(code, msg):
    """The name that does not exist, when the message is about one."""
    if code in ABSENT_CODES or (code == "E0599" and NO_ITEM_RE.match(msg)) \
            or (not code and msg.startswith("cannot find ")):
        m = NAME_LAST_RE.search(msg) or NAME_RE.search(msg)
        return m[1] if m else msg
    return None


def absent_names(text):
    """The names the errors are about, or `None` when an error is about something else (or there is none)."""
    names = [absent_name(*e) for e in errors(text)]
    return None if not names or None in names else sorted(set(names))


def probes(dirs):
    for d in dirs:
        for name in sorted(os.listdir(d)):
            if name.endswith(".stderr") and os.path.exists(os.path.join(d, name[:-7] + ".rs")):
                yield os.path.join(d, name[:-7])


def lint(dirs, allowed, root, whole):
    """`whole`: every directory was read, so an entry that no probe used is out of date."""
    bad, used = [], set()
    for path in probes(dirs):
        key = os.path.relpath(path, root)
        with open(path + ".stderr", encoding="utf-8", errors="replace") as f:
            text = f.read()
        if not errors(text):
            bad.append(f"{key}: the .stderr holds no error")
            continue
        names, entry = absent_names(text), allowed.get(key)
        if names is None:
            if entry is not None:
                bad.append(f"{key}: fails for more than an absent name; take its entry out of the list")
        elif entry is None:
            bad.append(f"{key}: fails only because {', '.join(names)} does not exist")
        elif sorted(entry.get("names", [])) != names:
            bad.append(f"{key}: the list says {sorted(entry.get('names', []))}, the messages are about {names}")
        elif len(str(entry.get("why", "")).split()) < 4:
            bad.append(f"{key}: `why` does not say why the absence is the refusal")
        used.add(key)
    if whole:
        bad += [f"{key}: listed, but there is no such probe" for key in sorted(set(allowed) - used)]
    return bad


def default_dirs():
    out = []
    for dp, dns, _ in os.walk(ROOT):
        dns[:] = [x for x in dns if x not in ("target", "research", ".git", "node_modules", "worktrees")]
        if os.path.basename(dp).startswith("ui") and os.path.basename(os.path.dirname(dp)) == "tests":
            out.append(dp)
    return sorted(out)


def self_test():
    why = "Rails raises NoMethodError for the name"
    ok = {"names": ["x"], "why": why}
    # stderr, entry of the list, whether the lint must complain
    cases = [
        ("error[E0308]: mismatched types\n", None, False),
        ("error[E0308]: mismatched types\n", ok, True),
        ("error[E0425]: cannot find function `x` in this scope\n", None, True),
        ("error[E0425]: cannot find function `x` in this scope\n", ok, False),
        ("error[E0425]: cannot find function `x` in this scope\n", {"names": ["y"], "why": why}, True),
        ("error[E0425]: cannot find function `x` in this scope\n", {"names": ["x"], "why": ""}, True),
        ("error[E0599]: no method named `x` found for struct `S`\n", None, True),
        ("error[E0599]: no associated function or constant named `x` found for struct `S`\n", None, True),
        ("error[E0599]: no variant, associated function, or constant named `x` found for enum `E`\n", None, True),
        ("error[E0599]: no function or associated item named `x` found for struct `S`\n", ok, False),
        ("error[E0609]: no field `x` on type `S`\n", ok, False),
        ("error[E0560]: struct `S` has no field named `x`\n", ok, False),
        ("error[E0599]: the method `x` exists for struct `S`, but its trait bounds were not satisfied\n", None, False),
        # One error about a rule is enough, wherever it stands.
        ("error[E0308]: mismatched\nerror[E0425]: cannot find `x`\n", None, False),
        ("error[E0425]: cannot find `x`\nerror[E0308]: mismatched\n", None, False),
        ("error[E0425]: cannot find value `x`\nerror[E0599]: no method named `y` found\n", ok, True),
        ("error: cannot find macro `x` in this scope\n", None, True),
        ("error: a rule of the macro\n", None, False),
        ("error: aborting due to 1 previous error\n", None, True),
    ]
    with tempfile.TemporaryDirectory() as d:
        allowed = {}
        for i, (err, entry, _) in enumerate(cases):
            for ext, text in (("stderr", err), ("rs", "fn main() {}\n")):
                with open(os.path.join(d, f"c{i:02}.{ext}"), "w", encoding="utf-8") as f:
                    f.write(text)
            if entry is not None:
                allowed[f"c{i:02}"] = entry
        want = [f"c{i:02}" for i, c in enumerate(cases) if c[2]]
        got = [b.split(":")[0] for b in lint([d], allowed, d, True)]
        gone = lint([d], allowed | {"nowhere": ok}, d, True)
        if got != want or len(gone) != len(want) + 1:
            print(f"self-test FAILED: got {got} want {want}; {gone[-1:]}")
            return 1
    print("ui_probe_lint self-test ok")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="*")
    ap.add_argument("--names", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    with open(ALLOWED, "rb") as f:
        allowed = tomllib.load(f)
    dirs = [os.path.abspath(d) for d in a.dirs] or default_dirs()
    if a.names:
        for path in probes(dirs):
            key = os.path.relpath(path, ROOT)
            with open(path + ".stderr", encoding="utf-8", errors="replace") as f:
                names = absent_names(f.read())
            if names and key not in allowed:
                print(f'["{key}"]\nnames = {names!r}\nwhy = ""\n'.replace("'", '"'))
        return 0
    bad = lint(dirs, allowed, ROOT, not a.dirs)
    for line in bad:
        print(line)
    if bad:
        print(f"ui_probe_lint: {len(bad)} probe(s) to look at: write one that uses real API and is refused for the rule it "
              "is about, or, when the absence is the refusal, add it to scripts/orm/ui_probe_absent.toml with the reason")
    else:
        print(f"ui_probe_lint: ok ({len(allowed)} probes on the reviewed list)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

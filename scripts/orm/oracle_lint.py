#!/usr/bin/env python3
"""Lint conformance ports (PLAN §5.3): expected values come only from the oracle.

In every .rs file under loco-orm-conformance/tests/ it rejects
  - assert!, assert_eq!, assert_ne!, debug_assert*!, assert_matches!;
  - an `if` on Dialect::current() that only returns (a skip the report cannot see;
    use oracle::rails_skipped or oracle::known_gap);
  - a literal expected value passed to oracle::check / check_err / check_errors / check_sql:
    the second argument is literal when, after removing string/char/number
    literals, it names nothing but literal-building words (Some, None, Ok, Err,
    vec, true, false, to_string, into, String, from, ...). `&users.len()` is fine,
    `&Some(3)` and `&"abc".to_string()` are not.
Comments are stripped first. Prints `file:line: message`; exit 1 on any hit.

  oracle_lint.py [DIR ...]     (default /home/user/loco/loco-orm-conformance/tests)
  oracle_lint.py --self-test
"""
import argparse
import os
import re
import sys

ASSERT_RE = re.compile(r"\b(assert|assert_eq|assert_ne|debug_assert\w*|assert_matches)!")
GATE_RE = re.compile(r"\bif\b[^{;]*\bDialect::current\(\)[^{;]*\{\s*return\s*;\s*\}")
CALL_RE = re.compile(r"(?<![.\w])(?:oracle::)?(check|check_err|check_errors|check_sql)\s*\(")
LITERAL_WORDS = {"Some", "None", "Ok", "Err", "vec", "true", "false", "to_string", "to_owned", "into",
                 "String", "from", "Vec", "new", "as", "i8", "i16", "i32", "i64", "u8", "u16", "u32",
                 "u64", "f32", "f64", "usize", "isize", "bool", "str", "b"}
LIT_RE = re.compile(r'r#*"(?:.|\n)*?"#*|b?"(?:\\.|[^"\\])*"|b?\'(?:\\.|[^\'\\])\'|\b\d[\d_]*(?:\.\d+)?(?:e-?\d+)?(?:[iuf]\d+|usize|isize)?\b')


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", lambda m: re.sub(r"[^\n]", " ", m.group(0)), text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def args_of(text, start):
    """Split the call arguments starting after '(' at `start`; returns (args, end)."""
    depth, i, cur, args, in_str = 1, start, "", [], None
    while i < len(text) and depth:
        c = text[i]
        if in_str:
            cur += c
            if c == "\\":
                cur += text[i + 1]
                i += 1
            elif c == in_str:
                in_str = None
        elif c == '"':
            in_str = c
            cur += c
        elif c in "([{":
            depth += 1
            cur += c
        elif c in ")]}":
            depth -= 1
            if depth:
                cur += c
        elif c == "," and depth == 1:
            args.append(cur)
            cur = ""
        else:
            cur += c
        i += 1
    args.append(cur)
    return [a.strip() for a in args if a.strip()], i


def is_literal(arg):
    words = set(re.findall(r"[A-Za-z_]\w*", LIT_RE.sub(" ", arg)))
    return not (words - LITERAL_WORDS)


def lint_file(path, rel):
    text = strip_comments(open(path, encoding="utf-8").read())
    out = []
    for m in ASSERT_RE.finditer(text):
        out.append(f"{rel}:{text.count(chr(10), 0, m.start()) + 1}: `{m.group(0)}` in a conformance test; use oracle::check")
    for m in GATE_RE.finditer(text):
        out.append(f"{rel}:{text.count(chr(10), 0, m.start()) + 1}: a dialect gate returns without the oracle; "
                   "use `if rails_skipped()` or `if known_gap(dialect, gap)`")
    for m in CALL_RE.finditer(text):
        args, _ = args_of(text, m.end())
        if len(args) >= 2 and is_literal(args[1]):
            out.append(f"{rel}:{text.count(chr(10), 0, m.start()) + 1}: literal expected value `{args[1]}` in {m.group(1)}")
    return sorted(out, key=lambda hit: int(hit[len(rel) + 1:].split(":", 1)[0]))


def lint(dirs):
    out = []
    for root in dirs:
        for d, _, files in sorted(os.walk(root)):
            for f in sorted(files):
                if f.endswith(".rs"):
                    p = os.path.join(d, f)
                    out += lint_file(p, os.path.relpath(p, root))
    return out


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "oracle_lint")
    got = lint([fx])
    want = [
        "bad.rs:4: `assert_eq!` in a conformance test; use oracle::check",
        "bad.rs:5: `assert!` in a conformance test; use oracle::check",
        "bad.rs:6: literal expected value `&Some(3)` in check",
        "bad.rs:7: literal expected value `&\"abc\".to_string()` in check",
        "bad.rs:8: literal expected value `&vec![1, 2, 3]` in check",
        "bad.rs:9: literal expected value `\"SELECT 1\"` in check_sql",
        "bad.rs:10: a dialect gate returns without the oracle; use `if rails_skipped()` or `if known_gap(dialect, gap)`",
        "bad.rs:12: literal expected value `&Ok(())` in check_errors",
    ]
    assert got == want, "\n".join(got)
    print("oracle_lint.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dirs", nargs="*", default=[os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "loco-orm-conformance", "tests")])
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    missing = [d for d in a.dirs if not os.path.isdir(d)]
    if missing:
        sys.exit(f"oracle_lint.py: no such dir: {', '.join(missing)}")
    out = lint(a.dirs)
    print("\n".join(out) or "oracle lint: ok")
    sys.exit(1 if out else 0)


if __name__ == "__main__":
    main()

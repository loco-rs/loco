#!/usr/bin/env python3
"""Diff SPEC §11 (the verb table) against the public items of loco-orm (D161).

Input: target/doc/loco_orm.json from
  RUSTC_BOOTSTRAP=1 scripts/orm/cargo.sh rustdoc -p loco-orm -- -Z unstable-options --output-format json
(`--build` runs it). The names a model gets from `#[model]` (`create`, `change`,
`insert_many`, ...) are read from loco-orm-macros/src/lib.rs, since rustdoc cannot see them.

Exit 1 on
  missing   a public method of a user-facing type (VERB_TYPES) whose name is in no Loco cell
            of the table and not in NOT_VERBS (accessors, conversions, plumbing)
  phantom   a row whose Status is `shipped` and whose Loco cell names no public item, no
            macro-generated method and is not attribute syntax (`#[..]`, `x = y`)
  status    a row whose Status is not `shipped`, `planned (deferred: slug)` or
            `not provided — why`, or a table without a Status column

  verb_table.py [--doc-json FILE] [--spec FILE] [--build] [--list]
  verb_table.py --self-test
"""
import argparse
import json
import os
import re
import subprocess
import sys

L = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SPEC = f"{L}/loco-orm/SPEC.md"
DOC = f"{L}/target/doc/loco_orm.json"
MACROS = f"{L}/loco-orm-macros/src/lib.rs"

# The types whose public methods are the ORM's verbs. Everything else (the migration DSL,
# renderers, error and value types) has its own SPEC sections.
VERB_TYPES = {
    "Query", "Db", "Transaction", "Savepoint", "Connection", "Cached", "Replica", "Primary",
    "HasManyOf", "HasOneOf", "BelongsToOf", "ThroughManyOf", "ThroughOneOf", "HabtmOf",
    "InsertMany", "Upsert", "UpsertOn", "Page", "Migrator",
}
# Public methods that are not verbs: constructors of option structs, accessors, conversions,
# std-shaped plumbing and builders of values that have their own SPEC section.
NOT_VERBS = set()
STATUS_RE = re.compile(r"^(shipped|planned \(deferred: [a-z0-9-]+(, [a-z0-9-]+)*\)|not provided — .+)$")
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def section(text):
    a = text.index("## 11. The verb table")
    b = text.index("\n## 12.", a)
    return text[a:b]


def rows(sec):
    """(table index, header cells, [cells]) for every markdown table row of the section."""
    out, header, t = [], None, -1
    lines = sec.split("\n")
    for i, line in enumerate(lines):
        if not line.startswith("|"):
            header = None
            continue
        cells = [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]
        if header is None:
            header, t = cells, t + 1
            continue
        if all(re.fullmatch(r":?-+:?", c) for c in cells):
            continue
        out.append((t, header, cells))
    return out


def macro_methods():
    src = open(MACROS).read()
    return set(re.findall(r"pub (?:async |const )*fn (\w+)", src))


def is_hidden(item):
    return "doc(hidden)" in json.dumps(item.get("attrs", []))


def api_methods(doc):
    """name -> set of owning type names, for public inherent methods and public trait methods."""
    index = doc["index"]
    out = {}
    for item in index.values():
        inner = item.get("inner")
        if not isinstance(inner, dict) or "impl" not in inner:
            continue
        imp = inner["impl"]
        if imp.get("is_synthetic") or imp.get("blanket_impl") or imp.get("trait"):
            continue
        ty = imp["for"].get("resolved_path", {}).get("path", "").rsplit("::", 1)[-1] or imp["for"].get("resolved_path", {}).get("name", "")
        for mid in imp["items"]:
            m = index.get(str(mid))
            if not m or "function" not in (m.get("inner") or {}):
                continue
            if m.get("visibility") != "public" or is_hidden(m) or m["name"].startswith("__"):
                continue
            out.setdefault(m["name"], set()).add(ty)
    return out


def api_names(doc):
    """Every public item name (functions, types, traits, modules, variants)."""
    names = set()
    for item in doc["index"].values():
        if item.get("name") and not is_hidden(item) and item.get("visibility") in ("public", "default"):
            names.add(item["name"])
    return names


def check(spec_text, methods, names, macros):
    sec = section(spec_text)
    problems, loco_words = [], set()
    for t, header, cells in rows(sec):
        if len(header) < 3 or header[0].split()[0] not in ("AR", "AR / Lv") and header[0] not in ("AR / Lv", "AR"):
            continue
        if "Status" not in header:
            problems.append(("status", f"table {t} has no Status column ({' | '.join(header)})"))
            continue
        loco, status = cells[header.index("Loco")], cells[header.index("Status")]
        loco_words |= set(WORD.findall(loco))
        if not STATUS_RE.match(status):
            problems.append(("status", f"`{loco[:50]}`: bad Status `{status}`"))
            continue
        if status == "shipped" and header[1] == "Loco":
            ids = set(WORD.findall(loco))
            if not re.search(r"\.\w+\(|\w+::\w+", loco):
                continue
            attr = "#[" in loco or re.search(r"\b\w+ = ", loco) or re.search(r"`[a-z_]+ = ", loco)
            if not (ids & (names | macros | set(methods))) and not attr:
                problems.append(("phantom", f"shipped row names no item: {loco[:70]}"))
    for name, types in sorted(methods.items()):
        if not (types & VERB_TYPES) or name in NOT_VERBS:
            continue
        if name not in loco_words:
            problems.append(("missing", f"`{name}` ({', '.join(sorted(types & VERB_TYPES))}) is in no row of §11"))
    return problems


def self_test():
    spec = "## 11. The verb table\n\n| AR | Loco | Status | Note |\n|---|---|---|---|\n| find | `Post::find` | shipped | |\n| ghost | `Post::ghost` | shipped | |\n| odd | `x` | maybe | |\n\n## 12. x\n"
    m = {"find": {"Query"}, "extra": {"Query"}}
    got = check(spec, m, {"find"}, set())
    kinds = sorted(k for k, _ in got)
    assert kinds == ["missing", "phantom", "status"], got
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--doc-json", default=DOC)
    ap.add_argument("--spec", default=SPEC)
    ap.add_argument("--build", action="store_true")
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if a.build or not os.path.exists(a.doc_json):
        env = dict(os.environ, RUSTC_BOOTSTRAP="1")
        subprocess.run([f"{L}/scripts/orm/cargo.sh", "rustdoc", "-p", "loco-orm", "--", "-Z", "unstable-options",
                        "--output-format", "json"], env=env, check=True, capture_output=True, cwd=L)
    doc = json.load(open(a.doc_json))
    problems = check(open(a.spec).read(), api_methods(doc), api_names(doc), macro_methods())
    for kind, detail in problems:
        print(f"{kind}: {detail}")
    if a.list:
        print(f"{len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main() or 0)

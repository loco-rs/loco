#!/usr/bin/env python3
"""Layering rules of PLAN §1.3, checked by grepping `use` and qualified paths.

  1. sea_query appears only under loco-orm/src/render/.
  2. sqlx and sea_query_sqlx appear only under driver/ (sqlx also under raw/).
  3. Module dependencies point one way: model/relation/persist/... -> query/cond
     -> render -> driver; schema and migrate use only render and driver; shared
     modules (error, value, ...) import only shared modules.
  4. loco-orm never depends on loco-rs or axum, and uses no tokio task-locals.
Comments are stripped before matching; `super::` paths are not followed.
Prints one `file:line: message` per violation; exit 1 if any.

  layers.py [--crate DIR]      (default /home/user/loco/loco-orm)
  layers.py --self-test
"""
import argparse
import os
import re
import sys

# Rank: a module may import modules of equal or lower rank (rule 3). Shared = 0.
RANK = {"model": 4, "relation": 4, "preload": 4, "persist": 4, "validate": 4, "hooks": 4,
        "paginate": 4, "tx": 4, "query": 3, "cond": 3, "column": 3, "render": 2, "driver": 1,
        "raw": 1, "error": 0, "value": 0, "types": 0}
RESTRICTED = {"schema": {"render", "driver"}, "migrate": {"render", "driver", "schema"}}
EXEMPT = {"lib", "prelude"}  # the crate root and the prelude re-export everything
EXTERNAL = [  # (regex, modules where allowed)
    (re.compile(r"\bsea_query_sqlx\b"), {"driver"}),
    (re.compile(r"\bsea_query\b(?!_)"), {"render"}),
    (re.compile(r"\bsqlx\b"), {"driver", "raw"}),
    (re.compile(r"\b(loco_rs|axum)\b"), set()),
    (re.compile(r"\btask_local!"), set()),
]


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def module_of(rel):
    first = rel.split(os.sep)[0]
    return first[:-3] if first.endswith(".rs") else first


def crate_refs(text):
    """(line, module) for every `crate::<module>` reference, including `use crate::{a::X, b}`."""
    for m in re.finditer(r"\bcrate::(\{|\w+)", text):
        line = text.count("\n", 0, m.start()) + 1
        if m.group(1) != "{":
            yield line, m.group(1)
            continue
        depth, i, parts, cur = 1, m.end(), [], ""
        while i < len(text) and depth:
            c = text[i]
            depth += (c == "{") - (c == "}")
            if depth == 1 and c == ",":
                parts.append(cur)
                cur = ""
            elif depth:
                cur += c
            i += 1
        for part in parts + [cur]:
            name = re.match(r"\s*(\w+)", part)
            if name and name.group(1) != "self":
                yield line, name.group(1)


def check_file(path, rel):
    mod = module_of(rel)
    text = strip_comments(open(path, encoding="utf-8").read())
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        for rx, allowed in EXTERNAL:
            m = rx.search(line)
            if m and mod not in allowed:
                out.append(f"{rel}:{n}: `{m.group(0)}` not allowed in module `{mod}`")
    if mod in EXEMPT:
        return out
    for n, dep in crate_refs(text):
        if dep == mod or dep in EXEMPT:
            continue
        if mod in RESTRICTED:
            ok = dep in RESTRICTED[mod] or RANK.get(dep) == 0
        elif mod not in RANK:
            out.append(f"{rel}:{n}: module `{mod}` is unclassified (add it to RANK in layers.py)")
            continue
        elif dep in RESTRICTED:
            ok = False
        else:
            ok = dep in RANK and RANK[dep] <= RANK[mod] and (RANK[mod] > 0 or RANK[dep] == 0)
        if not ok:
            out.append(f"{rel}:{n}: `{mod}` must not depend on `{dep}`")
    return out


def check_manifest(crate):
    cargo = os.path.join(crate, "Cargo.toml")
    if not os.path.exists(cargo):
        return []
    text = strip_comments(open(cargo).read().replace("#", "//"))
    return [f"Cargo.toml:{n}: loco-orm must not depend on `{m.group(1)}`"
            for n, l in enumerate(text.splitlines(), 1) for m in [re.match(r"^\s*(loco-rs|axum)\s*[=.]", l)] if m]


def check(crate):
    src, out = os.path.join(crate, "src"), check_manifest(crate)
    for d, _, files in sorted(os.walk(src)):
        for f in sorted(files):
            if f.endswith(".rs"):
                p = os.path.join(d, f)
                out += check_file(p, os.path.relpath(p, src))
    return sorted(out)


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "layers", "loco-orm")
    got = check(fx)
    want = [
        "Cargo.toml:6: loco-orm must not depend on `axum`",
        "driver/mod.rs:3: `driver` must not depend on `query`",
        "model.rs:2: `sea_query` not allowed in module `model`",
        "query/mod.rs:4: `query` must not depend on `model`",
        "raw.rs:1: `sea_query_sqlx` not allowed in module `raw`",
        "render/mod.rs:5: `sqlx` not allowed in module `render`",
        "schema.rs:2: `schema` must not depend on `query`",
    ]
    assert got == want, "\n".join(got)
    print("layers.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--crate", default="/home/user/loco/loco-orm")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not os.path.isdir(os.path.join(a.crate, "src")):
        sys.exit(f"layers.py: no {a.crate}/src")
    out = check(a.crate)
    print("\n".join(out) or "layers: ok")
    sys.exit(1 if out else 0)


if __name__ == "__main__":
    main()

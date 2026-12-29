#!/usr/bin/env python3
"""Layering rules of PLAN §1.3, checked by grepping `use` and qualified paths.

  1. sea_query and sea_query_sqlx appear nowhere (D142 S7: the SQL writer is Loco's own).
  2. sqlx appears only under driver/.
  3. Module dependencies point one way, by RANK below: the API layer (D64: query, model, load, write/
     expr, scope, raw) > exec > driver > render > ast > types > error. `types` may
     name only the driver's `Row`, through `crate::driver::Row`.
  4. loco-orm never depends on loco-rs or axum, and uses no tokio task-locals.
Comments are stripped before matching; `super::` paths are not followed.
Prints one `file:line: message` per violation; exit 1 if any.

  layers.py [--crate DIR]      (default /home/user/loco/loco-orm)
  layers.py --self-test
"""
import argparse
import os
import re
import shutil
import sys
import tempfile

# Rank: a module may import modules of equal or lower rank (rule 3). Shared = 0.
# Real modules of loco-orm/src (D63.6). model, load, write, expr, scope and raw are peers that
# call each other; `query` builds them and ranks above all. `render` and `driver` sit below `exec`.
RANK = {"error": 0, "types": 1, "ast": 2, "render": 3, "driver": 4, "exec": 5,
        "expr": 6, "scope": 6, "write": 6, "upsert": 6, "raw": 6, "model": 6, "load": 6, "query": 6,
        "migrate": 6, "insert_select": 6, "validate": 6, "messages": 6, "locale": 6, "zone": 6, "unprepared": 4,
        "query_logs": 5, "statement_cache": 6, "integration": 6, "password": 6,
        "present": 6, "filter": 6, "inspect": 6, "multiparameter": 6, "serialized": 6, "coded": 6, "serializable": 6,
        "pg_value": 1, "array_text": 1, "pg_func": 6, "fixtures": 6, "structure": 6,
        "pool_settings": 6, "connection_pool": 4, "database_url": 6, "integrity": 6, "constraints": 6,
        "crypto": 6, "encryption": 6, "encryption_case": 6, "encryption_context": 6, "key_provider": 6, "msgpack": 6, "query_assertions": 6, "tracked": 6, "col": 6, "set_at": 6, "console": 6}  # D399: coded text columns and trimmed JSON (D396 modules) sit with the API layer; D272: AT presence/attribute-filter/serialized model features  # D230: query logs are written by exec; the statement cache sits on query  # D84 insert_select; D64: one API layer; D72: migrate sits beside it
# D1958: array_text (PG array text codec) is a value codec beside pg_value.
# D1953: query_assertions (D2702) is a test helper on Db and sits with the API layer.
RESTRICTED = {}  # module -> the only modules it may import (none at present)
# (module, dep) pairs allowed upward, and only for the symbol named: `types` decodes from the
# driver's `Row` through the re-export `crate::driver::Row` (D63.6).
ONLY_SYMBOL = {("types", "driver"): re.compile(r"\bdriver::(Row\b|\{[^}]*\bRow\b)"),
               ("pg_value", "driver"): re.compile(r"\bdriver::(Row\b|\{[^}]*\bRow\b)")}
EXEMPT = {"lib", "prelude"}  # the crate root and the prelude re-export everything
EXTERNAL = [  # (regex, modules where allowed)
    (re.compile(r"\bsea_query_sqlx\b"), set()),
    (re.compile(r"\bsea_query\b(?!_)"), set()),
    (re.compile(r"\bsqlx\b"), {"driver"}),
    (re.compile(r"\b(loco_rs|axum)\b"), set()),
    (re.compile(r"\btask_local!"), {"encryption_context", "locale", "zone", "unprepared", "exec"}),  # D1039: I18n.with_locale scope; D1993: Time.use_zone scope; D1998: unprepared_statement scope; D3822: Db::scope / transaction self-scope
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
    lines = text.splitlines()
    for n, dep in crate_refs(text):
        if dep == mod or dep in EXEMPT:
            continue
        if (mod, dep) in ONLY_SYMBOL and ONLY_SYMBOL[(mod, dep)].search(lines[n - 1]):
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
            for n, l in enumerate(text.splitlines(), 1)
            for m in [re.match(r"^\s*(loco-rs|axum|sea-query|sea-query-sqlx)\s*[=.]", l)] if m]


def check(crate):
    src, out = os.path.join(crate, "src"), check_manifest(crate)
    for d, _, files in sorted(os.walk(src)):
        for f in sorted(files):
            if f.endswith(".rs"):
                p = os.path.join(d, f)
                out += check_file(p, os.path.relpath(p, src))
    return sorted(out)


def self_test():
    # The bad example names a crate that does not exist; it stands for sea-query here, so that no source file
    # of the repository names that crate (D6468).
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "layers", "loco-orm")
    with tempfile.TemporaryDirectory() as tmp:
        bad = os.path.join(tmp, "loco-orm")
        shutil.copytree(fx, bad)
        for d, _, files in os.walk(bad):
            for f in files:
                p = os.path.join(d, f)
                text = open(p).read().replace("no_such_writer", "sea_query").replace("no-such-writer", "sea-query")
                open(p, "w").write(text)
        got = check(bad)
    want = [
        "Cargo.toml:5: loco-orm must not depend on `sea-query`",
        "Cargo.toml:6: loco-orm must not depend on `axum`",
        "driver/mod.rs:3: `driver` must not depend on `query`",
        "model.rs:2: `sea_query` not allowed in module `model`",
        "raw.rs:1: `sea_query_sqlx` not allowed in module `raw`",
        "raw.rs:2: `sqlx` not allowed in module `raw`",
        "render/mod.rs:1: `render` must not depend on `driver`",
        "render/mod.rs:2: `sea_query` not allowed in module `render`",
        "render/mod.rs:5: `sqlx` not allowed in module `render`",
        "types.rs:2: `types` must not depend on `driver`",
        "types.rs:3: `types` must not depend on `query`",
    ]
    assert got == want, "\n".join(got)
    print("layers.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--crate", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "loco-orm"))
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

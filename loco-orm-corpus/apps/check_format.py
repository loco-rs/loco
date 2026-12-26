#!/usr/bin/env python3
"""Format checker for corpus app specs (stdlib only). Usage: python3 check_format.py"""
import re, sys, pathlib, tomllib

HERE = pathlib.Path(__file__).resolve().parent
TAX = HERE.parent / "maturity" / "taxonomy.toml"
DIALECTS = {"sqlite", "postgres"}  # D31: MySQL dropped
errors = []


def err(msg):
    errors.append(msg)


def taxonomy_ids():
    t = tomllib.loads(TAX.read_text())
    ids = set()
    for e in t.get("S", []):
        ids.add("S." + e["id"])
    for k in t.get("C", {}).get("values", {}):
        ids.add("C." + k)
    for k in t.get("E", {}).get("values", {}):
        ids.add("E." + k)
    return ids


def check_invariants(app, path):
    lines = path.read_text().split("\n")
    blocks, cur = [], None
    for n, ln in enumerate(lines, 1):
        m = re.match(r"-- @(\w+)\s*(.*)$", ln)
        if m:
            key, val = m.group(1), m.group(2).strip()
            if key == "id":
                cur = {"id": val, "line": n, "tags": {}, "sql": []}
                blocks.append(cur)
            elif cur is None:
                err(f"{path}:{n}: @{key} before any @id")
            elif cur["sql"]:
                err(f"{path}:{n}: @{key} after SQL in block {cur['id']}")
            else:
                cur["tags"][key] = val
        elif cur is not None and ln.strip() and not ln.lstrip().startswith("--"):
            cur["sql"].append(ln)
    if not blocks:
        err(f"{path}: no @id blocks")
    seen = {}
    pat = re.compile(rf"^{re.escape(app)}\.inv\d\d[a-z]?$")
    for b in blocks:
        where = f"{path}:{b['line']} ({b['id']})"
        if not pat.match(b["id"]):
            err(f"{where}: id must match {app}.invNN[a-z]")
        for need in ("dialects", "desc"):
            if not b["tags"].get(need):
                err(f"{where}: missing @{need}")
        if not "".join(b["sql"]).strip():
            err(f"{where}: empty SQL")
        ds = [d.strip() for d in b["tags"].get("dialects", "").split(",") if d.strip()]
        if ds == ["all"]:
            ds = sorted(DIALECTS)
        bad = set(ds) - DIALECTS
        if bad:
            err(f"{where}: bad dialects {sorted(bad)}")
        prev = seen.setdefault(b["id"], {})
        for d in ds:
            if d in prev:
                err(f"{where}: dialect {d} already defined for this id at line {prev[d]}")
            prev[d] = b["line"]
        sql = "\n".join(b["sql"])
        sql_nostr = re.sub(r"'(?:[^']|'')*'", "''", sql)
        used = set(re.findall(r"(?<![:\w]):([a-z_]\w*)", sql_nostr))
        declared = set(re.findall(r":(\w+)\s*=", b["tags"].get("params", "")))
        if used - declared:
            err(f"{where}: params used but not declared in @params: {sorted(used - declared)}")
    return len(blocks)


def main():
    tax = taxonomy_ids()
    apps = sorted(p.parent.name for p in HERE.glob("*/SPEC.md"))
    nblocks = ncited = 0
    for app in apps:
        inv = HERE / app / "invariants.sql"
        if not inv.exists():
            err(f"{inv}: missing")
        else:
            nblocks += check_invariants(app, inv)
        spec = HERE / app / "SPEC.md"
        for n, ln in enumerate(spec.read_text().split("\n"), 1):
            ln = ln.replace("no-taxonomy-id:", "")
            for m in re.finditer(r"(?<![A-Za-z0-9_.])([SCE])\.([a-z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)*)", ln):
                tok = m.group(0).rstrip(".")
                ncited += 1
                if tok not in tax and not any(t.startswith(tok + ".") for t in tax):
                    err(f"{spec}:{n}: id {tok} not in taxonomy.toml")
    print(f"apps={len(apps)} invariant_blocks={nblocks} ids_cited={ncited} taxonomy_ids={len(tax)}")
    for e in errors:
        print("ERROR", e)
    print("FAIL" if errors else "PASS")
    return 1 if errors else 0


sys.exit(main())

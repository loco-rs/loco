#!/usr/bin/env python3
"""Generate loco-orm-conformance/src/schema/ from the Rails test-schema dumps.

Reads oracle/schema/{sqlite,postgres}.sql, writes one `#[model]` struct per
table (SPEC.md 2.1-2.4 syntax, no relations), bucketed by first letter, plus
mod.rs and columns.tsv. PostgreSQL types win; the SQLite type is noted in a
comment where the dialects differ. Run:  python3 tools/gen_schema.py
"""
import os, re, sys, collections

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCHEMA_IN = os.path.join(ROOT, "oracle", "schema")
OUT = os.path.join(ROOT, "src", "schema")

# Integer columns Rails declares as `enum :col, {..}`: (table, column) -> enum in src/int_enums.rs.
INT_ENUMS = {("books", "last_read"): "LastRead", ("companies", "status"): "CompanyStatus"}

RUST_KW = set("""as break const continue crate else enum extern false fn for if impl in let loop match mod move mut pub ref
return self Self static struct super trait true type unsafe use where while async await dyn abstract become box do final
macro override priv typeof unsized virtual yield try gen""".split())
# SPEC 11 verbs / inherent names a field must not shadow (2.6); conservative superset
VERBS = set("""find find_many find_by filter all first last one take order order_by reorder limit offset select ids distinct
group group_by having count sum average minimum maximum exists join left_join with with_count none lock scope scopes new create
update change delete touch reload preload upsert explain query insert_many keyset paginate batches stream key
changes save destroy refresh fresh validate hooks db table columns""".split())
RESERVED_TYPES = set("Id Json Date Time Timestamp Decimal Uuid String Option Vec Model Result Error Query Cond Db Self Box".split())


def scan_parens(text, start):
    """text[start] == '('; return index of the matching ')' (quote aware)."""
    depth, i, q = 0, start, None
    while i < len(text):
        c = text[i]
        if q:
            if c == q:
                if text[i + 1:i + 2] == q:
                    i += 1
                else:
                    q = None
        elif c in "'\"":
            q = c
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    raise ValueError("unbalanced")


def split_top(body):
    parts, depth, q, cur = [], 0, None, []
    i = 0
    while i < len(body):
        c = body[i]
        if q:
            cur.append(c)
            if c == q:
                if body[i + 1:i + 2] == q:
                    cur.append(body[i + 1]); i += 1
                else:
                    q = None
        elif c in "'\"":
            q = c; cur.append(c)
        elif c == "(":
            depth += 1; cur.append(c)
        elif c == ")":
            depth -= 1; cur.append(c)
        elif c == "," and depth == 0:
            parts.append("".join(cur).strip()); cur = []
        else:
            cur.append(c)
        i += 1
    if "".join(cur).strip():
        parts.append("".join(cur).strip())
    return parts


def unq(s):
    s = s.strip()
    if s.startswith('"') and s.endswith('"'):
        return s[1:-1].replace('""', '"')
    return s


def table_name(raw):
    raw = raw.strip()
    m = re.match(r'^(?:public\.)?("(?:[^"]|"")+"|\w+)$', raw)
    return unq(m.group(1)) if m else unq(raw)


def parse_col(item, dialect):
    m = re.match(r'^("(?:[^"]|"")+"|\w+)\s+(.*)$', item, re.S)
    name, rest = unq(m.group(1)), m.group(2)
    tm = re.match(r"^(.*?)(?= DEFAULT | NOT NULL| NULL| GENERATED| COLLATE| CONSTRAINT| CHECK| PRIMARY KEY|$)", rest, re.S)
    typ = tm.group(1).strip()
    tail = rest[len(tm.group(1)):]
    d = re.search(r"\bDEFAULT\s+(.*?)(?=\s+(?:NOT NULL|NULL|GENERATED|COLLATE|CONSTRAINT|CHECK|PRIMARY KEY)\b|$)", tail, re.S)
    default = d.group(1).strip().replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t") if d else ""
    gen = "GENERATED ALWAYS AS" in tail
    nn = "NOT NULL" in tail
    pk = "PRIMARY KEY" in tail
    auto = "AUTOINCREMENT" in tail
    return dict(name=name, type=typ, default=default, nullable=not (nn or pk), pk=pk, auto=auto, generated=gen)


def parse_sqlite(path):
    t = open(path, encoding="utf-8").read()
    tables = collections.OrderedDict()
    for m in re.finditer(r'^CREATE TABLE ("(?:[^"]|"")+"|\w+) \(', t, re.M):
        name = unq(m.group(1))
        end = scan_parens(t, m.end() - 1)
        cols, pkcols = [], []
        for item in split_top(t[m.end():end]):
            if re.match(r"^(CONSTRAINT|PRIMARY KEY|FOREIGN KEY|UNIQUE|CHECK)\b", item):
                pm = re.search(r"PRIMARY KEY\s*\(([^)]*)\)", item)
                if pm:
                    pkcols = [unq(x) for x in pm.group(1).split(",")]
                continue
            c = parse_col(item, "sqlite")
            cols.append(c)
        if not pkcols:
            pkcols = [c["name"] for c in cols if c["pk"]]
        tables[name] = dict(cols=cols, pk=pkcols)
    return tables


def parse_pg(path):
    t = open(path, encoding="utf-8").read()
    tables = collections.OrderedDict()
    inherits = {}
    for m in re.finditer(r'^CREATE TABLE ((?:public\.)?(?:"(?:[^"]|"")+"|\w+)) \(', t, re.M):
        name = table_name(m.group(1))
        end = scan_parens(t, m.end() - 1)
        cols = []
        for item in split_top(t[m.end():end]):
            if re.match(r"^(CONSTRAINT|PRIMARY KEY|FOREIGN KEY|UNIQUE|CHECK|EXCLUDE|LIKE)\b", item):
                continue
            cols.append(parse_col(item, "pg"))
        tail = t[end + 1:end + 200].split(";")[0]
        im = re.search(r"INHERITS \(([^)]*)\)", tail)
        if im:
            inherits[name] = table_name(im.group(1))
        tables[name] = dict(cols=cols, pk=[], auto=set())
    for name, parent in inherits.items():
        if not tables[name]["cols"]:
            tables[name]["cols"] = [dict(c) for c in tables[parent]["cols"]]
            tables[name]["inherits"] = parent
    for m in re.finditer(r'^ALTER TABLE (?:ONLY )?((?:public\.)?(?:"(?:[^"]|"")+"|\w+))\s+ADD CONSTRAINT (?:"[^"]+"|\w+) PRIMARY KEY \(([^)]*)\);', t, re.M):
        n = table_name(m.group(1))
        if n in tables:
            tables[n]["pk"] = [unq(x) for x in m.group(2).split(",")]
    for m in re.finditer(r"^ALTER TABLE (?:ONLY )?((?:public\.)?(?:\"(?:[^\"]|\"\")+\"|\w+)) ALTER COLUMN (\"[^\"]+\"|\w+) SET DEFAULT (.*);$", t, re.M):
        n = table_name(m.group(1))
        for c in tables.get(n, {}).get("cols", []):
            if c["name"] == unq(m.group(2)):
                if "nextval(" in m.group(3):
                    c["auto"] = True
                else:
                    c["default"] = m.group(3)
    for m in re.finditer(r"^ALTER TABLE ((?:public\.)?(?:\"(?:[^\"]|\"\")+\"|\w+)) ALTER COLUMN (\"[^\"]+\"|\w+) ADD GENERATED", t, re.M):
        n = table_name(m.group(1))
        for c in tables.get(n, {}).get("cols", []):
            if c["name"] == unq(m.group(2)):
                c["auto"] = True
    for tb in tables.values():
        for c in tb["cols"]:
            if c["name"] in tb["pk"]:
                c["nullable"] = False
    return tables


# ---- type mapping -------------------------------------------------------
class Unmapped(Exception):
    pass


def map_pg(typ):
    """-> (rust, attrs[list]) or raise Unmapped."""
    ty = typ.strip()
    if ty.endswith("[]"):
        # loco-orm has no SqlType for arrays (gap, noted in the README)
        raise Unmapped("array column: loco-orm has no array SqlType")
    m = re.match(r"^character varying(?:\((\d+)\))?$", ty)
    if m:
        return "String", ([f"max_len = {m.group(1)}"] if m.group(1) else [])
    m = re.match(r"^character\((\d+)\)$", ty)
    if m:
        return "String", [f"char({m.group(1)})"]
    m = re.match(r"^numeric(?:\((\d+)(?:,\s*(\d+))?\))?$", ty)
    if m:
        if not m.group(1):
            raise Unmapped("numeric without precision/scale (SPEC 2.3 requires decimal(p, s))")
        return "Decimal", [f"decimal({m.group(1)}, {m.group(2) or 0})"]
    m = re.match(r"^timestamp(?:\(\d\))? (with|without) time zone$", ty)
    if m:
        return ("Timestamp" if m.group(1) == "with" else "NaiveDateTime"), []
    if ty == "timestamp":
        return "NaiveDateTime", []
    if re.match(r"^time(?:\(\d\))?(?: without time zone)?$", ty):
        return "Time", []
    simple = {"bigint": "i64", "integer": "i32", "smallint": "i16", "boolean": "bool", "text": "String",
              "real": "f32", "double precision": "f64", "bytea": "Vec<u8>", "date": "Date", "uuid": "Uuid",
              "json": "Json<serde_json::Value>", "jsonb": "Json<serde_json::Value>"}
    if ty in simple:
        return simple[ty], []
    raise Unmapped(ty)


def map_sqlite(typ):
    ty = typ.strip().lower()
    m = re.match(r"^(\w+)(?:\((\d+)(?:,\s*(\d+))?\))?$", ty)
    if not m:
        raise Unmapped(ty)
    base, a, b = m.groups()
    if base == "integer":
        if a:
            n = int(a)
            return ("i16" if n <= 2 else "i32" if n <= 4 else "i64"), []
        return "i64", []
    if base == "bigint":
        return "i64", []
    if base == "varchar":
        return "String", ([f"max_len = {a}"] if a else [])
    if base == "char":
        return "String", [f"char({a})"] if a else []
    if base == "text":
        return "String", []
    if base == "float":
        return ("f32" if a and int(a) <= 24 else "f64"), []
    if base == "decimal":
        if not a:
            raise Unmapped("decimal without precision/scale (SPEC 2.3 requires decimal(p, s))")
        return "Decimal", [f"decimal({a}, {b or 0})"]
    if base == "blob":
        return "Vec<u8>", []
    if base == "datetime":
        return "NaiveDateTime", []
    if base in ("date", "time", "boolean", "json"):
        return {"date": "Date", "time": "Time", "boolean": "bool", "json": "Json<serde_json::Value>"}[base], []
    raise Unmapped(ty)


# ---- naming ---------------------------------------------------------------
def snake(s):
    s = re.sub(r"[^0-9A-Za-z_]", "_", s)
    s = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", s)
    return s.lower()


def singular(w):
    if w.endswith("ies") and len(w) > 4:
        return w[:-3] + "y"
    if w.endswith(("sses", "xes", "ches", "shes")):
        return w[:-2]
    if w.endswith(("ss", "us", "is")) or not w.endswith("s"):
        return w
    return w[:-1]


def struct_name(tbl, used):
    parts = [p for p in re.split(r"[^0-9A-Za-z]+", tbl) if p]
    if parts:
        parts[-1] = singular(parts[-1]) if parts[-1].islower() else parts[-1]
    n = "".join(p[0].upper() + p[1:] for p in parts)
    if not n or n[0].isdigit():
        n = "T" + n
    if n in RESERVED_TYPES:
        n += "Row"
    base, i = n, 2
    while n in used:
        n = f"{base}{i}"; i += 1
    used.add(n)
    return n


def field_name(col):
    f = snake(col)
    if not f or f[0].isdigit():
        f = "c_" + f
    renamed = f != col
    if f in RUST_KW or f in VERBS or f == "self":
        f += "_"
        renamed = True
    return f, renamed


def rs(s):
    return s.replace("\\", "\\\\").replace('"', '\\"')


def main():
    sq = parse_sqlite(os.path.join(SCHEMA_IN, "sqlite.sql"))
    pg = parse_pg(os.path.join(SCHEMA_IN, "postgres.sql"))
    names = sorted(set(sq) | set(pg), key=lambda s: (s.lower(), s))
    names = [n for n in names if n != "schema_migrations"] if False else names
    used, rows, unmapped, notes = set(), [], [], []
    buckets = collections.OrderedDict()
    tsv = ["table\tcolumn\tsqlite_type\tpg_type\tnullable\tdefault\trust_type"]
    ncols = 0
    for tb in names:
        s, p = sq.get(tb), pg.get(tb)
        base = p or s
        scols = {c["name"]: c for c in (s["cols"] if s else [])}
        pcols = {c["name"]: c for c in (p["cols"] if p else [])}
        # pair names that PostgreSQL truncated to 63 chars
        alias = {}
        if s and p:
            for pn in pcols:
                if pn not in scols:
                    cand = [sn for sn in scols if len(pn) == 63 and sn.startswith(pn)]
                    if cand:
                        alias[pn] = cand[0]
        order = [c["name"] for c in base["cols"]]
        if s and p:
            order += [n for n in scols if n not in pcols and n not in alias.values()]
        pk = p["pk"] if p else s["pk"]
        sname = struct_name(tb, used)
        dialects = "postgres+sqlite" if s and p else ("postgres only" if p else "sqlite only")
        pkset = set(pk)
        if len(pk) > 1:
            # the macro wants the key fields in struct (column) order
            pk = sorted(pk, key=lambda k: order.index(k) if k in order else len(order))
        out = [f"/// Table `{tb}` ({dialects})."]
        if p and p.get("inherits"):
            out.append(f"/// Inherits the columns of `{p['inherits']}` (PostgreSQL INHERITS).")
        attr = [f'table = "{rs(tb)}"']
        if len(pk) > 1:
            if len(pk) > 4:
                out.append(f"/// NOTE: {len(pk)}-column primary key; SPEC 2.2 allows 2-4 columns.")
            attr.append("key = (" + ", ".join(field_name(k)[0] for k in pk) + ")")
        out.append("#[model(" + ", ".join(attr) + ")]")
        out.append(f"pub struct {sname} {{")
        for cn in order:
            pc = pcols.get(cn)
            sc = scols.get(cn) or scols.get(alias.get(cn, ""))
            c = pc or sc
            pgt = pc["type"] if pc else ""
            sqt = sc["type"] if sc else ""
            rust, attrs, why = None, [], None
            try:
                rust, attrs = map_pg(pgt) if pc else map_sqlite(sqt)
            except Unmapped as e:
                why = str(e)
            note = ""
            if pc and sc:
                try:
                    srust, sattrs = map_sqlite(sqt)
                    ints = {"i16", "i32", "i64"}
                    if rust and srust != rust and not ({rust, srust} <= ints):
                        note = f"sqlite: {sqt}"
                    elif rust and sattrs != attrs and rust == srust and rust not in ints:
                        note = f"sqlite: {sqt}"
                except Unmapped:
                    note = f"sqlite: {sqt}"
            default = c["default"] or ("auto" if (pc or sc) and c.get("auto") else "")
            if pc and pc.get("auto"):
                default = default or "auto"
            tsv_rust = ""
            ncols += 1
            if rust is None:
                out.append(f"    // unmapped: {cn} {pgt or sqt}")
                unmapped.append((tb, cn, pgt or sqt, why))
                tsv.append("\t".join([tb, cn, sqt, pgt, "yes" if c["nullable"] else "no", default, f"UNMAPPED({why})"]))
                continue
            f, renamed = field_name(cn)
            is_key = cn in pkset
            nullable = c["nullable"] and not is_key
            if len(pk) == 1 and is_key:
                if f == "id" and rust in ("i64", "i32", "i16"):
                    ty = f"Id<{sname}>" if rust == "i64" else f"Id<{sname}, {rust}>"
                    attrs_line = []
                else:
                    ty = rust
                    attrs_line = ["#[primary_key]"]
                    if default and default != "auto":
                        attrs_line.append("#[column(default)]")
            else:
                ty = f"Option<{rust}>" if nullable else rust
                attrs_line = []
            if is_key and len(pk) > 1:
                ty = rust
            if (tb, cn) in INT_ENUMS and not is_key:
                # Rails `enum :last_read, { unread: 0, .. }` is a `#[db_enum(int)]` (D191).
                enum_ty = "crate::int_enums::" + INT_ENUMS[(tb, cn)]
                ty = f"Option<{enum_ty}>" if nullable else enum_ty
            colattrs = list(attrs)
            if renamed:
                colattrs.insert(0, f'name = "{rs(cn)}"')
            if default and not is_key:
                colattrs.append("default") if not c.get("generated") else colattrs.append("default")
            tsv_rust = ty
            tsv.append("\t".join([tb, cn, sqt, pgt, "yes" if c["nullable"] else "no", default, ty]))
            if colattrs:
                attrs_line.append("#[column(" + ", ".join(colattrs) + ")]")
            if cn in ("created_at", "updated_at") and ty != "Timestamp":
                # Rails' timestamps are `timestamp without time zone` and may be NULL;
                # loco-orm manages only a NOT NULL `Timestamp`, so these are unmanaged.
                attrs_line.append("#[timestamp(none)]")
            for a in attrs_line:
                out.append("    " + a)
            tail = []
            if note:
                tail.append(note)
            if c.get("generated"):
                tail.append("generated column (STORED); read-only in the database")
            out.append(f"    pub {f}: {ty}," + (f" // {'; '.join(tail)}" if tail else ""))
        out.append("}")
        out.append(f"crate::ser_model!({sname});")
        if len(pk) == 0 or len(pk) > 4:
            # loco-orm supports one to four key columns (D187) (`#[model(primary_key = ..)]` is not supported yet):
            # the skeleton is kept as a comment so the table stays visible.
            why = "no primary key" if not pk else f"{len(pk)}-column primary key"
            out = ["// " + out[0][4:], f"// NOT GENERATED: {why}; loco-orm does not support `#[model(primary_key = ..)]` yet."] + [
                "// " + l if l else "//" for l in out[1:]]
        b = tb[0].lower() if tb[0].isalpha() else "misc"
        buckets.setdefault(b, []).append("\n".join(out))
    os.makedirs(OUT, exist_ok=True)
    for old in os.listdir(OUT):
        if old.endswith(".rs"):
            os.remove(os.path.join(OUT, old))
    hdr = ("// @generated by tools/gen_schema.py from oracle/schema/{sqlite,postgres}.sql. Do not edit.\n"
           "// Table skeletons only: no relations, so every `*_id` column is a plain integer, not `Id<T>`.\n"
           "// Types follow SPEC.md 2.4; PostgreSQL wins where the dialects differ.\n"
           "// Needs `serde_json` in scope for `Json<serde_json::Value>` and `NaiveDateTime` from the prelude (unverified).\n"
           "#![allow(dead_code)]\n\nuse loco_orm::prelude::*;\n\n")
    for b, items in sorted(buckets.items(), key=lambda kv: (kv[0] == "misc", kv[0])):
        open(os.path.join(OUT, b + ".rs"), "w", encoding="utf-8").write(hdr + "\n\n".join(items) + "\n")
    mods = sorted(buckets)  # rustfmt's order
    open(os.path.join(OUT, "mod.rs"), "w").write(
        "//! One `#[model]` skeleton per table of the Rails test schema, bucketed by first letter\n"
        "//! (`misc` holds names starting with a non-letter). Generated by `tools/gen_schema.py`.\n\n"
        + "".join(f"pub mod {m};\n" for m in mods)
        + "\n/// Every skeleton by name: `use loco_orm_conformance::models::Account;`.\npub mod all {\n"
        + "".join(f"    pub use super::{m}::*;\n" for m in mods) + "}\n")
    open(os.path.join(OUT, "columns.tsv"), "w").write("\n".join(tsv) + "\n")
    print(f"tables {len(names)} (sqlite {len(sq)}, postgres {len(pg)}, both {len(set(sq)&set(pg))}); columns {ncols}; unmapped {len(unmapped)}")
    for u in unmapped:
        print("unmapped:", *u)
    print("buckets:", mods)


if __name__ == "__main__":
    main()

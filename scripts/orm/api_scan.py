#!/usr/bin/env python3
"""Scan the public API of loco-orm from rustdoc JSON (PLAN §6, KPI 6).

Input: target/doc/loco_orm.json from
  cargo +nightly rustdoc -p loco-orm --all-features -- -Z unstable-options --output-format json
Walks public items from the crate root (following local re-exports) and fails on:
  leak      a type, trait or re-export from sea_query, sea_orm, sqlx or sea_query_sqlx
            outside a `raw` module
  dyn-any   `dyn Any` or `TypeId` anywhere in a public signature
  str-name  &str / String in a column, table or relation position (parameter or
            field named column(s), col(s), table(s), table_name, relation(s), assoc*)
  deref     a Deref/DerefMut impl for a relation type (name matches --relation-types)
  verb      an inherent public method whose name is not in the verb table (--verbs FILE:
            TOML `allowed = [...]`, optional `prefixes = [...]`); skipped without --verbs
  unguided  a public item (type, trait, function, method, alias) that is not
            `#[doc(hidden)]`, whose name the guide (--guide DIR of *.md, default
            loco-orm/docs/guide) never mentions and that is not in UNGUIDED_OK below.
            What an application can name is what the guide teaches (D69.12).
`str-name` skips DB_REPORTED: fields that carry a name the database reported back in an
error. They are output data, never a way to address a column (D69.10). It also skips
STR_NAME_OK_PREFIXES: the migrations DSL, which names tables no model describes (D72).
Writes {violations: [...]} as JSON (--json FILE) and optionally a sorted API index
(--index-out FILE: one line per public item, used by ratchet.py).

  api_scan.py DOC_JSON [--json OUT] [--index-out OUT] [--verbs FILE] [--guide DIR | --no-guide]
  api_scan.py --self-test
"""
import argparse
import json
import os
import re
import sys
import tomllib

BANNED = ("sea_query", "sea_orm", "sqlx", "sea_query_sqlx")
NAME_POS = re.compile(r"^(columns?|cols?|tables?|table_name|relations?|rels?|assoc\w*)$")
STR_TY = re.compile(r"\b(str|String)\b")
# Names the database reported in an error (D69.10): output only.
DB_REPORTED = {
    "loco_orm::error::Violation.table",
    "loco_orm::error::Violation.column",
    "loco_orm::error::Error.column",
}
# D72: a migration names tables and columns that have no model (yet, or any more), so
# the schema DSL and the drift report take and carry names as strings. Exempt from
# `str-name` by path prefix; nothing outside `loco_orm::migrate` is covered.
STR_NAME_OK_PREFIXES = ("loco_orm::migrate::", "loco_orm::raw::")
# D588 (KPI 6, D848): more output-only names, matched by (type, field) wherever the type
# sits in the path (struct field or enum-variant field). Each carries a name the database
# or a rule table reports back; none is a way to address a column.
OUTPUT_FIELDS = {
    ("Error", "association"), ("Error", "relation"), ("Error", "table"),
    ("ErrorKind", "relation"), ("AssociationUse", "association"),
    ("UseContext", "association"), ("KeyLookup", "columns"), ("RuleInfo", "column"),
}
# D588: inputs exempt from `str-name`. nested_attribute_name takes an i18n message key.
STR_NAME_OK_FNS = ("Messages::nested_attribute_name",)
# D588: Deref impls that do no query (transparent access to an already-loaded record).
DEREF_OK = {"MorphLoaded"}
# Public items the guide does not need to teach (D69.12). Keep this short: an entry is
# either std-shaped plumbing every Rust reader knows or a name reachable only from an
# error value.
UNGUIDED_OK = set()
WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def guide_words(directory):
    """Every identifier the guide mentions, or None when there is no guide to read."""
    if not directory or not os.path.isdir(directory):
        return None
    words = set()
    for name in sorted(os.listdir(directory)):
        if name.endswith(".md"):
            with open(os.path.join(directory, name), encoding="utf-8") as f:
                words.update(WORD.findall(f.read()))
    return words


class Scan:
    def __init__(self, doc, rel_re, verbs, guide=None):
        self.doc, self.index, self.paths = doc, doc["index"], doc.get("paths", {})
        self.crates = {str(k): v["name"] for k, v in doc.get("external_crates", {}).items()}
        self.rel_re, self.verbs = re.compile(rel_re), verbs
        self.out, self.api, self.seen = [], [], set()
        self.guide = guide

    def named(self, where, name):
        """Flag a public item the guide never names."""
        if self.guide is None or not name or name.startswith("__"):
            return
        if name in self.guide or where in UNGUIDED_OK or name in UNGUIDED_OK:
            return
        self.flag("unguided", where, f"`{name}` is not named in the guide")

    # --- types ---
    def crate_of(self, path_obj):
        p = self.paths.get(str(path_obj.get("id")))
        if p and p.get("crate_id", 0) != 0:
            return self.crates.get(str(p["crate_id"]))
        name = path_obj.get("path") or path_obj.get("name") or ""
        return name.split("::")[0] if "::" in name else None

    def ty(self, t, found):
        """Render a type and record banned crates / dyn Any / TypeId into `found`."""
        if not isinstance(t, dict):
            return "?"
        if "primitive" in t:
            return t["primitive"]
        if "generic" in t:
            return t["generic"]
        if "resolved_path" in t:
            rp = t["resolved_path"]
            name = (rp.get("path") or rp.get("name") or "?").rsplit("::", 1)[-1]
            c = self.crate_of(rp)
            if c in BANNED:
                found.add(f"leak:{c}::{name}")
            if name == "TypeId":
                found.add("dyn-any:TypeId")
            args = [self.ty(a["type"], found) for a in ((rp.get("args") or {}).get("angle_bracketed") or {}).get("args", [])
                    if isinstance(a, dict) and "type" in a]
            return f"{name}<{', '.join(args)}>" if args else name
        if "borrowed_ref" in t:
            r = t["borrowed_ref"]
            return ("&mut " if r.get("is_mutable") else "&") + self.ty(r.get("type"), found)
        if "dyn_trait" in t:
            names = []
            for pt in t["dyn_trait"].get("traits", []):
                tr = pt.get("trait", {})
                n = (tr.get("path") or tr.get("name") or "?").rsplit("::", 1)[-1]
                if n == "Any":
                    found.add("dyn-any:dyn Any")
                if self.crate_of(tr) in BANNED:
                    found.add(f"leak:{self.crate_of(tr)}::{n}")
                names.append(n)
            return "dyn " + " + ".join(names)
        for k in ("slice", "raw_pointer", "array"):
            if k in t:
                inner = t[k]["type"] if isinstance(t[k], dict) and "type" in t[k] else t[k]
                return f"[{self.ty(inner, found)}]"
        if "tuple" in t:
            return "(" + ", ".join(self.ty(x, found) for x in t["tuple"]) + ")"
        if "qualified_path" in t:
            q = t["qualified_path"]
            return f"{self.ty(q.get('self_type'), found)}::{q.get('name')}"
        if "impl_trait" in t:
            for b in t["impl_trait"]:
                tr = (b.get("trait_bound") or {}).get("trait") or {}
                if self.crate_of(tr) in BANNED:
                    found.add(f"leak:{self.crate_of(tr)}::{tr.get('path') or tr.get('name')}")
            return "impl Trait"
        return "?"

    # --- items ---
    def flag(self, rule, where, detail):
        self.out.append({"rule": rule, "item": where, "detail": detail})

    def check_types(self, where, raw, found):
        for f in sorted(found):
            rule, detail = f.split(":", 1)
            if rule == "leak" and raw:
                continue
            self.flag(rule, where, detail)

    def check_name_pos(self, where, name, rendered):
        if where in DB_REPORTED or where.startswith(STR_NAME_OK_PREFIXES):
            return
        if where.endswith(STR_NAME_OK_FNS):
            return
        if "." in where:
            field = where.rsplit(".", 1)[1]
            segs = set(re.split(r"::|\.", where))
            if any(ty in segs and field == f for ty, f in OUTPUT_FIELDS):
                return
        if NAME_POS.match(name or "") and STR_TY.search(rendered):
            self.flag("str-name", where, f"{name}: {rendered}")

    def function(self, where, item, raw, inherent):
        sig = item["inner"]["function"]["sig"]
        found, params = set(), []
        for name, t in sig.get("inputs", []):
            r = self.ty(t, found)
            params.append(f"{name}: {r}")
            self.check_name_pos(where, name, r)
        ret = self.ty(sig["output"], found) if sig.get("output") else "()"
        self.named(where, item.get("name"))
        self.check_types(where, raw, found)
        if inherent and self.verbs is not None:
            name = item["name"]
            if name not in self.verbs["allowed"] and not any(name.startswith(p) for p in self.verbs.get("prefixes", [])):
                self.flag("verb", where, f"`{name}` is not in the verb table")
        self.api.append(f"fn {where}({', '.join(params)}) -> {ret}")

    def walk(self, iid, mod, raw):
        item = self.index.get(str(iid))
        if item is None or str(iid) in self.seen:
            return
        self.seen.add(str(iid))
        kind, inner = next(iter(item["inner"].items())) if isinstance(item["inner"], dict) else (item["inner"], None)
        name = item.get("name") or ""
        if item.get("visibility") != "public" and kind not in ("impl",):
            return
        where = "::".join(mod + ([name] if name and kind != "module" else []))
        if kind == "module":
            sub = mod + [name]
            for c in inner["items"]:
                self.walk(c, sub, raw or name == "raw")
        elif kind == "use":
            src = inner.get("source", "")
            if src.split("::")[0] in BANNED and not raw:
                self.flag("leak", where or src, f"re-export of {src}")
            if inner.get("id") is not None:
                self.walk(inner["id"], mod, raw)
        elif kind == "function":
            self.function(where, item, raw, inherent=False)
        elif kind in ("struct", "enum", "union"):
            self.api.append(f"{kind} {where}")
            self.named(where, name)
            fields = []
            k = inner.get("kind")
            if isinstance(k, dict):
                fields = (k.get("plain") or {}).get("fields", []) or [f for f in k.get("tuple", []) if f is not None]
            fields += inner.get("fields", []) if kind == "union" else []
            for v in inner.get("variants", []):
                vk = (self.index.get(str(v)) or {}).get("inner", {}).get("variant", {}).get("kind")
                if isinstance(vk, dict):
                    fields += [f for f in vk.get("tuple", []) if f is not None] + (vk.get("struct") or {}).get("fields", [])
            for f in fields:
                fi = self.index.get(str(f))
                if fi and fi.get("visibility") in ("public", "default"):
                    found = set()
                    r = self.ty(fi["inner"]["struct_field"], found)
                    self.check_types(f"{where}.{fi.get('name')}", raw, found)
                    self.check_name_pos(f"{where}.{fi.get('name')}", fi.get("name"), r)
            for i in inner.get("impls", []):
                self.impl(i, where, name, raw)
        elif kind == "trait":
            self.api.append(f"trait {where}")
            self.named(where, name)
            for i in inner.get("items", []):
                ti = self.index.get(str(i))
                if ti and "function" in ti["inner"]:
                    self.function(f"{where}::{ti['name']}", ti, raw, inherent=False)
        elif kind in ("type_alias", "constant", "static"):
            found = set()
            r = self.ty(inner.get("type"), found)
            self.check_types(where, raw, found)
            self.api.append(f"{kind} {where}: {r}")
            if kind == "type_alias":
                self.named(where, name)

    def impl(self, iid, owner, owner_name, raw):
        item = self.index.get(str(iid))
        if item is None:
            return
        imp = item["inner"]["impl"]
        if imp.get("is_synthetic") or imp.get("blanket_impl"):
            return
        tr = imp.get("trait")
        found = set()
        self.ty(imp.get("for"), found)
        if tr:
            tname = (tr.get("path") or tr.get("name") or "").rsplit("::", 1)[-1]
            c = self.crate_of(tr)
            if c in BANNED:
                found.add(f"leak:{c}::{tname}")
            if (tname in ("Deref", "DerefMut") and self.rel_re.search(owner_name)
                    and owner_name.rsplit("::", 1)[-1] not in DEREF_OK):
                self.flag("deref", owner, f"impl {tname} for {owner_name}")
            self.check_types(f"impl {tname} for {owner}", raw, found)
            self.api.append(f"impl {tname} for {owner}")
            return
        self.check_types(owner, raw, found)
        for m in imp.get("items", []):
            mi = self.index.get(str(m))
            if mi and mi.get("visibility") == "public" and "function" in mi["inner"]:
                self.function(f"{owner}::{mi['name']}", mi, raw, inherent=True)


def scan(doc, rel_re=r"(Relation|HasMany|HasOne|BelongsTo|Preload|Loaded|Include|Assoc)", verbs=None, guide=None):
    s = Scan(doc, rel_re, verbs, guide)
    s.walk(doc["root"], [], False)
    key = lambda v: (v["rule"], v["item"], v["detail"])  # noqa: E731
    uniq = {key(v): v for v in s.out}
    return [uniq[k] for k in sorted(uniq)], sorted(set(s.api))


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "api_scan")
    doc = json.load(open(os.path.join(fx, "loco_orm.json")))
    verbs = {"allowed": ["filter", "find"], "prefixes": ["with_"]}
    got, api = scan(doc, verbs=verbs)
    have = {(v["rule"], v["item"]) for v in got}
    want = {
        ("str-name", "loco_orm::query::order_by_name"),        # column: &str
        ("leak", "loco_orm::query::to_value"),                 # returns sea_query::Value
        ("dyn-any", "loco_orm::query::any_box"),               # Box<dyn Any>
        ("deref", "loco_orm::relation::HasMany"),              # impl Deref for HasMany
        ("verb", "loco_orm::relation::HasMany::fetch_all"),    # not in the verb table
        ("leak", "loco_orm::Row"),                             # pub use sqlx::Row
        ("str-name", "loco_orm::query::Spec.table"),           # field table: String
    }
    assert have == want, (sorted(have - want), sorted(want - have))
    assert "fn loco_orm::raw::fetch_rows(sql: &str) -> Vec<SqliteRow>" in api, api  # raw is exempt
    assert not any(v["item"].startswith("loco_orm::raw") for v in got)
    # The guide rule: off without a guide, and a name the guide has is not flagged.
    assert not any(v["rule"] == "unguided" for v in got)
    guided, _ = scan(doc, verbs=verbs, guide={"HasMany", "filter"})
    flagged = {v["item"] for v in guided if v["rule"] == "unguided"}
    assert "loco_orm::relation::HasMany" not in flagged, sorted(flagged)
    assert "loco_orm::query::order_by_name" in flagged, sorted(flagged)
    assert have <= {(v["rule"], v["item"]) for v in guided}
    print("api_scan.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("doc_json", nargs="?")
    ap.add_argument("--json", help="write violations here")
    ap.add_argument("--index-out", help="write the sorted public API index here")
    ap.add_argument("--verbs", help="verb table TOML with `allowed` (and optional `prefixes`)")
    ap.add_argument("--relation-types", default=r"(Relation|HasMany|HasOne|BelongsTo|Preload|Loaded|Include|Assoc)")
    here = os.path.dirname(os.path.abspath(__file__))
    ap.add_argument("--guide", default=os.path.join(here, "..", "..", "loco-orm", "docs", "guide"),
                    help="directory of guide *.md; public items it never names fail")
    ap.add_argument("--no-guide", action="store_true", help="skip the unguided rule")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not a.doc_json:
        ap.print_help()
        sys.exit(2)
    verbs = tomllib.load(open(a.verbs, "rb")) if a.verbs else None
    guide = None if a.no_guide else guide_words(a.guide)
    got, api = scan(json.load(open(a.doc_json)), a.relation_types, verbs, guide)
    if a.json:
        with open(a.json, "w") as f:
            json.dump({"violations": got, "verbs_checked": verbs is not None}, f, indent=1)
    if a.index_out:
        with open(a.index_out, "w") as f:
            f.write("\n".join(api) + "\n")
    for v in got:
        print(f"{v['rule']:8} {v['item']}: {v['detail']}")
    print(f"api_scan: {len(got)} violations over {len(api)} public items")
    sys.exit(1 if got else 0)


if __name__ == "__main__":
    main()

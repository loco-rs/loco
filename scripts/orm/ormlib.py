"""Shared helpers for the ORM guard scripts (stdlib only).

Paths, manifest loading, status grammar and a tiny TOML writer.
"""
import json
import os
import re
import tomllib

L = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
MANIFEST = f"{L}/loco-orm-conformance/manifest"
REASONS = f"{MANIFEST}/reasons.toml"
DIALECTS = ("sqlite", "postgres")

# Areas of the AR suite. These ten are in scope (PLAN D6 adds migrations; D253/D270
# add attributes, serialization and misc); arel is its own area with its own shard set.
IN_SCOPE = ("associations", "querying", "persistence", "callbacks",
            "transactions", "migrations", "validations",
            "attributes", "serialization", "misc",
            "adapters", "fixtures", "encryption")
# The ActiveModel suite (activemodel/test/cases) is one area with its own shard set (D3850).
AM_AREA = "activemodel"
AREAS = ("arel",) + IN_SCOPE + (AM_AREA,)

STATUS_RE = re.compile(
    r"^(?:untriaged|port|compile-fail|na\((?P<reason>R\d\d)\)|deferred\((?P<feature>[a-z0-9_:.-]+)\))$")
IDENT_RE = re.compile(r"^[a-z][a-z0-9_]*$")


def parse_status(s):
    """Return (kind, arg) for a status string, or None if invalid."""
    m = STATUS_RE.match(s or "")
    if not m:
        return None
    if m.group("reason"):
        return ("na", m.group("reason"))
    if m.group("feature"):
        return ("deferred", m.group("feature"))
    return (s, None)


def load_toml(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def shard_paths(manifest=MANIFEST):
    out = []
    for sub in ("ar", "arel", "am"):
        root = os.path.join(manifest, sub)
        for d, _, files in os.walk(root):
            out += [os.path.join(d, f) for f in files if f.endswith(".toml")]
    return sorted(out)


def load_manifest(manifest=MANIFEST):
    """All rows, each with its shard's `scope` and `shard` path added."""
    rows = []
    for p in shard_paths(manifest):
        doc = load_toml(p)
        for r in doc.get("test", []):
            r = dict(r)
            r["scope"] = doc.get("scope", "in")
            r["shard"] = os.path.relpath(p, manifest)
            rows.append(r)
    return rows


def load_reasons(path=REASONS):
    return load_toml(path) if os.path.exists(path) else {}


def tval(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)  # JSON string escapes are valid TOML basic strings
    if isinstance(v, (list, tuple)):
        return "[" + ", ".join(tval(x) for x in v) + "]"
    raise TypeError(f"cannot write {type(v).__name__} to TOML")


def tkey(k):
    return k if re.match(r"^[A-Za-z0-9_-]+$", k) else json.dumps(k)


def write_text(path, text):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)

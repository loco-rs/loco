"""Shared helpers for the ORM KPI and guard scripts (stdlib only).

Paths, manifest loading, status grammar, libtest parsing and a tiny TOML writer.
"""
import glob
import json
import os
import re
import tomllib

L = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
E = f"{L}/research/orm-eval"
STATE = f"{E}/state"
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
ANSI_RE = re.compile(r"\x1b\[[0-9;]*m")
TRYBUILD_RE = re.compile(r"^test tests/ui/(?P<name>[A-Za-z0-9_]+)\.rs(?: \[should fail to compile\])? \.\.\. (?P<res>\S+)")
# loco-orm-conformance/tests/ui.rs: one probe per compile-fail row, `<area prefix>_<manifest id>.rs`
# (or the id itself when it already starts with the prefix).
UI_PREFIXES = ("mig", "arel", "associations", "relation", "callbacks", "persistence")
LIBTEST_RE = re.compile(r"^test (?P<name>\S+) \.\.\. (?P<res>ok|FAILED|ignored)\b")
RESULTS_RE = re.compile(r"^tests-(?P<suite>[a-z0-9_-]+?)-(?P<dialect>sqlite|postgres)(?:-(?P<variant>[a-z0-9_]+))?\.txt$")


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


def parse_libtest(path, trybuild_only=False):
    """{test name (last path segment): 'ok'|'FAILED'|'ignored'} from libtest output
    (`trybuild_only`: just the compile-fail probe lines)."""
    res, stripped = {}, {}
    with open(path, encoding="utf-8", errors="replace") as f:
        # libtest's "running for over 60 seconds" notice splits a case's line; rejoin it (as kpi.py does)
        text = re.sub(r"test \S+ has been running for over \d+ seconds\n", "", ANSI_RE.sub("", f.read()))
        for line in text.splitlines():
            # trybuild (compile-fail probes, D211): `test tests/ui/<id>.rs [should fail to compile] ... ok`;
            # the row id is the probe's file stem. Only `ok` (error matched its .stderr) is a pass.
            t = TRYBUILD_RE.match(line)
            if t:
                v = "ok" if t.group("res") == "ok" else "FAILED"
                stem = t.group("name")
                res[stem] = v
                # D3750: probes are named <area>_<row id> (ui.rs) for any area, not only the
                # UI_PREFIXES list; strip one single-underscore prefix. An exact stem wins.
                pre, _, rest = stem.partition("_")
                if rest and not rest.startswith("_"):
                    stripped[rest] = v
                continue
            m = None if trybuild_only else LIBTEST_RE.match(line)
            if m and " - " not in line:  # doctests look like `path - item (line N)`
                res[m.group("name").rsplit("::", 1)[-1]] = m.group("res")
    for k, v in stripped.items():
        res.setdefault(k, v)
    return res


def load_results(verify_dir, suite=None):
    """{dialect: [ {name: result}, ... one per results file ]} for tests-*-<dialect>*.txt.

    `suite` (D213 fix) keeps only files of that suite (e.g. "conformance"); the KPI rows are
    conformance ids, and a file of another suite never runs them, so it must not count as a
    run that failed to pass them. Suites may contain '-' (tests-loco-orm-sqlite.txt)."""
    out, trybuild = {}, {}
    if not verify_dir or not os.path.isdir(verify_dir):
        return out
    for f in sorted(os.listdir(verify_dir)):
        m = RESULTS_RE.match(f)
        if m and (suite is None or m.group("suite") == suite):
            res = parse_libtest(os.path.join(verify_dir, f))
            # The conformance oracle's report for the same run (verify.sh sets ORACLE_REPORT):
            # a test whose every check was a skip (volatile, opaque) is not a pass.
            for i in oracle_skips(os.path.join(verify_dir, "oracle-" + f[len("tests-"):-len(".txt")] + ".jsonl")):
                if res.get(i) == "ok":
                    res[i] = "skipped"
            # D258: compile-fail probes are compile-time and dialect-independent, so verify.sh runs
            # trybuild once per crate, in the suite's plain sqlite run; every other run of the suite
            # (sqlite-rev, postgres) takes those results. A run that did run them keeps its own.
            for k, v in trybuild.setdefault(m.group("suite"), _trybuild_of(verify_dir, m.group("suite"))).items():
                res.setdefault(k, v)
            out.setdefault(m.group("dialect"), []).append(res)
    return out


def _trybuild_of(verify_dir, suite):
    p = os.path.join(verify_dir, f"tests-{suite}-sqlite.txt")
    return parse_libtest(p, trybuild_only=True) if os.path.exists(p) else {}


def oracle_skips(path):
    """Ids an ORACLE_REPORT jsonl shows finishing without one real check (skips only)."""
    return {r["id"] for r in read_jsonl(path) if not r.get("failed") and not r.get("checks")}


def passed_on(test_id, runs):
    """A test passes on a dialect only if every run of that dialect reported it ok."""
    return bool(runs) and all(r.get(test_id) == "ok" for r in runs)


def latest_verify(state=STATE):
    d = os.path.join(state, "verify")
    ns = [int(x) for x in os.listdir(d) if x.isdigit()] if os.path.isdir(d) else []
    return os.path.join(d, str(max(ns))) if ns else None


def read_json(path, default=None):
    if not path or not os.path.exists(path):
        return default
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def read_jsonl(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


# --- minimal TOML writer: str, bool, int, float, list of scalars ---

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


def load_taxonomy(path):
    """(version, {axis: [value ids]}) from maturity/taxonomy.toml.

    Assumed shape (M-F1 owns the file): `version = N` and one table per axis,
    `[axis.F]` ... `[axis.A]`, each with `values = [...]` whose items are ids or
    tables with an `id` key. A top-level `omitted` section is ignored.
    """
    doc = load_toml(path)
    axes = {}
    for name, ax in doc.get("axis", {}).items():
        axes[name] = [v["id"] if isinstance(v, dict) else v for v in ax.get("values", [])]
    return doc.get("version"), axes


DECISION_ROW_RE = re.compile(r"^\|\s*D(\d+)\s*\|(.*)$")


def load_decisions(path):
    """{number: row text} from the decision log table and from every DECISIONS.d/*.md beside it
    (one file per porting group, D3855). A number belongs to one file."""
    out = {}
    extra = os.path.splitext(path)[0] + ".d"
    for p in [path] + sorted(glob.glob(os.path.join(extra, "*.md"))):
        if not os.path.exists(p):
            continue
        here = {}
        for line in open(p, encoding="utf-8"):
            m = DECISION_ROW_RE.match(line)
            if m:
                here[int(m.group(1))] = m.group(2)
        twice = sorted(set(out) & set(here))
        if twice:
            raise ValueError(f"{p}: D{twice[0]} is already taken in another decision file")
        out.update(here)
    return out

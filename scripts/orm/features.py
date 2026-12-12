#!/usr/bin/env python3
"""The 33-feature list (research/orm-eval/CRITERIA.md §13; PLAN §6, KPI 7).

features.toml has one [[feature]] per feature id below, with
  tests = ["<libtest test name>", ...]   at least one; all must pass
  guide = "file.md#anchor"               a heading in loco-orm/docs/guide/
A feature is complete when it names tests, every named test passed in every
results file of the verify dir that ran it (and at least one did), and its guide
anchor resolves.

  features.py [--features F] [--verify DIR] [--guide-dir D] [--json OUT]
  features.py --self-test
"""
import argparse
import json
import os
import re
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import guide_cov  # noqa: E402
import ormlib as O  # noqa: E402

# CRITERIA.md §13, in order. The self-test re-parses the file to keep this in step.
FEATURES = [
    ("belongs_to", "belongs_to"), ("has_one", "has_one"), ("has_many", "has_many"),
    ("has_many_through", "has_many :through"), ("many_to_many", "many-to-many"),
    ("polymorphic", "polymorphic"), ("self_referential", "self-referential"),
    ("eager_loading", "eager loading (nested levels)"), ("scopes", "scopes / reusable query fragments"),
    ("validations", "validations"), ("callbacks", "callbacks/hooks"), ("enums", "enums"),
    ("timestamps", "timestamps auto-set"), ("soft_delete", "soft delete"),
    ("optimistic_locking", "optimistic locking"), ("upsert", "upsert / ON CONFLICT"),
    ("bulk_insert", "bulk insert"), ("batch_iteration", "batch iteration (find_each)"),
    ("pagination", "pagination"), ("aggregates", "aggregates (count/sum/group/having)"),
    ("subqueries", "subqueries"), ("typed_joins", "joins with typed select of joined columns"),
    ("raw_sql", "raw SQL escape hatch with typed decoding"),
    ("savepoints", "transactions with savepoints (nested)"), ("json_columns", "JSON columns"),
    ("uuid_keys", "UUID keys"), ("composite_keys", "composite keys"), ("counter_cache", "counter cache"),
    ("dirty_tracking", "dirty tracking / changed columns"),
    ("migrations", "migrations with schema DSL + rollback"), ("multiple_databases", "multiple databases"),
    ("read_replicas", "read replicas"), ("pool_config", "connection pool config"),
]
FEATURES_TOML = f"{O.L}/loco-orm/docs/features.toml"
CRITERIA = f"{O.E}/CRITERIA.md"


def criteria_names(path):
    text = open(path, encoding="utf-8").read()
    sec = text.split("## 13.", 1)[1].split("\n## ", 1)[0]
    body = sec.split("For each:", 1)[1].split("\n", 1)[1].replace("associations:", "")
    return [x.strip().rstrip(".") for x in re.split(r"[;,]\s*", body.replace("\n", " ")) if x.strip()]


def check(features_path, vdir, guide_dir):
    doc = O.load_toml(features_path) if os.path.exists(features_path) else {}
    entries = {}
    errs = []
    for f in doc.get("feature", []):
        if f.get("id") in entries:
            errs.append(f"{f.get('id')}: listed twice")
        entries[f.get("id")] = f
    errs += [f"{i}: unknown feature id" for i in sorted(set(entries) - {i for i, _ in FEATURES})]
    runs = [r for rs in O.load_results(vdir).values() for r in rs]
    anchors = {}
    if os.path.isdir(guide_dir):
        for d, _, fs in os.walk(guide_dir):
            for fn in fs:
                if fn.endswith(".md"):
                    p = os.path.join(d, fn)
                    anchors[os.path.relpath(p, guide_dir)] = {guide_cov.slug(t) for _, t in guide_cov.headings(open(p).read())}
    complete = 0
    for fid, _ in FEATURES:
        f = entries.get(fid)
        if not f:
            errs.append(f"{fid}: missing")
            continue
        bad = []
        if not f.get("tests"):
            bad.append("names no tests")
        for t in f.get("tests", []):
            seen = [r[t] for r in runs if t in r]
            if not seen:
                bad.append(f"test {t} not run")
            elif any(s != "ok" for s in seen):
                bad.append(f"test {t} did not pass")
        file, _, frag = f.get("guide", "").partition("#")
        if not file or file not in anchors or (frag and frag not in anchors[file]):
            bad.append(f"guide anchor {f.get('guide', '')!r} does not resolve")
        errs += [f"{fid}: {b}" for b in bad]
        complete += not bad
    return {"total": len(FEATURES), "complete": complete, "errors": errs}


def self_test():
    assert len(FEATURES) == 33 and len({i for i, _ in FEATURES}) == 33
    if os.path.exists(CRITERIA):
        assert criteria_names(CRITERIA) == [n for _, n in FEATURES], criteria_names(CRITERIA)
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "features")
    with tempfile.TemporaryDirectory() as tmp:
        lines = []
        for fid, _ in FEATURES:
            test = "f__belongs_to_ok" if fid == "belongs_to" else "f__has_one_fails" if fid == "has_one" else "f__other_ok"
            guide = "assoc.md#belongs-to" if fid != "has_many" else "assoc.md#missing"
            if fid == "pool_config":
                continue
            lines += ["[[feature]]", f'id = "{fid}"', f'tests = ["{test}"]', f'guide = "{guide}"', ""]
        p = os.path.join(tmp, "features.toml")
        O.write_text(p, "\n".join(lines))
        r = check(p, os.path.join(fx, "verify"), os.path.join(fx, "guide"))
        assert r["complete"] == 30, r
        assert set(r["errors"]) == {"has_one: test f__has_one_fails did not pass",
                                    "has_many: guide anchor 'assoc.md#missing' does not resolve",
                                    "pool_config: missing"}, r["errors"]
    print("features.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--features", default=FEATURES_TOML)
    ap.add_argument("--verify", help="verify dir with tests-*.txt (default: latest)")
    ap.add_argument("--guide-dir", default=guide_cov.GUIDE_DIR)
    ap.add_argument("--json", help="write {total, complete, errors} here")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    r = check(a.features, a.verify or O.latest_verify(), a.guide_dir)
    if a.json:
        O.write_text(a.json, json.dumps(r, indent=1) + "\n")
    print("\n".join(r["errors"]) + ("\n" if r["errors"] else "") + f"features: {r['complete']}/{r['total']} complete")
    sys.exit(0 if r["complete"] == r["total"] else 1)


if __name__ == "__main__":
    main()

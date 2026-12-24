#!/usr/bin/env python3
"""Generate, lint and count the conformance manifest (PLAN §5.2).

One TOML shard per Rails test file, one row per test, enumerated with Prism
(scripts/orm/manifest_scan.rb parses, never loads). ActiveRecord shards go to
manifest/ar/<path>.toml (those of activerecord/test/activejob to
manifest/ar/activejob/), Arel shards to manifest/arel/<path>.toml, ActiveModel
shards to manifest/am/<path>.toml with ids prefixed `am__` (D3850).

A `*_test.rb` file that defines no test gets no shard; files-without-tests.toml
lists it with the reason. `lint` fails when a test file is in neither place,
and when a row whose test is written has another status than `port`.

Regenerating keeps every triage field of an existing row (status, decision,
dialects, raw, tags, ...); only source-derived fields are rewritten. Rows whose
test vanished from the source are reported and the run fails unless --force.

  manifest.py generate [--rails DIR] [--out DIR] [--force]
  manifest.py lint [--rails DIR] [--out DIR]
  manifest.py counts [--out DIR]        print counts.toml as a table
  manifest.py --self-test
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ormlib as O  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
RAILS = os.path.join(os.environ.get("ORM_EXT", "/home/user/orm-ext"), "rails-8.1.4.1")
CASES = "activerecord/test/cases"
# ActiveRecord's tests that need ActiveJob, kept by Rails in a directory of their own (D3949). They are
# ActiveRecord rows; their paths start with `activejob/`, as in the traces.
JOB_CASES = "activerecord/test/activejob"
AM_CASES = "activemodel/test/cases"
SUITES = (CASES, JOB_CASES, AM_CASES)
NO_TESTS = "files-without-tests.toml"
TESTS = os.path.join(O.L, "loco-orm-conformance/tests")
TEST_FN = re.compile(r"^(?:async )?fn (\w+__test_\w+)", re.M)
SOURCE_FIELDS = ("id", "src", "area", "ruby", "class", "kind")

# Area rules, same prefixes as research/orm-eval/activerecord/testcount/classify.py
# (first match wins), with short names. arel/ is split out as its own area.
RULES = [
    ("arel", r"^arel/"),
    ("associations", r"^(associations/|associations_test|activejob/destroy_association|autosave_association|nested_attributes_test|habtm_|counter_cache|association_route|reflection_test|strict_loading|delegated_type|inverse)"),
    ("callbacks", r"^(callbacks_test|transaction_callbacks|nested_attributes_with_callbacks|suppressor)"),
    ("transactions", r"^(transactions_test|transaction_isolation|transaction_instrumentation)"),
    ("migrations", r"^(migration/|migration_test|migrator_test|invertible_migration|multi_db_migrator|schema_dumper|schema_loading|active_record_schema|comment_test|column_definition|tasks/|view_test)"),
    ("validations", r"^(validations/|validations_test)"),
    ("querying", r"^(relation/|relation_test|relations_test|finder_|calculations|batches|scoping/|null_relation|excluding|annotate|sanitize|bind_parameter|query_cache|explain|asynchronous_queries|statement_cache|shuffle_unordered|unsafe_raw_sql|table_metadata|query_logs|query_intent|column_alias|result_test|fast_path)"),
    ("persistence", r"^(persistence/|persistence_test|inheritance_test|dirty_test|timestamp_test|touch_later|insert_all|create_or_find_by|locking_test|custom_locking|dup_test|clone_test|readonly_test|defaults_test|primary_keys|signed_id|secure_token|token_for|normalized_attribute)"),
    ("adapters", r"^(adapters/|connection_|adapter_|pooled_connections|reaper|database_|multiple_db|primary_class|shard_|disconnected|invalid_connection|unconnected|prepared_statement|base_prevent_writes|adapter_prevent_writes|hot_compatibility|test_databases)"),
    ("attributes", r"^(attribute|attributes_test|type/|type_caster/|types_test|type_test|numeric_data|date_|date_test|time_precision|binary_test|boolean_test|enum_test|json_attribute|serialized_attribute|store_test|multiparameter|aggregations|forbidden_attributes|filter_attributes|key_test)"),
    ("encryption", r"^encryption/"),
    ("fixtures", r"^(fixture|fixtures_test|test_fixtures|test_case|assertions/)"),
    ("serialization", r"^(json_|yaml_|marshal_|message_pack|serialization_test|coders/)"),
]
# E/activerecord/REPORT.md:64-77, grep counts on the 8.2.0.alpha clone; querying includes arel.
REPORT_ALPHA = {"associations": 2461, "querying": 2915, "persistence": 739, "callbacks": 95,
                "transactions": 153, "migrations": 1077, "validations": 142, "adapters": 2099,
                "attributes": 667, "encryption": 221, "fixtures": 201, "serialization": 107,
                "misc": 545, "TOTAL": 11422}
REPORT_ALPHA_AREL = 754  # research/orm-eval/DECISION.md:134


def area_of(rel):
    return next((a for a, r in RULES if re.match(r, rel)), "misc")


def area_in(cases, rel):
    """ActiveModel is one area; its file names repeat ActiveRecord's (validations_test.rb)."""
    return O.AM_AREA if cases == AM_CASES else area_of(rel)


def source_of(cases, rel):
    return f"{os.path.dirname(cases) if cases == JOB_CASES else cases}/{rel}"


def scope_of(area):
    return "in" if area in O.AREAS else "out"


def sanitize(s):
    return re.sub(r"[^a-z0-9]+", "_", s.lower()).strip("_")


def shard_rel(rel, cases=CASES):
    if cases == AM_CASES:
        return "am/" + rel[:-3] + ".toml"
    return ("arel/" + rel[len("arel/"):] if rel.startswith("arel/") else "ar/" + rel)[:-3] + ".toml"


def scan(cases, files):
    out = subprocess.run(["ruby", os.path.join(HERE, "manifest_scan.rb"), cases, *files],
                         capture_output=True, text=True, check=True)
    if out.stderr.strip():
        print(out.stderr.strip(), file=sys.stderr)
    import json
    return [json.loads(l) for l in out.stdout.splitlines() if l.strip()]


def ruby_name(t):
    """The Ruby test method name (Minitest's for spec `it`, without its counter)."""
    if t["kind"] in ("def", "define_method", "eval"):
        return t["name"]
    if t["kind"] == "test":  # ActiveSupport::Testing::Declarative
        return "test_" + re.sub(r"\s+", "_", t["name"])
    desc = [s[len("describe:"):] for s in t["scope"] if s.startswith("describe:")]
    return "test_" + " ".join(desc + [t["name"]])


def rows_for(rel, tests, cases=CASES):
    prefix = ("am__" if cases == AM_CASES else "") + "__".join(sanitize(p) for p in re.sub(r"(_test)?\.rb$", "", rel).split("/"))
    area, seen, rows = area_in(cases, rel), {}, []
    for t in tests:
        name = ruby_name(t)
        base = f"{prefix}__{sanitize(name) or 'test'}"
        seen[base] = seen.get(base, 0) + 1
        rid = base if seen[base] == 1 else f"{base}_{seen[base]}"
        cls = "::".join(s for s in t["scope"] if not s.startswith("describe:"))
        rows.append({"id": rid, "src": f"{rel}:{t['line']}", "area": area, "ruby": name,
                     "class": cls, "kind": t["kind"], "status": "untriaged"})
    return rows


def render_shard(rel, rows, pin, cases=CASES):
    area = area_in(cases, rel)
    head = [f"# Generated by scripts/orm/manifest.py from rails {pin}. Edit triage fields only",
            "# (status, decision, dialects, raw, tags); source fields are rewritten on regeneration.",
            f"source = {O.tval(source_of(cases, rel))}", f"area = {O.tval(area)}",
            f"scope = {O.tval(scope_of(area))}", ""]
    body = []
    for r in rows:
        body.append("[[test]]")
        keys = list(SOURCE_FIELDS) + ["status"] + sorted(k for k in r if k not in SOURCE_FIELDS + ("status",))
        body += [f"{O.tkey(k)} = {O.tval(r[k])}" for k in keys if k in r]
        body.append("")
    return "\n".join(head + body)


def grep_counts(cases, files):
    """Line-pattern counts, as classify.py and DECISION.md:134 computed them."""
    d, t, a = {}, {}, {}
    for rel in files:
        with open(os.path.join(cases, rel), encoding="utf-8", errors="replace") as f:
            lines = f.read().splitlines()
        d[rel] = sum(bool(re.match(r"^\s*def test_", l)) for l in lines)
        t[rel] = sum(bool(re.match(r"^\s*test ['\"]", l)) for l in lines)
        a[rel] = sum(bool(re.match(r"^\s*(it|test) ['\"]|^\s*def test_", l)) for l in lines)
    return d, t, a


def ruby_files(cases):
    base = os.path.dirname(cases) if cases.endswith(JOB_CASES) else cases
    return sorted(os.path.relpath(os.path.join(dp, f), base)
                  for dp, _, fs in os.walk(cases) for f in fs if f.endswith(".rb"))


def generate(rails, out, force=False):
    pin = "unknown"
    try:
        sha = subprocess.run(["git", "-C", rails, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
        ver = open(os.path.join(rails, "RAILS_VERSION")).read().strip()
        pin = f"{ver} ({sha})"
    except OSError:
        pass
    lost, counts, written = [], {}, set()
    for cases in SUITES:
        by_file = {}
        full = os.path.join(rails, cases)
        for t in scan(os.path.dirname(full) if cases == JOB_CASES else full, ruby_files(full)):
            by_file.setdefault(t["file"], []).append(t)
        for rel, tests in sorted(by_file.items()):
            rows, shard = rows_for(rel, tests, cases), shard_rel(rel, cases)
            path = os.path.join(out, shard)
            old = {r["id"]: r for r in O.load_toml(path).get("test", [])} if os.path.exists(path) else {}
            for r in rows:  # keep triage fields
                r.update({k: v for k, v in old.pop(r["id"], {}).items() if k not in SOURCE_FIELDS})
            lost += [f"{shard}: {i} ({r.get('status')})" for i, r in old.items() if r.get("status") != "untriaged"]
            O.write_text(path, render_shard(rel, rows, pin, cases))
            written.add(os.path.normpath(path))
            c = counts.setdefault(area_in(cases, rel), {"files": 0, "def": 0, "test": 0, "it": 0, "dynamic": 0})
            c["files"] += 1
            for t in tests:
                c["dynamic" if t["kind"] in ("define_method", "eval") else t["kind"]] += 1
    stale = [p for p in O.shard_paths(out) if os.path.normpath(p) not in written]
    for p in stale:
        lost += [f"{os.path.relpath(p, out)}: {r['id']} ({r.get('status')})"
                 for r in O.load_toml(p).get("test", []) if r.get("status") != "untriaged"]
    if lost and not force:
        sys.exit("manifest.py: triaged rows would be dropped (use --force):\n  " + "\n  ".join(lost))
    for p in stale:
        os.remove(p)
    am = counts.pop(O.AM_AREA, {"files": 0, "def": 0, "test": 0, "it": 0, "dynamic": 0})
    cases = os.path.join(rails, CASES)
    files = ruby_files(cases)
    d, t, a = grep_counts(cases, files)
    jobs = os.path.join(rails, JOB_CASES)
    for into, more in zip((d, t, a), grep_counts(os.path.dirname(jobs), ruby_files(jobs))):
        into.update(more)
    am_d, am_t, _ = grep_counts(os.path.join(rails, AM_CASES), ruby_files(os.path.join(rails, AM_CASES)))
    write_counts(out, pin, counts, d, t, a, am, sum(am_d.values()) + sum(am_t.values()))
    write_reasons(out)
    return {**counts, O.AM_AREA: am}


def write_counts(out, pin, counts, d, t, a, am, am_grep):
    lines = [f"# Generated by scripts/orm/manifest.py; rails {pin}.",
             "# rows: Prism rows (dynamic = define_method/class_eval templates, one row each, expanded at runtime)",
             "# grep: classify.py line patterns on the same checkout (querying includes arel, as in the REPORT)",
             "# report_alpha: E/activerecord/REPORT.md:64-77 (8.2.0.alpha clone); arel from DECISION.md:134", ""]
    grep_area = {}
    for rel in d:
        ar = area_of(rel)
        key = "querying" if ar == "arel" else ar
        grep_area[key] = grep_area.get(key, 0) + d[rel] + t[rel]
    grep_arel = sum(v for rel, v in a.items() if rel.startswith("arel/"))
    tot = {"files": 0, "rows": 0}
    areas = [a for a in O.AREAS if a != O.AM_AREA]
    for area in areas + sorted(k for k in counts if k not in areas):
        c = counts.get(area, {"files": 0, "def": 0, "test": 0, "it": 0, "dynamic": 0})
        rows = c["def"] + c["test"] + c["it"] + c["dynamic"]
        tot["files"] += c["files"]
        tot["rows"] += rows
        lines += [f"[{area}]", f"scope = {O.tval(scope_of(area))}", f"files = {c['files']}", f"rows = {rows}",
                  f"def = {c['def']}", f"test = {c['test']}", f"it = {c['it']}", f"dynamic = {c['dynamic']}",
                  f"grep = {grep_arel if area == 'arel' else grep_area.get(area, 0)}",
                  f"report_alpha = {REPORT_ALPHA_AREL if area == 'arel' else REPORT_ALPHA.get(area, 0)}", ""]
    in_scope = sum(sum(counts.get(a, {}).get(k, 0) for k in ("def", "test", "it", "dynamic")) for a in areas)
    lines += ["[TOTAL]", f"files = {tot['files']}", f"rows = {tot['rows']}",
              f"rows_in_scope = {in_scope}", f"rows_in_scope_ar = {in_scope - sum(counts.get('arel', {}).get(k, 0) for k in ('def', 'test', 'it', 'dynamic'))}",
              f"grep = {sum(d.values()) + sum(t.values())}", f"report_alpha = {REPORT_ALPHA['TOTAL']}", "",
              "# The ActiveModel suite (activemodel/test/cases), not part of [TOTAL].",
              f"[{O.AM_AREA}]", f"scope = {O.tval(scope_of(O.AM_AREA))}", f"files = {am['files']}",
              f"rows = {sum(am[k] for k in ('def', 'test', 'it', 'dynamic'))}", f"def = {am['def']}",
              f"test = {am['test']}", f"it = {am['it']}", f"dynamic = {am['dynamic']}", f"grep = {am_grep}", ""]
    O.write_text(os.path.join(out, "counts.toml"), "\n".join(lines))


REASONS = [  # PLAN.md §5.2, closed list; changing it needs a decision id (ratchet.py)
    ("R01", "lazy loading"), ("R02", "dynamic finder / method_missing"),
    ("R03", "string or hash condition is the subject of the test"),
    ("R04", "runtime coercion with no single expression to make fail"), ("R05", "STI"),
    ("R06", "default_scope / unscoped"), ("R07", "ambient connection handling"),
    ("R08", "implicit transaction around save"),
    ("R09", "Ruby object protocol (dup, freeze, inspect, marshal, ractor)"),
    ("R10", "runtime schema reflection"), ("R11", "dynamic attribute API / serialized coders / store"),
    ("R12", "Arel node internals"), ("R13", "instrumentation, explain, query cache, async load"),
    ("R14", "Rails framework coupling (I18n, GlobalID, signed ids, encryption)"),
    ("R15", "adapter feature outside the supported set"), ("R16", "deprecated Rails behaviour"),
    ("R17", "intentional divergence (needs a decision id)"),
    ("R18", "object-graph autosave / nested attributes"), ("R19", "duplicate run of a shared module"),
]


def write_reasons(out):
    body = ["# Closed n/a reason list, PLAN.md §5.2. Adding or changing a reason needs a",
            "# decision-log entry (state/DECISIONS.md); ratchet.py enforces it.", ""]
    body += [f"{k} = {O.tval(v)}" for k, v in REASONS]
    O.write_text(os.path.join(out, "reasons.toml"), "\n".join(body) + "\n")


def lint_files(rails, out):
    """Every `*_test.rb` of the covered suites has a shard or an entry with a reason in NO_TESTS (D3851)."""
    if not all(os.path.isdir(os.path.join(rails, cases)) for cases in SUITES):
        return [f"{rails}: no Rails checkout to compare the file list with (scripts/orm/bootstrap.sh)"]
    path, errs = os.path.join(out, NO_TESTS), []
    entries = O.load_toml(path).get("file", []) if os.path.exists(path) else []
    listed = [e.get("path") for e in entries]
    for e in entries:
        if not str(e.get("reason", "")).strip():
            errs.append(f"{NO_TESTS}: {e.get('path')}: no reason")
        if not os.path.isfile(os.path.join(rails, str(e.get("path")))):
            errs.append(f"{NO_TESTS}: {e.get('path')}: not in the Rails checkout")
    errs += [f"{NO_TESTS}: {p}: listed twice" for p in sorted({str(p) for p in listed if listed.count(p) > 1})]
    sharded = {doc.get("source") for doc in map(O.load_toml, O.shard_paths(out)) if doc.get("test")}
    errs += [f"{NO_TESTS}: {p}: has manifest rows" for p in listed if p in sharded]
    for cases in SUITES:
        for rel in ruby_files(os.path.join(rails, cases)):
            src = source_of(cases, rel)
            if rel.endswith("_test.rb") and src not in sharded and src not in listed:
                errs.append(f"{src}: a Rails test file with no manifest rows and no entry in {NO_TESTS}")
    return errs


def lint(out):
    errs, ids = [], {}
    reasons = O.load_reasons(os.path.join(out, "reasons.toml"))
    for p in O.shard_paths(out):
        try:
            doc = O.load_toml(p)
        except Exception as e:  # noqa: BLE001 - report any parse error
            errs.append(f"{p}: {e}")
            continue
        for k in ("source", "area", "scope"):
            if k not in doc:
                errs.append(f"{p}: missing `{k}`")
        for r in doc.get("test", []):
            where = f"{os.path.relpath(p, out)}: {r.get('id')}"
            for k in ("id", "src", "area", "status"):
                if k not in r:
                    errs.append(f"{where}: missing `{k}`")
            if not O.IDENT_RE.match(r.get("id", "")):
                errs.append(f"{where}: id is not a lowercase Rust identifier")
            if r.get("id") in ids:
                errs.append(f"{where}: duplicate id (also in {ids[r['id']]})")
            ids[r.get("id")] = os.path.relpath(p, out)
            st = O.parse_status(r.get("status"))
            if st is None:
                errs.append(f"{where}: bad status {r.get('status')!r}")
            elif st[0] == "na":
                if st[1] not in reasons:
                    errs.append(f"{where}: reason {st[1]} not in reasons.toml")
                if st[1] == "R17" and not re.match(r"^D\d+$", str(r.get("decision", ""))):
                    errs.append(f"{where}: na(R17) needs decision = \"D<n>\"")
            for d in r.get("dialects", []):
                if d not in O.DIALECTS:
                    errs.append(f"{where}: unknown dialect {d!r}")
    return errs


def lint_ports(out, tests):
    """A row whose test function exists is a `port` (D3948): nothing else in the manifest says that the test runs."""
    ported = {}
    for d, _, files in os.walk(tests):
        if os.path.relpath(d, tests).split(os.sep)[0] == "ui":  # compile-fail probes, not tests
            continue
        for f in files:
            if f.endswith(".rs"):
                path = os.path.join(d, f)
                with open(path, encoding="utf-8") as text:
                    ported.update((i, os.path.relpath(path, tests)) for i in TEST_FN.findall(text.read()))
    return [f"{r['shard']}: {r['id']}: status is {r.get('status')}, and tests/{ported[r['id']]} has a test for it"
            for r in O.load_manifest(out) if r.get("status") != "port" and r["id"] in ported]


def print_counts(out):
    c = O.load_toml(os.path.join(out, "counts.toml"))
    print(f"{'area':14} {'scope':5} {'files':>5} {'rows':>6} {'def':>5} {'test':>5} {'it':>4} {'dyn':>4} {'grep':>6} {'alpha':>6}")
    for a, v in c.items():
        if a in ("TOTAL", O.AM_AREA):
            continue
        print(f"{a:14} {v['scope']:5} {v['files']:5} {v['rows']:6} {v['def']:5} {v['test']:5} {v['it']:4} {v['dynamic']:4} {v['grep']:6} {v['report_alpha']:6}")
    t, am = c["TOTAL"], c[O.AM_AREA]
    print(f"{'TOTAL':14} {'':5} {t['files']:5} {t['rows']:6} {'':>5} {'':>5} {'':>4} {'':>4} {t['grep']:6} {t['report_alpha']:6}")
    print(f"in scope: {t['rows_in_scope']} rows ({t['rows_in_scope_ar']} ActiveRecord + {c['arel']['rows']} Arel)")
    print(f"ActiveModel: {am['files']} files, {am['rows']} rows (grep {am['grep']})")


def self_test():
    fx = os.path.join(HERE, "testdata", "manifest")
    with tempfile.TemporaryDirectory() as tmp:
        counts = generate(fx, tmp)
        rows = {r["id"]: r for r in O.load_manifest(tmp)}
        want = {
            "associations__sample__test_plain": ("associations/sample_test.rb:4", "def"),
            "associations__sample__test_declared_with_spaces": ("associations/sample_test.rb:7", "test"),
            "associations__sample__test_concatenated_name_here": ("associations/sample_test.rb:10", "test"),
            "associations__sample__test_plain_2": ("associations/sample_test.rb:17", "def"),
            "associations__sample__test_dyn_m": ("associations/sample_test.rb:20", "define_method"),
            "associations__sample__test_evaled_m_x": ("associations/sample_test.rb:26", "eval"),
            "arel__nodes__thing__test_thing_does_a_thing": ("arel/nodes/thing_test.rb:5", "it"),
            "encryption__x__test_out_of_scope": ("encryption/x_test.rb:2", "test"),
            "activejob__destroy_association__test_in_a_job": ("activejob/destroy_association_test.rb:4", "test"),
            "am__associations__sample__test_plain": ("associations/sample_test.rb:4", "def"),
        }
        assert set(rows) == set(want), sorted(set(rows) ^ set(want))
        for i, (src, kind) in want.items():
            assert (rows[i]["src"], rows[i]["kind"]) == (src, kind), (i, rows[i])
        # encryption joined the scope after this fixture was named
        assert rows["encryption__x__test_out_of_scope"]["scope"] == "in" and scope_of("elsewhere") == "out"
        job = rows["activejob__destroy_association__test_in_a_job"]
        assert (job["area"], job["shard"]) == ("associations", "ar/activejob/destroy_association_test.toml"), job
        assert O.load_toml(os.path.join(tmp, job["shard"]))["source"] == f"{JOB_CASES}/destroy_association_test.rb"
        assert rows["am__associations__sample__test_plain"]["area"] == O.AM_AREA
        assert rows["am__associations__sample__test_plain"]["shard"] == "am/associations/sample_test.toml"
        c = O.load_toml(os.path.join(tmp, "counts.toml"))
        assert c["TOTAL"]["rows"] == 9 and c[O.AM_AREA]["rows"] == 1 and c[O.AM_AREA]["grep"] == 1, c
        assert counts["associations"]["dynamic"] == 2 and counts["arel"]["it"] == 1
        assert not lint(tmp), lint(tmp)
        # a test file without tests must be listed, with a reason
        none, listing = f"{AM_CASES}/shared_only_test.rb", os.path.join(tmp, NO_TESTS)
        entry = '[[file]]\npath = "{}"\nreason = "{}"\n'
        assert lint_files(fx, tmp) == [f"{none}: a Rails test file with no manifest rows and no entry in {NO_TESTS}"]
        O.write_text(listing, entry.format(none, "includes shared tests"))
        assert not lint_files(fx, tmp), lint_files(fx, tmp)
        O.write_text(listing, entry.format(none, " "))
        assert any("no reason" in e for e in lint_files(fx, tmp))
        O.write_text(listing, entry.format(none, "x") + entry.format(f"{CASES}/gone_test.rb", "x")
                     + entry.format(f"{CASES}/associations/sample_test.rb", "x"))
        errs = lint_files(fx, tmp)
        assert any("not in the Rails checkout" in e for e in errs) and any("has manifest rows" in e for e in errs), errs
        assert any("no Rails checkout" in e for e in lint_files(os.path.join(tmp, "none"), tmp))
        # a row with a test is a `port`; a compile-fail probe is not a test
        tests, row = os.path.join(tmp, "tests"), "associations__sample__test_plain"
        O.write_text(os.path.join(tests, "ui/x.rs"), f"fn {row}() {{}}\n")
        assert not lint_ports(tmp, tests)
        O.write_text(os.path.join(tests, "a/x.rs"), f"#[tokio::test]\nasync fn {row}() {{}}\n")
        assert lint_ports(tmp, tests) == [
            f"ar/associations/sample_test.toml: {row}: status is untriaged, and tests/a/x.rs has a test for it"]
        # triage survives regeneration; dropping a triaged row fails without --force
        shard = os.path.join(tmp, "ar/associations/sample_test.toml")
        txt = open(shard).read().replace('status = "untriaged"', 'status = "na(R05)"', 1)
        O.write_text(shard, txt)
        generate(fx, tmp)
        assert O.load_toml(shard)["test"][0]["status"] == "na(R05)"
        O.write_text(shard, txt.replace('status = "na(R05)"', 'status = "na(R99)"'))
        assert any("R99" in e for e in lint(tmp))
        O.write_text(shard, txt.replace('status = "na(R05)"', 'status = "porté"'))
        assert any("bad status" in e for e in lint(tmp))
        O.write_text(os.path.join(tmp, "ar/gone_test.toml"),
                     'source="x"\narea="misc"\nscope="out"\n[[test]]\nid="gone__test_a"\nsrc="gone_test.rb:1"\narea="misc"\nstatus="port"\n')
        try:
            generate(fx, tmp)
            raise AssertionError("expected failure on dropped triaged row")
        except SystemExit as e:
            assert "gone__test_a" in str(e)
        generate(fx, tmp, force=True)
        assert not os.path.exists(os.path.join(tmp, "ar/gone_test.toml"))
        assert len(O.load_reasons(os.path.join(tmp, "reasons.toml"))) == 19
    print("manifest.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", nargs="?", choices=["generate", "lint", "counts"])
    ap.add_argument("--rails", default=RAILS, help="pinned Rails checkout (default: %(default)s)")
    ap.add_argument("--out", default=O.MANIFEST, help="manifest dir (default: %(default)s)")
    ap.add_argument("--force", action="store_true", help="allow dropping triaged rows whose test vanished")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if a.cmd == "generate":
        generate(a.rails, a.out, a.force)
        print_counts(a.out)
    elif a.cmd == "lint":
        errs = lint(a.out) + lint_files(a.rails, a.out) + lint_ports(a.out, TESTS)
        print("\n".join(errs) or f"manifest lint: ok ({len(O.load_manifest(a.out))} rows)")
        sys.exit(1 if errs else 0)
    elif a.cmd == "counts":
        print_counts(a.out)
    else:
        ap.print_help()
        sys.exit(2)


if __name__ == "__main__":
    main()

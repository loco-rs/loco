#!/usr/bin/env python3
"""Compute the KPIs (research/orm-eval/KPIS.md) from recorded outputs.

Joins the manifest with libtest output (pass/fail is never stored in the
manifest, PLAN §5.2) and reads the other result files listed below. Writes
state/KPI.md and appends one line to state/kpi-history.jsonl. Anything with no
data is reported as "not yet measured", never guessed.

Inputs (all optional; missing ones make their KPI "not yet measured"):
  <verify>/tests-<suite>-<dialect>[-<variant>].txt  libtest output (KPIs 1, 2)
  <verify>/perturb.txt       libtest output under ORACLE_PERTURB=1 (KPI 4)
  <verify>/oracle-*.jsonl    ORACLE_REPORT of each conformance run: skip-only tests do not pass
  <verify>/trybuild.txt      trybuild output (KPI 5)
  <verify>/banned.txt, api_scan.json, layers.txt   (KPI 6)
  <verify>/features.json, guide_cov.json, doctests.txt (KPI 7)
  loco-orm/docs/guide/*.md   code blocks by kind: run / no_run with reason / ignored (KPI 7, D3823)
  <verify>/summary.json      keys: mutation{caught,total} (8), repeat_identical (10),
                             end_state{sea_orm_crates,migration_crate,loco_rs_sqlite,loco_rs_postgres} (11)
  state/na-audit.json        {sampled, disagreements} (KPI 3)
  state/eval.json            {tasks, compile_first_try, pass_after_repair} (KPI 9)
  state/ratchet.json         written by ratchet.py (KPI 10)
  state/maturity/coverage.json (KPI 12, coverage.py); curve.jsonl (KPI 16, curve.py)
  <verify>/bench.json        loco-orm-bench --out (KPI 17, D136); <verify>/compile-time.json
                             loco-orm-bench/compile_time.py --out (KPI 17, optional)
  state/maturity/rounds/N/summary.json {corpus_apps, corpus_apps_agree, corpus_unexplained,
                             qgen_unexplained, faults_total, faults_passed} (KPIs 13-15)

  kpi.py [--verify DIR] [--date YYYY-MM-DD] [--no-history]
  kpi.py --self-test
"""
import argparse
import json
import os
import re
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import curve  # noqa: E402
import ormlib as O  # noqa: E402

NYM = "not yet measured"
TRYBUILD_RE = re.compile(r"^test (\S+\.rs)(?: \[[^\]]*\])? \.\.\. (\w+)")
ANSI_RE = re.compile(r"\x1b\[[0-9;]*m")
DOCTEST_RE = re.compile(r"^test (\S+) - (\S+) \(line \d+\) \.\.\. (ok|FAILED|ignored)")
GUIDE = os.path.join(O.L, "loco-orm", "docs", "guide")
FENCE_RE = re.compile(r"^\s*(`{3,}|~{3,})\s*(.*)$")
RUSTDOC_ATTRS = {"rust", "ignore", "no_run", "should_panic", "compile_fail", "test_harness", "standalone_crate"}
NO_RUN_REASON_RE = re.compile(r"^# // no_run: \S")


def guide_fences(guide=GUIDE):
    """D3823: the guide's Rust code blocks (doctests via the `guide` feature) by kind. A block is `run`
    (compiled; plain `rust`), `no_run` (with a `# // no_run: <reason>` first line), `no_run_bare` (no
    reason) or `ignored`; `compile_fail` blocks are left out. Target: 0 ignored, 0 no_run_bare.
    None when the guide is missing."""
    if not os.path.isdir(guide):
        return None
    c = {"run": 0, "no_run": 0, "no_run_bare": 0, "ignored": 0}
    for name in sorted(os.listdir(guide)):
        if not name.endswith(".md"):
            continue
        lines, i = open(os.path.join(guide, name), encoding="utf-8").read().split("\n"), 0
        while i < len(lines):
            m = FENCE_RE.match(lines[i])
            if not m:
                i += 1
                continue
            fence, info, j = m.group(1), m.group(2).strip(), i + 1
            close = re.compile(r"^\s*" + re.escape(fence[0]) + "{" + str(len(fence)) + r",}\s*$")
            while j < len(lines) and not close.match(lines[j]):
                j += 1
            body, i = lines[i + 1:j], j + 1
            attrs = [t for t in re.split(r"[\s,]+", info) if t]
            if not all(t in RUSTDOC_ATTRS or t.startswith(("edition", "ignore-")) for t in attrs):
                continue
            if "compile_fail" in attrs:
                continue
            if "ignore" in attrs or any(t.startswith("ignore-") for t in attrs):
                c["ignored"] += 1
            elif "no_run" in attrs:
                c["no_run" if body and NO_RUN_REASON_RE.match(body[0]) else "no_run_bare"] += 1
            else:
                c["run"] += 1
    return c


def pct(n, d):
    return None if not d else 100.0 * n / d


def fmt(p):
    return "–" if p is None else f"{p:.1f}%"


def verdict(parts):
    """parts: list of True (met) / False (not met) / None (not measured)."""
    if any(p is False for p in parts):
        return "not met"
    if any(p is None for p in parts) or not parts:
        return NYM
    return "met"


# Rails keeps adapter-specific tests in activerecord/test/cases/adapters/<adapter>/. A row from
# there with no explicit `dialects` is scored only on that adapter's dialect (None: one never run).
ADAPTER_DIALECTS = {"postgresql": ("postgres", "pg-only"), "sqlite3": ("sqlite", "sqlite-only"),
                    "mysql2": (None, "mysql-only"), "abstract_mysql_adapter": (None, "mysql-only"),
                    "trilogy": (None, "mysql-only")}
TRYBUILD_NOT_RUN = "trybuild-not-run"
RAILS_SKIPPED = "rails-skipped"


def row_dialects(r):
    """(dialects the row is scored on, cause): cause names the rule that narrowed the default, else None.

    Mechanical only (no row changes class by judgment): an explicit `dialects` wins; otherwise the
    row's Rails source directory decides."""
    if r.get("dialects"):
        return tuple(r["dialects"]), None
    parts = r.get("src", "").split("/")
    if len(parts) > 2 and parts[0] == "adapters" and parts[1] in ADAPTER_DIALECTS:
        d, cause = ADAPTER_DIALECTS[parts[1]]
        return ((d,) if d else ()), cause
    return O.DIALECTS, None


def trybuild_ran(vdir, suite="conformance"):
    """Run metadata: did the suite's plain sqlite run include trybuild output (D258)?"""
    p = os.path.join(vdir, f"tests-{suite}-sqlite.txt") if vdir else None
    return bool(p and os.path.exists(p) and O.parse_libtest(p, trybuild_only=True))


def rails_skipped(vdir, suite="conformance"):
    """{dialect: ids} that every run of the dialect reports as skipped by Rails itself (D3814): the
    oracle line has `rails_skipped: true`, no real check and no failure. Only that flag counts."""
    runs = {}
    if not vdir or not os.path.isdir(vdir):
        return {}
    for f in sorted(os.listdir(vdir)):
        m = O.RESULTS_RE.match(f)
        if not (m and m.group("suite") == suite):
            continue
        ids = {r["id"] for r in O.read_jsonl(os.path.join(vdir, "oracle-" + f[len("tests-"):-len(".txt")] + ".jsonl"))
               if r.get("rails_skipped") and not r.get("failed") and not r.get("checks")}
        runs.setdefault(m.group("dialect"), []).append(ids)
    return {d: set.intersection(*v) for d, v in runs.items()}


def area_stats(rows, results, tb_ran=True, skipped=None):
    """Per area: counts by status and passes per dialect over applicable rows. A ported row a named
    rule leaves out of a dialect is counted under `unscored[dialect][cause]`, never silently."""
    st = {}
    for r in rows:
        s = st.setdefault(r["area"], {"total": 0, "untriaged": 0, "na": 0, "port": 0, "compile-fail": 0,
                                       "deferred": 0, "raw": 0, "pass": {}, "applicable": {}, "unscored": {}})
        s["total"] += 1
        kind = (O.parse_status(r["status"]) or ("untriaged",))[0]
        s[kind] += 1
        if kind not in ("port", "compile-fail"):
            continue
        s["raw"] += bool(r.get("raw"))
        dialects, cause = row_dialects(r)
        for d in O.DIALECTS:
            why = cause if d not in dialects else (TRYBUILD_NOT_RUN if kind == "compile-fail" and not tb_ran else None)
            if not why and d in dialects and r["id"] in (skipped or {}).get(d, ()):
                why = RAILS_SKIPPED
            if d not in dialects and not why:
                continue  # an explicit `dialects` leaves it out: never in this denominator
            if why:
                u = s["unscored"].setdefault(d, {})
                u[why] = u.get(why, 0) + 1
                continue
            s["applicable"][d] = s["applicable"].get(d, 0) + 1
            if O.passed_on(r["id"], results.get(d, [])):
                s["pass"][d] = s["pass"].get(d, 0) + 1
    return st


def merge(stats, areas):
    out = {"total": 0, "untriaged": 0, "na": 0, "port": 0, "compile-fail": 0, "raw": 0, "pass": {}, "applicable": {},
           "unscored": {}}
    for a in areas:
        s = stats.get(a)
        if not s:
            continue
        for k in ("total", "untriaged", "na", "port", "compile-fail", "raw"):
            out[k] += s[k]
        for k in ("pass", "applicable"):
            for d, n in s[k].items():
                out[k][d] = out[k].get(d, 0) + n
        for d, causes in s["unscored"].items():
            for c, n in causes.items():
                u = out["unscored"].setdefault(d, {})
                u[c] = u.get(c, 0) + n
    return out


def unscored_text(s):
    """`not scored: sqlite pg-only 527` (nothing when no rule applied)."""
    parts = [f"{d} " + ", ".join(f"{c} {n}" for c, n in sorted(s["unscored"][d].items()))
             for d in O.DIALECTS if s["unscored"].get(d)]
    return ["not scored: " + "; ".join(parts)] if parts else []


def conformance_kpi(s, results, targets):
    triaged = pct(s["total"] - s["untriaged"], s["total"])
    parts, text = [None if triaged is None else triaged >= 100.0], [f"triaged {fmt(triaged)}"]
    for d, t in targets.items():
        if not results.get(d) or not s["applicable"].get(d):
            text.append(f"{d} {NYM}")
            parts.append(None)
            continue
        p = pct(s["pass"].get(d, 0), s["applicable"][d])
        text.append(f"{d} {s['pass'].get(d, 0)}/{s['applicable'][d]} ({fmt(p)})")
        parts.append(p >= t)
    return text, parts


def kpi_rows(rows, vdir, state):
    results = O.load_results(vdir, suite="conformance")
    stats = area_stats(rows, results, trybuild_ran(vdir) if vdir else True, rails_skipped(vdir))
    v = lambda f: os.path.join(vdir, f) if vdir else None  # noqa: E731
    summary = O.read_json(v("summary.json"), {}) or {}
    ids = {r["id"] for r in rows}
    out = {}

    # 1. Arel
    s = merge(stats, ["arel"])
    text, parts = conformance_kpi(s, results, {"sqlite": 100.0, "postgres": 100.0})
    ported = s["port"] + s["compile-fail"]
    raw = pct(s["raw"], ported)
    text.append(f"raw SQL {fmt(raw)}" if ported else f"raw SQL {NYM}")
    parts.append(None if raw is None else raw <= 10.0)
    out[1] = ("; ".join(text + unscored_text(s)), verdict(parts))

    # 2. ActiveRecord, in scope (ActiveModel has its own line in "Conformance by area", D3850)
    ar = [r["area"] for r in rows if r["scope"] == "in" and r["area"] not in ("arel", O.AM_AREA)]
    s = merge(stats, sorted(set(ar)))
    text, parts = conformance_kpi(s, results, {"sqlite": 98.0, "postgres": 98.0})
    out[2] = (f"{s['total']} rows; " + "; ".join(text + unscored_text(s)), verdict(parts))

    # 3. n/a audit
    a = O.read_json(os.path.join(state, "na-audit.json"))
    if a and a.get("sampled"):
        p = pct(a["disagreements"], a["sampled"])
        out[3] = (f"{a['disagreements']}/{a['sampled']} disagree ({fmt(p)})", verdict([p <= 5.0]))
    else:
        out[3] = (NYM, NYM)

    # 4. hollow tests under perturbation
    if v("perturb.txt") and os.path.exists(v("perturb.txt")):
        res = O.parse_libtest(v("perturb.txt"))
        skipped = O.oracle_skips(v("oracle-perturb.jsonl"))  # skip-only tests check nothing to corrupt
        # Only ported rows read the oracle; compile-fail probes (and the probes of na rows) never do,
        # so perturbing it cannot fail them (D211). KPI 4 is about the ported tests.
        ported = {r["id"] for r in rows if (O.parse_status(r["status"]) or ("",))[0] == "port"}
        live = {n for n in res if n in ported}
        hollow = sorted(n for n in live if res[n] == "ok" and n not in skipped)
        out[4] = (f"{len(hollow)} of {len(live)} still pass", verdict([not hollow]))
    else:
        out[4] = (NYM, NYM)

    # 5. compile-fail cases
    # trybuild output: a dedicated trybuild.txt, else the ui test inside the sqlite libtest log
    tb = next((v(f) for f in ("trybuild.txt", "tests-loco-orm-sqlite.txt") if v(f) and os.path.exists(v(f))), None)
    if tb:
        cases = {}
        text = ANSI_RE.sub("", open(tb, encoding="utf-8", errors="replace").read())
        # libtest's "running for over 60 seconds" notice splits a case's line; rejoin it
        text = re.sub(r"test \S+ has been running for over \d+ seconds\n", "", text)
        for line in text.splitlines():
            m = TRYBUILD_RE.match(line)
            if m:
                cases[m.group(1)] = m.group(2)
        ok = sum(r == "ok" for r in cases.values())
        out[5] = (f"{ok}/{len(cases)} rejected as expected", verdict([len(cases) >= 40 and ok == len(cases)]))
    else:
        out[5] = (NYM, NYM)

    # 6. Ruby idioms / runtime typing
    parts, text = [], []
    for name, f, count in (("banned", "banned.txt", lambda p: sum(1 for l in open(p) if l.strip())),
                           ("layers", "layers.txt", lambda p: sum(1 for l in open(p) if l.strip() and l.strip() != "layers: ok")),
                           ("api scan", "api_scan.json", lambda p: len(O.read_json(p).get("violations", [])))):
        if v(f) and os.path.exists(v(f)):
            n = count(v(f))
            text.append(f"{name} {n} hits")
            parts.append(n == 0)
        else:
            text.append(f"{name} {NYM}")
            parts.append(None)
    out[6] = ("; ".join(text), verdict(parts))

    # 7. features and guide
    feat, gc = O.read_json(v("features.json")), O.read_json(v("guide_cov.json"))
    parts, text = [], []
    if feat:
        text.append(f"features {feat['complete']}/{feat['total']}")
        parts.append(feat["complete"] == feat["total"] == 33)
    else:
        text.append(f"features {NYM}")
        parts.append(None)
    if gc:
        text.append(f"guide sections {gc['mapped']}/{gc['headings']}")
        parts.append(gc["mapped"] == gc["headings"] and gc["headings"] > 0 and not gc.get("errors"))
    else:
        text.append(f"guide sections {NYM}")
        parts.append(None)
    if v("doctests.txt") and os.path.exists(v("doctests.txt")):
        dt = [m.group(3) for m in map(DOCTEST_RE.match, open(v("doctests.txt"))) if m and "guide" in m.group(2)]
        text.append(f"guide examples {dt.count('ok')}/{len(dt)}")
        parts.append(bool(dt) and dt.count("ok") == len(dt))
    else:
        text.append(f"guide examples {NYM}")
        parts.append(None)
    # D3823: guide code blocks by kind, from the source; target 0 ignored and 0 no_run without reason.
    gf = guide_fences(GUIDE if state == O.STATE else os.path.join(state, "guide"))
    if gf:
        text.append(f"guide blocks {gf['run']} run, {gf['no_run']} no_run with reason, "
                    f"{gf['no_run_bare']} no_run without reason, {gf['ignored']} ignored")
        parts.append(gf["ignored"] == gf["no_run_bare"] == 0)
    out[7] = ("; ".join(text), verdict(parts))

    # 8. mutation score
    m = summary.get("mutation")
    if m and m.get("total"):
        p = pct(m["caught"], m["total"])
        out[8] = (f"{m['caught']}/{m['total']} caught ({fmt(p)}; gate ≥80%, final ≥90%)", verdict([p >= 90.0]))
    else:
        out[8] = (NYM, NYM)

    # 9. fresh-agent eval
    e = O.read_json(os.path.join(state, "eval.json"))
    if e and e.get("tasks"):
        c, r = pct(e["compile_first_try"], e["tasks"]), pct(e["pass_after_repair"], e["tasks"])
        out[9] = (f"compile first try {fmt(c)}; pass after one repair {fmt(r)}", verdict([c >= 70.0, r >= 90.0]))
    else:
        out[9] = (NYM, NYM)

    # 10. stable and ratcheted
    rat = O.read_json(os.path.join(state, "ratchet.json"))
    rep = summary.get("repeat_identical")
    text = [f"3x repeat {NYM if rep is None else ('identical' if rep else 'differs')}",
            f"ratchet {NYM if rat is None else ('ok' if rat.get('ok') else 'FAILED')}"]
    out[10] = ("; ".join(text), verdict([rep, None if rat is None else bool(rat.get("ok"))]))

    # 11. end state
    es = summary.get("end_state")
    if es:
        parts = [es.get("sea_orm_crates") == 0, es.get("migration_crate") is False,
                 es.get("loco_rs_sqlite"), es.get("loco_rs_postgres")]
        out[11] = (f"sea-orm crates {es.get('sea_orm_crates')}; migration crate {es.get('migration_crate')}; "
                   f"loco-rs sqlite {es.get('loco_rs_sqlite')}, postgres {es.get('loco_rs_postgres')}", verdict(parts))
    else:
        out[11] = (NYM, NYM)
    # D3820, D3836: the loco-rs tallies, every run.
    lrs = []
    for db in ("sqlite", "postgres"):
        t = O.read_json(v(f"loco_rs-{db}.json"))
        if t:
            lrs.append(f"loco-rs {db} {t['passed']} passed, {t['failed']} failed, "
                       f"{t.get('ignored', 0)} ignored")
    if lrs:
        out[11] = (("" if out[11][0] == NYM else out[11][0] + "; ") + "; ".join(lrs), out[11][1])

    # 12. maturity coverage
    cov = O.read_json(os.path.join(state, "maturity", "coverage.json"))
    if cov:
        lv = cov["levels"]
        text = [f"{k}-way {lv[k]['covered']}/{lv[k]['applicable']} ({fmt(pct(lv[k]['covered'], lv[k]['applicable']))})"
                for k in ("1", "2", "3") if k in lv]
        parts = [lv[k]["covered"] == lv[k]["applicable"] for k in ("1", "2") if k in lv]
        out[12] = (f"taxonomy v{cov.get('taxonomy_version')}: " + "; ".join(text), verdict(parts or [None]))
    else:
        out[12] = (NYM, NYM)

    # 13-15. latest maturity round summaries
    rounds = round_summaries(state)
    last = rounds[-1] if rounds else None
    if last and "corpus_apps" in last:
        out[13] = (f"{last['corpus_apps_agree']}/{last['corpus_apps']} apps agree; {last.get('corpus_unexplained', 0)} unexplained",
                   verdict([last["corpus_apps"] == 12 and last["corpus_apps_agree"] == 12 and not last.get("corpus_unexplained")]))
    else:
        out[13] = (NYM, NYM)
    q = [r.get("qgen_unexplained") for r in rounds[-3:] if "qgen_unexplained" in r]
    if q:
        out[14] = (f"unexplained per round (last {len(q)}): {q}", verdict([len(q) == 3 and not any(q)] if len(q) == 3 or any(q) else [None]))
    else:
        out[14] = (NYM, NYM)
    if last and last.get("faults_total"):
        out[15] = (f"{last['faults_passed']}/{last['faults_total']} scenarios pass",
                   verdict([last["faults_passed"] == last["faults_total"]]))
    else:
        out[15] = (NYM, NYM)

    # 16. maturity curve
    lines = O.read_jsonl(os.path.join(state, "maturity", "curve.jsonl"))
    if lines:
        st = curve.stop_status(lines)
        out[16] = (st["text"], "met" if st["stop"] else "not met")
    else:
        out[16] = (NYM, NYM)
    out[17] = bench_kpi(v("bench.json"), v("compile-time.json"))
    return out, stats


BENCH_OPS = [("b1_find_by_pk", "b1"), ("b2_list_100", "b2"), ("b3_insert", "b3"),
             ("b4_update_one_column", "b4"), ("b5_eager_100x10", "b5")]


# KPI 17's reading (D3826): the figures are time ratios, so lower is faster. On SQLite the loco-orm
# side runs on loco's direct driver and the baseline is sqlx, which is why ratios are far below 1x.
BENCH_LABEL = "time ratio loco-orm÷sqlx, lower = faster (sqlite runs on loco's direct driver, not sqlx)"


def bench_kpi(bench_path, compile_path):
    """KPI 17 (D136): loco-orm's time per operation as a multiple of raw sqlx's. Measured, no target yet."""
    b = O.read_json(bench_path) if bench_path else None
    if b and not b.get("results") and b.get("ratio"):
        # loco-orm-bench/run.sh's summary (D226, D232): ratios already taken, compile time inline.
        text = [f"{dialect} loco-orm/sqlx: " + ", ".join(f"{short} {r[k]:.2f}x" for k, short in BENCH_OPS if r.get(k))
                for dialect, r in sorted(b["ratio"].items()) if r]
        if not text:
            return (NYM, NYM)
        if b.get("compile_time_s") is not None:
            text.append(f"clean build of 30 models {b['compile_time_s']:.1f}s")
        return ("; ".join([BENCH_LABEL] + text), "measured")
    if not b or not b.get("results"):
        return (NYM, NYM)
    text = []
    for dialect, res in sorted(b["results"].items()):
        med = res.get("medians", {})
        loco, base = med.get("loco-orm"), med.get("sqlx")
        if not loco or not base:
            continue
        ratios = [f"{short} {loco[k] / base[k]:.2f}x" for k, short in BENCH_OPS if k in loco and base.get(k)]
        text.append(f"{dialect} loco-orm/sqlx: " + ", ".join(ratios))
    if not text:
        return (NYM, NYM)
    c = O.read_json(compile_path) if compile_path else None
    if c and c.get("build_seconds_median") is not None:
        text.append(f"clean build of {c.get('models')} models {c['build_seconds_median']:.1f}s")
    return ("; ".join([BENCH_LABEL] + text), "measured")


def round_summaries(state):
    # round.sh (D3826) writes rounds/<N>/, the layout round.toml names.
    d = os.path.join(state, "maturity", "rounds")
    if not os.path.isdir(d):
        return []
    ns = sorted(int(x) for x in os.listdir(d) if re.match(r"^\d+$", x))
    return [s for s in (O.read_json(os.path.join(d, str(n), "summary.json")) for n in ns) if s]


NAMES = {1: "SQL matches Arel", 2: "Behaviour matches ActiveRecord", 3: '"Not applicable" is honest',
         4: "No hollow tests", 5: "Mistakes are compile errors", 6: "No Ruby idioms or runtime typing",
         7: "Features and guide", 8: "Tests catch bugs", 9: "A newcomer can use it", 10: "Stable and ratcheted",
         11: "End state", 12: "Maturity space covered", 13: "Test apps agree with ActiveRecord",
         14: "Random queries agree", 15: "Faults and concurrency are handled", 16: "Maturity curve",
         17: "Performance against raw sqlx"}


def render(kpis, stats, vdir, date, state):
    md = ["# ORM KPIs", "", f"Generated by `scripts/orm/kpi.py`{' on ' + date if date else ''} from "
          f"`{os.path.relpath(vdir, state) if vdir else 'no verify run'}`. Targets: `research/orm-eval/KPIS.md`.", "",
          "| # | KPI | Current | Status |", "|---|---|---|---|"]
    md += [f"| {k} | {NAMES[k]} | {kpis[k][0]} | {kpis[k][1]} |" for k in sorted(kpis)]
    md += ["", "## Conformance by area", "",
           "| area | rows | untriaged | n/a | port | compile-fail | sqlite | postgres |", "|---|---|---|---|---|---|---|---|"]
    for a in O.AREAS:
        s = stats.get(a)
        if not s:
            continue
        cells = [f"{s['pass'].get(d, 0)}/{s['applicable'].get(d, 0)}" for d in O.DIALECTS]
        md.append(f"| {a} | {s['total']} | {s['untriaged']} | {s['na']} | {s['port']} | {s['compile-fail']} | " + " | ".join(cells) + " |")
    md += ["", "## Rows not scored on a dialect", "",
           "Ported rows that a named rule leaves out of a dialect's denominator (kpi.py `row_dialects`, "
           "`trybuild_ran`); no row is moved by hand.", ""]
    total = merge(stats, list(stats))
    causes = sorted({c for d in O.DIALECTS for c in total["unscored"].get(d, {})})
    if causes:
        md += ["| cause | " + " | ".join(O.DIALECTS) + " |", "|---" * (len(O.DIALECTS) + 1) + "|"]
        md += [f"| {c} | " + " | ".join(str(total["unscored"].get(d, {}).get(c, 0)) for d in O.DIALECTS) + " |"
               for c in causes]
    else:
        md.append("none")
    lines = O.read_jsonl(os.path.join(state, "maturity", "curve.jsonl"))
    md += ["", "## Maturity curve", ""] + (curve.table(lines) if lines else [NYM])
    return "\n".join(md) + "\n"


def run(manifest, vdir, state, date, history=True):
    rows = O.load_manifest(manifest)
    kpis, stats = kpi_rows(rows, vdir, state)
    O.write_text(os.path.join(state, "KPI.md"), render(kpis, stats, vdir, date, state))
    entry = {"date": date, "verify": os.path.basename(vdir) if vdir else None,
             "kpis": {str(k): {"value": v[0], "status": v[1]} for k, v in sorted(kpis.items())},
             "pass_counts": {f"{a}/{d}": s["pass"].get(d, 0) for a, s in sorted(stats.items()) for d in O.DIALECTS},
             "triage": {a: {"total": s["total"], "untriaged": s["untriaged"], "na": s["na"]} for a, s in sorted(stats.items())},
             "unscored": merge(stats, list(stats))["unscored"]}
    if history:
        with open(os.path.join(state, "kpi-history.jsonl"), "a", encoding="utf-8") as f:
            f.write(json.dumps(entry, sort_keys=True) + "\n")
    return kpis, entry


def self_test():
    fx = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "kpi")
    with tempfile.TemporaryDirectory() as tmp:
        state = os.path.join(tmp, "state")
        shutil.copytree(os.path.join(fx, "state"), state)
        vdir = os.path.join(state, "verify", "1")
        kpis, entry = run(os.path.join(fx, "manifest"), vdir, state, "2026-12-02")
        md1 = open(os.path.join(state, "KPI.md")).read()
        run(os.path.join(fx, "manifest"), vdir, state, "2026-12-02")
        assert md1 == open(os.path.join(state, "KPI.md")).read(), "not deterministic"
        assert len(kpis) == 17 and len(O.read_jsonl(os.path.join(state, "kpi-history.jsonl"))) == 2
        # arel: 3 rows, 2 port (one only on postgres), 1 na; sqlite run lacks the sqlite-rev pass of a1
        assert "sqlite 0/1" in kpis[1][0] and "postgres 2/2" in kpis[1][0], kpis[1]
        assert kpis[1][1] == "not met"
        assert "sqlite 1/2 (50.0%)" in kpis[2][0] and kpis[2][1] == "not met", kpis[2]
        assert kpis[4] == ("1 of 2 still pass", "not met"), kpis[4]
        assert kpis[3] == (NYM, NYM) and kpis[16][1] == NYM and kpis[17] == (NYM, NYM)
        bench = {"results": {"sqlite": {"medians": {
            "loco-orm": {"b1_find_by_pk": 30.0, "b2_list_100": 100.0, "b3_insert": 40.0, "b4_update_one_column": 50.0, "b5_eager_100x10": 3000.0},
            "sqlx": {"b1_find_by_pk": 20.0, "b2_list_100": 80.0, "b3_insert": 40.0, "b4_update_one_column": 25.0, "b5_eager_100x10": 2000.0}}}}}
        with open(os.path.join(vdir, "bench.json"), "w") as f:
            json.dump(bench, f)
        kpis, _ = run(os.path.join(fx, "manifest"), vdir, state, "2026-12-02", history=False)
        assert kpis[17] == (f"{BENCH_LABEL}; sqlite loco-orm/sqlx: b1 1.50x, b2 1.25x, b3 1.00x, b4 2.00x, b5 1.50x", "measured"), kpis[17]
        with open(os.path.join(vdir, "bench.json"), "w") as f:
            json.dump({"ratio": {"sqlite": {"b1_find_by_pk": 1.553, "b2_list_100": 0.846}, "postgres": {"b3_insert": 1.068}},
                       "compile_time_s": 10.71}, f)
        kpis, _ = run(os.path.join(fx, "manifest"), vdir, state, "2026-12-02", history=False)
        assert kpis[17] == (f"{BENCH_LABEL}; postgres loco-orm/sqlx: b3 1.07x; sqlite loco-orm/sqlx: b1 1.55x, b2 0.85x; "
                            "clean build of 30 models 10.7s", "measured"), kpis[17]
        # an ActiveModel shard has its own line in the area table and leaves KPI 2 as it was (above)
        assert "| activemodel | 1 | 1 | 0 | 0 | 0 | 0/0 | 0/0 |" in md1 and entry["triage"]["activemodel"]["untriaged"] == 1, md1
        assert entry["pass_counts"]["arel/postgres"] == 2 and entry["triage"]["associations"]["untriaged"] == 1
        assert "| associations | 3 | 1 | 0 | 2 | 0 | 1/2 | 2/2 |" in md1, md1
        # Named rules only: an adapters/postgresql row is scored on postgres alone; without trybuild
        # output a compile-fail row is scored nowhere; an explicit `dialects` is never a cause.
        rs = [{"id": "p", "area": "adapters", "src": "adapters/postgresql/x_test.rb:1", "status": "port"},
              {"id": "s", "area": "adapters", "src": "adapters/sqlite3/x_test.rb:1", "status": "port"},
              {"id": "e", "area": "adapters", "src": "adapters/postgresql/x_test.rb:2", "status": "port",
               "dialects": ["postgres", "sqlite"]},
              {"id": "c", "area": "adapters", "src": "base_test.rb:1", "status": "compile-fail"},
              {"id": "o", "area": "adapters", "src": "base_test.rb:2", "status": "port", "dialects": ["postgres"]}]
        res = {"sqlite": [{"s": "ok", "e": "ok"}], "postgres": [{"p": "ok", "o": "ok"}]}
        s = merge(area_stats(rs, res, tb_ran=False), ["adapters"])
        assert s["unscored"] == {"sqlite": {"pg-only": 1, "trybuild-not-run": 1},
                                 "postgres": {"sqlite-only": 1, "trybuild-not-run": 1}}, s["unscored"]
        assert s["applicable"] == {"sqlite": 2, "postgres": 3} and s["pass"] == {"sqlite": 2, "postgres": 2}, s
        assert unscored_text(s) == ["not scored: sqlite pg-only 1, trybuild-not-run 1; "
                                    "postgres sqlite-only 1, trybuild-not-run 1"], unscored_text(s)
        assert area_stats(rs, res)["adapters"]["applicable"] == {"sqlite": 3, "postgres": 4}
        # D3814: a row Rails skips on a dialect (every run's oracle says rails_skipped) is unscored there.
        res2 = {"sqlite": [{"s": "skipped", "e": "ok"}], "postgres": [{"p": "ok", "o": "ok"}]}
        s = merge(area_stats(rs, res2, skipped={"sqlite": {"s"}}), ["adapters"])
        assert s["unscored"] == {"sqlite": {"pg-only": 1, "rails-skipped": 1}, "postgres": {"sqlite-only": 1}}, s
        assert s["applicable"] == {"sqlite": 2, "postgres": 4}, s
        for tag, ids in (("sqlite", ["s", "e"]), ("sqlite-rev", ["s"])):
            with open(os.path.join(vdir, f"tests-conformance-{tag}.txt"), "w") as f:
                f.write("")
            with open(os.path.join(vdir, f"oracle-conformance-{tag}.jsonl"), "w") as f:
                f.writelines(json.dumps({"id": i, "rails_skipped": True, "checks": 0, "failed": False}) + "\n" for i in ids)
        assert rails_skipped(vdir) == {"sqlite": {"s"}, "postgres": set()}, rails_skipped(vdir)
        assert "## Rows not scored on a dialect" in md1
        # D3823: guide code blocks by kind; non-Rust and compile_fail blocks are not counted.
        os.makedirs(os.path.join(state, "guide"))
        with open(os.path.join(state, "guide", "a.md"), "w") as f:
            f.write("```rust\nx\n```\n```\ny\n```\n````rust,no_run\n# // no_run: needs PostgreSQL\n```\n````\n"
                    "```rust,no_run\nz\n```\n```rust,ignore\n```\n```sql\nSELECT 1\n```\n```rust,compile_fail\n```\n")
        assert guide_fences(os.path.join(state, "guide")) == {"run": 2, "no_run": 1, "no_run_bare": 1, "ignored": 1}
        kpis, _ = run(os.path.join(fx, "manifest"), vdir, state, "2026-12-02", history=False)
        assert "guide blocks 2 run, 1 no_run with reason, 1 no_run without reason, 1 ignored" in kpis[7][0], kpis[7]
        assert kpis[7][1] == "not met", kpis[7]
    print("kpi.py self-test: ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--manifest", default=O.MANIFEST)
    ap.add_argument("--state", default=O.STATE)
    ap.add_argument("--verify", help="verify dir (default: highest state/verify/N)")
    ap.add_argument("--date", help="date stamp for KPI.md and history (kept out by default for determinism)")
    ap.add_argument("--no-history", action="store_true", help="do not append to kpi-history.jsonl")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    vdir = a.verify or O.latest_verify(a.state)
    kpis, entry = run(a.manifest, vdir, a.state, a.date, not a.no_history)
    for k in sorted(kpis):
        print(f"{k:2} {kpis[k][1]:17} {kpis[k][0]}")
    for d in O.DIALECTS:
        for c, n in sorted(entry["unscored"].get(d, {}).items()):
            print(f"   not scored on {d}: {c} {n}")


if __name__ == "__main__":
    main()

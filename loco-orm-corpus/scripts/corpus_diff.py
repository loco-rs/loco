#!/usr/bin/env python3
"""KPI 13 corpus diff (PLAN 5A.3, CONVENTIONS sections 1 and 3).

usage: corpus_diff.py <app> [--steps G01,G02] [--workdir DIR]

Seeds one SQLite snapshot with the Loco binary (`ledger setup`: Loco's migrations + gen.rs), runs
the Loco side and the ActiveRecord side on per-side copies of it, then compares every step line
(canonicalised: keys sorted, no whitespace) and a canonical dump of every table. Exit 0 = no
differences. Rows compare as multisets unless a step declares total order (pilot: dump only).
"""
import argparse, json, os, re, shutil, sqlite3, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def canon(v):
    return json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False,
                      default=lambda b: {"blob": b.hex()} if isinstance(b, (bytes, bytearray)) else str(b))


def lines(cmd, **kw):
    p = subprocess.run(cmd, capture_output=True, text=True, **kw)
    out = {}
    for ln in p.stdout.splitlines():
        if ln.startswith("{"):
            d = json.loads(ln)
            out[d["step"]] = canon(d["value"])
    return out, p.returncode, p.stderr


_TS = re.compile(r"^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d)(?:\.(\d{1,6}))?$")


def norm(v):
    """SQLite stores timestamps as text; AR omits a zero fraction, loco always writes six digits
    (D640: same instant, different spelling, so compare the instant)."""
    if isinstance(v, str):
        m = _TS.match(v)
        if m:
            return m.group(1) + "." + (m.group(2) or "").ljust(6, "0")
    return v


# D903: ids handed out inside a concurrent step depend on scheduling; compare those tables as
# multisets of rows without the id column (the step's own output stays scheduling-independent).
SCHED_IDS = {("cms", "cms.37"): ["taggings"],
             # social.32: 32 tasks race to like one post; which user gets which id (and notification id) is scheduling.
             ("social", "32"): ["likes", "notifications"]}


# D663: columns recording which task won a race (messaging M38-M40) are masked, tables compared as multisets.
RACY = {"messaging": ({"M38", "M39", "M40"}, {"conversations": ["id"], "memberships": ["conversation_id"],
                                              "messages": ["seq"], "reactions": ["user_id"]}),
        # D672: commerce.21/.23 race guest checkouts for the last unit / one single-use code; which racer's
        # order lands on the winning row (email, idempotency_key) is scheduling, the set of orders is not.
        "commerce": ({"21", "23"}, {"orders": ["email", "idempotency_key"]})}


def dump(path, unordered=(), mask=None):
    for attempt in range(6):
        try:
            return _dump(path, unordered, mask or {})
        except sqlite3.DatabaseError:
            if attempt == 5:
                raise
            time.sleep(0.5)


# Concurrent steps (saas.28) give each task a title but the lock decides which task gets which
# issue number, so the title/number pairing is scheduling dependent; the numbers are not.
SCHEDULE_DEPENDENT = re.compile(r"Concurrent \d+")


def _dump(path, unordered=(), mask=None):
    mask = mask or {}
    c = sqlite3.connect(path)
    res = {}
    for (t,) in c.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' and name not like 'schema_%' and name not like 'ar_internal%' order by 1"):
        cols = [r[1] for r in c.execute(f'pragma table_info("{t}")')]
        pk = [r[1] for r in sorted(c.execute(f'pragma table_info("{t}")'), key=lambda r: r[5]) if r[5]] or cols[:1]
        rows = c.execute(f'select * from "{t}" order by ' + ",".join(f'"{k}"' for k in pk)).fetchall()
        if t in mask:
            idx = [cols.index(m) for m in mask[t]]
            rows = sorted((tuple(None if i in idx else v for i, v in enumerate(r)) for r in rows), key=repr)
        elif t in unordered:
            rows = sorted((tuple(x for x, n in zip(r, cols) if n not in pk) for r in rows), key=repr)
        res[t] = SCHEDULE_DEPENDENT.sub("Concurrent #", canon([[norm(x) for x in r] for r in rows]))
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("--steps", default="")
    ap.add_argument("--workdir", default=None)
    a = ap.parse_args()
    steps = [s for s in a.steps.split(",") if s]
    wd = a.workdir or tempfile.mkdtemp(prefix=f"corpus-{a.app}-")
    base = os.path.join(wd, "snapshot.db")
    app_dir = os.path.join(ROOT, "loco-orm-corpus", "apps", a.app)
    exe = os.environ.get("CORPUS_BIN") or os.path.join(ROOT, "target", "debug", a.app)
    subprocess.run([exe, "setup", base], check=True)
    loco_db, ar_db = os.path.join(wd, "loco.db"), os.path.join(wd, "ar.db")
    for dst in (loco_db, ar_db):  # backup API: a plain file copy misses a live -wal
        src_c, dst_c = sqlite3.connect(base), sqlite3.connect(dst)
        src_c.backup(dst_c)
        src_c.close()
        dst_c.close()
    loco, rc1, e1 = lines([exe, "run", loco_db, *steps])
    ar, rc2, e2 = lines(["ruby", os.path.join(app_dir, "ruby", "run.rb"), ar_db, *steps],
                        env={**os.environ, "BUNDLE_GEMFILE": os.path.join(ROOT, "research/orm-eval/activerecord/Gemfile"), "RUBYOPT": "-rbundler/setup"})
    bad = 0
    for s in sorted(set(loco) | set(ar)):
        if loco.get(s) != ar.get(s):
            bad += 1
            print(f"DIFF {s}\n  loco: {loco.get(s)}\n  ar:   {ar.get(s)}")
        else:
            print(f"ok   {s}")
    un = [t for (app, st), ts in SCHED_IDS.items() if app == a.app and (not steps or st in steps) for t in ts]
    racy, mask = RACY.get(a.app, (set(), {}))
    mask = mask if (racy & set(steps) or (not steps and racy)) else {}
    dl, da = dump(loco_db, un, mask), dump(ar_db, un, mask)
    for t in sorted(set(dl) | set(da)):
        if dl.get(t) != da.get(t):
            bad += 1
            print(f"DIFF table {t}")
            a_rows, b_rows = json.loads(dl.get(t) or "[]"), json.loads(da.get(t) or "[]")
            for i in range(max(len(a_rows), len(b_rows))):
                x = a_rows[i] if i < len(a_rows) else None
                y = b_rows[i] if i < len(b_rows) else None
                if x != y:
                    print(f"  row {i}\n  loco: {x}\n  ar:   {y}")
                    break
    if rc1 or rc2:
        print(f"exit codes loco={rc1} ar={rc2}\n{e1}\n{e2}", file=sys.stderr)
        bad += 1
    print(f"{a.app}: {len(set(loco) | set(ar))} steps, {bad} differences")
    sys.exit(1 if bad else 0)


main()

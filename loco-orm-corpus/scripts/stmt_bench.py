#!/usr/bin/env python3
"""D1858: statements and wall time per corpus step, Loco against ActiveRecord.

usage: stmt_bench.py <app> [--pg ADMIN_URL] [--steps G01,..] [--md]

Runs both sides with CORPUS_STATS=1 (see apps/stats.rs and apps/stats.rb) on the snapshot corpus_diff.py
builds, and prints one row per step: statements (all / without BEGIN, SAVEPOINT, COMMIT), wall milliseconds,
and `MORE` where Loco sent more statements than ActiveRecord. Wall time is for information only.
"""
import argparse, os, re, sqlite3, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus_diff as cd

ROOT = cd.ROOT


def sqls(stderr):
    """CORPUS_STATS=2: the statements of each step, in order (they precede the step's STAT line)."""
    out, cur = {}, []
    for ln in stderr.splitlines():
        if ln.startswith("SQL "):
            cur.append(ln[4:])
        elif ln.startswith("STAT "):
            out[ln.split()[1]] = cur
            cur = []
    return out


def stats(stderr):
    out = {}
    for ln in stderr.splitlines():
        m = re.match(r"STAT (\S+) (\d+) (\d+) ([\d.]+)", ln)
        if m:
            out[m.group(1)] = (int(m.group(2)), int(m.group(3)), float(m.group(4)))
    return out


def run_both(a, exe, app_dir, steps, loco_target, ar_target):
    env = {**os.environ, "CORPUS_STATS": "2" if os.environ.get("STMT_SQL") else "1"}
    p1 = subprocess.run([exe, "run", loco_target, *steps], capture_output=True, text=True, env=env)
    aenv = {**env, "BUNDLE_GEMFILE": os.environ.get("CORPUS_AR_GEMFILE") or os.path.join(ROOT, "research/orm-eval/activerecord/Gemfile"),
            "RUBYOPT": "-rbundler/setup"}
    p2 = subprocess.run(["ruby", os.path.join(app_dir, "ruby", "run.rb"), ar_target, *steps], capture_output=True, text=True, env=aenv)
    if os.environ.get("STMT_SQL"):
        l, r = sqls(p1.stderr), sqls(p2.stderr)
        for st in sorted(set(l) & set(r)):
            print(f"-- {st}: loco {len(l[st])}, AR {len(r[st])}")
            print("  loco:")
            for q in l[st]:
                print("    " + q[:200])
            print("  ar:")
            for q in r[st]:
                print("    " + q[:200])
    return stats(p1.stderr), stats(p2.stderr)


def table(app, dialect, loco, ar, md):
    rows, more = [], 0
    for s in sorted(set(loco) | set(ar), key=lambda x: (len(x), x)):
        l, r = loco.get(s), ar.get(s)
        if not l or not r:
            continue
        flag = "MORE" if l[0] - l[1] > r[0] - r[1] else ""
        more += bool(flag)
        rows.append((s, l[0], l[0] - l[1], r[0], r[0] - r[1], l[2], r[2], flag))
    head = f"{app} on {dialect}"
    if md:
        print(f"\n### {head}\n\n| step | loco stmts | loco (no tx) | AR stmts | AR (no tx) | loco ms | AR ms | |\n|---|---|---|---|---|---|---|---|")
        for r in rows:
            print(f"| {r[0]} | {r[1]} | {r[2]} | {r[3]} | {r[4]} | {r[5]:.1f} | {r[6]:.1f} | {r[7]} |")
    else:
        print(f"== {head}")
        for r in rows:
            print(f"{r[0]:>6} loco {r[1]:>4} ({r[2]:>4})  ar {r[3]:>4} ({r[4]:>4})  {r[5]:>9.1f}ms {r[6]:>9.1f}ms {r[7]}")
    tl = sum(r[2] for r in rows)
    ta = sum(r[4] for r in rows)
    print(f"{app} {dialect}: {len(rows)} steps, statements without transaction control loco {tl} vs AR {ta}, steps with MORE: {more}")
    return more


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("--pg")
    ap.add_argument("--steps", default="")
    ap.add_argument("--md", action="store_true")
    ap.add_argument("--assert", dest="check", action="store_true", help="exit 1 when any step sends more data statements than ActiveRecord")
    a = ap.parse_args()
    steps = [s for s in a.steps.split(",") if s]
    app_dir = os.path.join(ROOT, "loco-orm-corpus", "apps", a.app)
    exe = os.environ.get("CORPUS_BIN") or os.path.join(ROOT, "target", "debug", a.app)
    wd = tempfile.mkdtemp(prefix=f"stmt-{a.app}-")
    base = os.path.join(wd, "snapshot.db")
    subprocess.run([exe, "setup", base], check=True)
    if not a.pg:
        dbs = [os.path.join(wd, "loco.db"), os.path.join(wd, "ar.db")]
        for dst in dbs:
            s_c, d_c = sqlite3.connect(base), sqlite3.connect(dst)
            s_c.backup(d_c)
            s_c.close()
            d_c.close()
        loco, ar = run_both(a, exe, app_dir, steps, dbs[0], dbs[1])
        sys.exit(1 if table(a.app, "sqlite", loco, ar, a.md) and a.check else 0)
    tag = f"sb_{re.sub(r'[^a-z0-9]', '_', a.app.lower())}_{os.getpid()}"
    names = {k: f"{tag}_{k}" for k in ("snap", "loco", "ar")}
    admin = cd.pg_conn(a.pg)
    try:
        admin.execute(f'create database "{names["snap"]}"')
        snap = cd.pg_url(a.pg, names["snap"])
        subprocess.run([exe, "schema", snap], check=True)
        cd.pg_load(snap, base)
        for k in ("loco", "ar"):
            admin.execute(f'create database "{names[k]}" template "{names["snap"]}"')
        loco, ar = run_both(a, exe, app_dir, steps, cd.pg_url(a.pg, names["loco"]), cd.pg_url(a.pg, names["ar"]))
        more = table(a.app, "postgres", loco, ar, a.md)
    finally:
        for n in names.values():
            admin.execute(f'drop database if exists "{n}" with (force)')
    sys.exit(1 if more and a.check else 0)


main()

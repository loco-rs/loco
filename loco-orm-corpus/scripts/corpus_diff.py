#!/usr/bin/env python3
"""KPI 13 corpus diff (PLAN 5A.3, CONVENTIONS sections 1 and 3).

usage: corpus_diff.py <app> [--steps G01,G02] [--workdir DIR] [--pg ADMIN_URL] [--seed N] [--seed-check N]

Seeds one SQLite snapshot with the Loco binary (`ledger setup`: Loco's migrations + gen.rs), runs
the Loco side and the ActiveRecord side on per-side copies of it, then compares every step line
(canonicalised: keys sorted, no whitespace) and a canonical dump of every table. Exit 0 = no
differences. Rows compare as multisets unless a step declares total order (pilot: dump only).

PG tier (`--pg postgres://user:pw@host/db`, needs `pip install "psycopg[binary]"` and the `pg` gem; D646): the same
SQLite-seeded snapshot is loaded into a PostgreSQL database whose schema the app binary created
(`<app> schema <url>`: migrations only), cloned per side with CREATE DATABASE .. TEMPLATE, and both sides run
with a `postgres://` URL in place of the file path (`<app> run <url> [steps]`, `ruby/run.rb <url> [steps]`; the Ruby
side connects with `scripts/ar_connect.rb`). ADMIN_URL names any database the role can use to create others.
Rows are loaded by column type (see `pg_load`); any app adopts the tier by providing `schema` and URL-aware `run`.

Data seeds (`--seed N`): `setup` runs with CORPUS_SEED=N in its environment, for an app whose gen.rs reads it;
without the flag the variable is not set and the app uses its own default. `--seed-check N` runs no steps: it seeds
twice with seed 1 and once with seed N and prints one line per app, `seed_sensitive yes|no|nondeterministic`
(nondeterministic: two seed-1 snapshots already differ, so the comparison says nothing).
"""
import argparse, json, os, re, shutil, sqlite3, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def canon(v):
    return json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False,
                      default=lambda b: {"blob": b.hex()} if isinstance(b, (bytes, bytearray)) else str(b))


_CTX = {"app": None, "dialect": "sqlite"}


# Loco's strict loading error is Rails' text followed by one sentence that names the fix. That sentence, whole and
# at the end of the text, is left out of the comparison; everything before it is compared.
STRICT_LOADING_FIX = re.compile(r" Load it with the records: add `\.preload\(\w+::\w+\)` to the query\.$")
STRICT_LOADING_APPS = {"nplusonex", "readonlyx"}


def expected_diff(app, dialect, value):
    if app not in STRICT_LOADING_APPS:
        return value
    if isinstance(value, str) and " is marked for strict_loading. " in value:
        return STRICT_LOADING_FIX.sub("", value)
    if isinstance(value, dict):
        return {k: expected_diff(app, dialect, v) for k, v in value.items()}
    if isinstance(value, list):
        return [expected_diff(app, dialect, v) for v in value]
    return value


def setup(exe, path, seed=None):
    """`<app> setup <path>`, with CORPUS_SEED set when a data seed was given."""
    env = {**os.environ, "CORPUS_SEED": str(seed)} if seed is not None else None
    subprocess.run([exe, "setup", path], check=True, env=env)


def seed_check(a, exe, wd):
    snaps = {}
    for tag, seed in (("a", 1), ("b", 1), ("n", a.seed_check)):
        path = os.path.join(wd, f"seed-{tag}.db")
        setup(exe, path, seed)
        snaps[tag] = dump(path)
    unstable = sorted(t for t in set(snaps["a"]) | set(snaps["b"]) if snaps["a"].get(t) != snaps["b"].get(t))
    moved = sorted(t for t in set(snaps["a"]) | set(snaps["n"]) if snaps["a"].get(t) != snaps["n"].get(t))
    verdict = "nondeterministic" if unstable else ("yes" if moved else "no")
    detail = unstable if unstable else moved
    print(f"{a.app}: seed_sensitive {verdict} (seed 1 vs {a.seed_check}; tables: {','.join(detail) or '-'})")
    return 0


def lines(cmd, **kw):
    p = subprocess.run(cmd, capture_output=True, text=True, **kw)
    out = {}
    for ln in p.stdout.splitlines():
        if ln.startswith("{"):
            d = json.loads(ln)
            out[d["step"]] = canon(expected_diff(_CTX["app"], _CTX["dialect"], d["value"]))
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
SCHED_IDS = {("cms", "cms.37"): ["taggings",
                                 # D1831: the cms.37 racers that lose burn tag sequence values, so the
                                 # ids of tags created afterwards depend on scheduling (v123 PG: 1206 vs 1212).
                                 "tags"],
             # social.32: 32 tasks race to like one post; which user gets which id (and notification id) is scheduling.
             ("social", "32"): ["likes", "notifications"],
             # D976: which of the 32 racing tasks gets which surrogate id depends on scheduling.
             ("social", "social.32"): ["likes", "notifications"],
             # PG: two concurrent backfills split the visits between them; ids follow the split.
             ("analytics", "A39"): ["goal_conversions"]}


# D663: columns recording which task won a race (messaging M38-M40) are masked, tables compared as multisets.
# D1714: M40 also masks reactions.id: PostgreSQL ON CONFLICT DO NOTHING burns a sequence value per ignored racer,
# so which id the winning row carries depends on how many racers reached the INSERT first.
# D1118: Loco derives encryption keys with HKDF, Rails with PBKDF2, so the stored ssn ciphertext differs by
# design (loco-orm/src/encryption.rs). Steps compare the decrypted values and the lookups; only the raw column is masked.
MEDRECORDS_STEPS = {f"M{n:02d}" for n in range(1, 11)}
RACY = {"vault": ({f"V{i:02}" for i in range(1, 12)}, {"members": ["email", "ssn", "notes", "original_email"]}),  # D985: random-IV ciphertext differs on every write
        # XF/D1837: secrets. original_email, pin, recovery are random-IV ciphertext (D985, random in Rails too). token, tier and
        # email are deterministic and NOT masked: until D1838 (HKDF -> PBKDF2, supersedes D1118) merges, SC15 and the accounts
        # table dump are expected to differ (EXPECTED_DIFF below). When D1838 is in: delete both EXPECTED_DIFF entries.
        "secrets": ({f"SC{i:02}" for i in range(1, 16)}, {"accounts": ["original_email", "pin", "recovery"]}),
        # XF/D1863: encrypt. Random-IV columns (bio, note, original_email) are masked (D985); the deterministic ones (ssn, email, nick)
        # are NOT masked: their stored ciphertext differs until D1838, so EN15 and the people table are in EXPECTED_DIFF.
        "encrypt": ({f"EN{i:02}" for i in range(1, 16)}, {"people": ["bio", "note", "original_email"]}),
        "tokens": ({f"T{i:02}" for i in range(1, 19)}, {"users": ["token", "auth_token", "password_digest", "recovery_password_digest"]}),  # D1868: random tokens and bcrypt salts differ on every run
        "tokensx2": ({f"X{i:02}" for i in range(1, 10)}, {"users": ["token", "init_token"]}),  # D2100: random secure tokens differ on every run
        "securepass2": ({f"P{i:02}" for i in range(1, 8)}, {"users": ["password_digest", "recovery_password_digest", "pin_digest"]}),  # D2107: bcrypt salts differ on every run
        "vault": ({f"V{i:02}" for i in range(1, 12)}, {"members": ["email", "ssn", "notes", "original_email"]}),  # D985: random-IV ciphertext differs on every write
        "messaging": ({"M38", "M39", "M40"}, {"conversations": ["id"], "memberships": ["conversation_id"],
                                              "messages": ["seq"], "reactions": ["user_id", "id"]}),
        "medrecords": (MEDRECORDS_STEPS, {"people": ["ssn"]}),
        # ticketing T13: eight racers upsert one section_stats row. PostgreSQL ON CONFLICT DO UPDATE calls nextval
        # before the conflict check, so the id the surviving row carries depends on which racer inserted first.
        "ticketing": ({"T13"}, {"section_stats": ["id"]}),
        "normalizes": ({"N09"}, {"users": ["tax_id"]}),  # D1118: HKDF vs PBKDF2, the raw ciphertext differs by design
        # D1904: defaults F01-F08 let the database fill a random token and the clock; those two columns differ by run.
        "defaults": ({f"F{n:02d}" for n in range(1, 9)}, {"items": ["token", "stamped_at"]}),
        # D1910: Rails writes a Date given to a datetime column as the bare date text; loco-orm writes midnight.
        # The reads (Y03) are compared by the steps; the stored spelling of that one column is masked.
        "datetimes": ({f"Y{n:02d}" for n in range(1, 8)}, {"events": ["at"]}),
        # D1352: ledger G37-G41 hand out journal/entry/hold ids by task scheduling.
        # D1353: G46 (pool exhaustion) interleaves its 4 winning transfers the same way.
        "ledger": ({"G37", "G38", "G39", "G40", "G41", "G46"},
                   {"journals": ["id"], "entries": ["id", "journal_id", "account_id"], "holds": ["id", "reference"],
                    # G38: which joint wallet wins the write skew is scheduling dependent.
                    "accounts": ["balance", "entries_count", "lock_version"]}),
        # D1359: social 32-34/45 race N likers; which user takes which like/notification id is scheduling.
        "social": ({"32", "33", "34", "45"}, {"likes": ["id", "user_id"], "notifications": ["id", "actor_id"],
                                                     # 34: the mutual follow's two rows take ids by arrival.
                                                     "follows": ["id", "follower_id", "followee_id"]}),
        # D1360: commerce 21-23 race guest checkouts for scarce stock; which racers win, and how many
        # sequence values the losers burn, decide the order/line item ids and numbers that follow.
        "commerce": ({"21", "22", "23"}, {"orders": ["id", "number", "email", "idempotency_key"],
                                          "line_items": ["id", "order_id"], "order_discounts": ["order_id"],
                                          "stock_movements": ["order_id"]}),
        # D977: auction R01/R02 race 16 bidders; which bids land (and so counters, lock_version,
        # the winning bid) depends on scheduling. Step output is outcome-independent; tables are masked.
        "auction": ({"R01", "R02"}, {"auctions": ["bids_count", "lock_version", "current_price_cents", "high_bidder_id"],
                                     "bids": ["!auction_id=10,12", "id", "bidder_id", "amount_cents"], "users": ["bids_count"]})}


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

def _masked(rows, cols, spec):
    # "!col=1,2" drops the rows whose col is in {1,2} (rows only a race creates); other entries are masked columns.
    for m in [m for m in spec if m.startswith("!")]:
        col, vals = m[1:].split("=")
        i, drop = cols.index(col), {int(v) for v in vals.split(",")}
        rows = [r for r in rows if r[i] not in drop]
    return rows, [cols.index(m) for m in spec if not m.startswith("!")]


def _by_slug(rows, cols, slugs):
    # cms.37: the racers that lose burn tag sequence values, so the id the "concurrency" tag gets
    # (and with it taggings.tag_id) depends on scheduling (D1831). The unordered taggings are
    # compared by the tag's slug, which names the same tag in both runs.
    if "tag_id" not in cols or not slugs:
        return rows
    i = cols.index("tag_id")
    return [tuple(slugs.get(v, v) if n == i else v for n, v in enumerate(r)) for r in rows]


def _dump(path, unordered=(), mask=None):
    mask = mask or {}
    c = sqlite3.connect(path)
    res = {}
    for (t,) in c.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' and name not like 'schema_%' and name not like 'ar_internal%' order by 1"):
        cols = [r[1] for r in c.execute(f'pragma table_info("{t}")')]
        pk = [r[1] for r in sorted(c.execute(f'pragma table_info("{t}")'), key=lambda r: r[5]) if r[5]] or cols[:1]
        rows = c.execute(f'select * from "{t}" order by ' + ",".join(f'"{k}"' for k in pk)).fetchall()
        if t in mask:
            rows, idx = _masked(rows, cols, mask[t])
            rows = sorted((tuple(None if i in idx else v for i, v in enumerate(r)) for r in rows), key=repr)
        elif t in unordered:
            if t == "taggings":
                rows = _by_slug(rows, cols, {i: f"{sid}:{slug}" for i, sid, slug in c.execute('select id, site_id, slug from tags')} if "tags" in [x[0] for x in c.execute("select name from sqlite_master where type='table'")] else {})
            rows = sorted((tuple(x for x, n in zip(r, cols) if n not in pk) for r in rows), key=repr)
        res[t] = SCHEDULE_DEPENDENT.sub("Concurrent #", canon([[norm(x) for x in r] for r in rows]))
    return res


def pg_conn(url, dbname=None):
    try:
        import psycopg
    except ImportError:
        sys.exit('corpus_diff --pg needs: pip install "psycopg[binary]"')
    if dbname:
        url = re.sub(r"/[^/?]*(\?|$)", f"/{dbname}\\1", url, count=1)
    conn = psycopg.connect(url, autocommit=True)
    # PostgreSQL `infinity` / `-infinity` have no Python date: keep their text (datetimex).
    from psycopg.types.datetime import DateLoader, TimestampLoader, TimestamptzLoader

    def lenient(base):
        class Lenient(base):
            def load(self, data):
                try:
                    return super().load(data)
                except Exception:
                    return bytes(data).decode()
        return Lenient

    for oid, base in (("date", DateLoader), ("timestamp", TimestampLoader), ("timestamptz", TimestamptzLoader)):
        conn.adapters.register_loader(oid, lenient(base))
    return conn


def pg_url(url, dbname):
    return re.sub(r"/[^/?]*(\?|$)", f"/{dbname}\\1", url, count=1)


def pg_val(v, u):
    if v is None:
        return None
    if u == "bool":
        return bool(v)
    if u in ("json", "jsonb") and not isinstance(v, str):
        # SQLite numeric affinity turned a bare JSON number into REAL/INT; 1e400 overflowed to inf
        if isinstance(v, float) and v in (float("inf"), float("-inf")):
            return "1e400" if v > 0 else "-1e400"
        return repr(v) if isinstance(v, float) else str(v)
    if u in ("json", "jsonb") and isinstance(v, str):
        # jsonb cannot hold U+0000 (the cms "json-nul" seed row); replace it for the PG tier only.
        return v.replace("\\u0000", "\\ufffd")
    return v


def pg_load(url, sqlite_path):
    """Copy every table of the SQLite snapshot into the (schema-only) PG database at `url`.
    Values are cast to the PG column type server-side; ids are explicit, sequences are reset after."""
    import psycopg
    src = sqlite3.connect(sqlite_path)
    with pg_conn(url) as pg:
        pg.execute("set session_replication_role = replica")
        pg.execute("set timezone = 'UTC'")
        for (t,) in src.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' and name not like 'schema_%' and name not like 'ar_internal%' order by 1"):
            cols = pg.execute("select column_name, udt_name from information_schema.columns where table_schema='public' and table_name=%s order by ordinal_position", (t,)).fetchall()
            if not cols:
                continue  # schema_* bookkeeping the other engine did not create
            sq = [r[1] for r in src.execute(f'pragma table_info("{t}")')]
            use = [(c, u) for c, u in cols if c in sq]
            sel = ",".join(f'"{c}"' for c, _ in use)
            ph = ",".join(f"%s::{u}" if u not in ("bool", "bytea") else "%s" for _, u in use)
            sql = f'insert into "{t}" ({sel}) overriding system value values ({ph})'
            rows = []
            for r in src.execute(f'select {sel} from "{t}"'):
                rows.append([pg_val(v, u) for v, (_, u) in zip(r, use)])
            if rows:
                try:
                    with pg.transaction(), pg.cursor() as cur:
                        cur.executemany(sql, rows)
                except psycopg.errors.UniqueViolation:
                    # A seed row the SQLite snapshot allows but PG's unique index refuses (e.g. saas
                    # users JOSE/jose: SQLite lower() is ASCII-only, SPEC section 8). Load row by row
                    # and skip those, as the SPEC's "insert the second only on SQLite" resolution says.
                    for r in rows:
                        try:
                            with pg.transaction():
                                pg.execute(sql, r)
                        except psycopg.errors.UniqueViolation as e:
                            print(f"pg_load: skipped {t} row {r[0]!r}: {e.diag.constraint_name}", file=sys.stderr)
            for c, _ in use:
                seq = pg.execute("select pg_get_serial_sequence(%s, %s)", (f'"{t}"', c)).fetchone()[0]
                if seq:
                    pg.execute(f'select setval(%s, greatest((select coalesce(max("{c}"), 0) from "{t}"), 1), (select count(*) > 0 from "{t}"))', (seq,))
        pg.execute("set session_replication_role = origin")


def pg_dump(url, unordered=(), mask=None):
    mask = mask or {}
    res = {}
    with pg_conn(url) as pg:
        tables = [r[0] for r in pg.execute("select table_name from information_schema.tables where table_schema='public' and table_type='BASE TABLE' and table_name not like 'schema_%' and table_name not like 'ar_internal%' order by 1")]
        for t in tables:
            cols = [r[0] for r in pg.execute("select column_name from information_schema.columns where table_schema='public' and table_name=%s order by ordinal_position", (t,))]
            pk = [r[0] for r in pg.execute("select a.attname from pg_index i join pg_attribute a on a.attrelid=i.indrelid and a.attnum = any(i.indkey) where i.indrelid=%s::regclass and i.indisprimary", (f'"{t}"',))] or cols[:1]
            rows = pg.execute(f'select * from "{t}" order by ' + ",".join(f'"{k}"' for k in pk)).fetchall()
            if t in mask:
                rows, idx = _masked(rows, cols, mask[t])
                rows = sorted((tuple(None if i in idx else v for i, v in enumerate(r)) for r in rows), key=repr)
            elif t in unordered:
                if t == "taggings" and "tags" in tables:
                    rows = _by_slug(rows, cols, {i: f"{sid}:{slug}" for i, sid, slug in pg.execute('select id, site_id, slug from "tags"').fetchall()})
                rows = sorted((tuple(x for x, n in zip(r, cols) if n not in pk) for r in rows), key=repr)
            res[t] = SCHEDULE_DEPENDENT.sub("Concurrent #", canon([[x for x in r] for r in rows]))
    return res


def main_pg(a, app_dir, exe, steps, wd):
    global PG_RUN
    PG_RUN = True
    base = os.path.join(wd, "snapshot.db")
    setup(exe, base, a.seed)
    tag = f"cd_{re.sub(r'[^a-z0-9]', '_', a.app.lower())}_{os.getpid()}"
    names = {k: f"{tag}_{k}" for k in ("snap", "loco", "ar")}
    admin = pg_conn(a.pg)
    try:
        admin.execute(f'create database "{names["snap"]}"')
        snap = pg_url(a.pg, names["snap"])
        subprocess.run([exe, "schema", snap], check=True)
        pg_load(snap, base)
        for k in ("loco", "ar"):
            admin.execute(f'create database "{names[k]}" template "{names["snap"]}"')
        lurl, aurl = pg_url(a.pg, names["loco"]), pg_url(a.pg, names["ar"])
        loco, rc1, e1 = lines([exe, "run", lurl, *steps])
        ar, rc2, e2 = lines(["ruby", os.path.join(app_dir, "ruby", "run.rb"), aurl, *steps],
                            env={**{k: v for k, v in os.environ.items() if k != "DATABASE_URL"}, "BUNDLE_GEMFILE": os.environ.get("CORPUS_AR_GEMFILE") or os.path.join(ROOT, "research/orm-eval/activerecord/Gemfile"), "RUBYOPT": "-rbundler/setup"})
        un = [t for (app, st), ts in SCHED_IDS.items() if app == a.app and (not steps or st in steps) for t in ts]
        racy, mask = RACY.get(a.app, (set(), {}))
        mask = mask if racy & set(steps or [s for s in loco]) else {}
        report(a, loco, ar, pg_dump(lurl, un, mask), pg_dump(aurl, un, mask), rc1, rc2, e1, e2, steps)
    finally:
        for n in names.values():
            admin.execute(f'drop database if exists "{n}" with (force)')


# Steps known to differ until a named decision merges. A listed step that differs is printed as XDIFF and does not fail
# the run; once it matches, the run fails (XPASS) so the entry is removed and the step becomes a normal gate.
EXPECTED_DIFF = {("normalizesx", "table:users"): "D1118: HKDF vs PBKDF2 key derivation, the stored ssn ciphertext differs by design; the steps compare the plain values",
                 # XH: a value starting `sqlite: ` applies to the SQLite run only (the PostgreSQL run compares it).
                 ("timestampsx", "table:entries"): "D1943 (accepted, ctx.clock): insert_all/upsert_all stamp with the database clock in Rails (insert_all.rb high_precision_current_timestamp), with the pool's clock in Loco; the dump holds those instants",
                 ("pgtypes", "T10"): "pg: D1881: AR casts inet through IPAddr (host bits masked); the database and loco keep them",
                 ("pgtypes", "table:inet_masks"): "pg: D1881: the table T10 writes",
                 ("schemadumpx", "D01"): "sqlite: Loco dumps a smallint column as small_integer; Rails reads the declared type smallint as integer and loses it",
                 ("jsonx2", "X01"): "D2701: a Loco model's attribute order is its struct's field order (Rails reads the table's column order); declare fields in table order, as `generate model` does"}
EXPECTED_DIFF.update({
    ("shapes", "H06"): "sqlite: a sum past the column's integer range: Rails stores what no integer of that width holds, Loco refuses the update as PostgreSQL does",
    ("marketplace", "M16"): "sqlite: a price past decimal(12,2): Rails stores it, Loco refuses it as PostgreSQL does",
    ("commerce", "40"): "sqlite: a total past decimal(12,2): Rails stores it, Loco refuses it as PostgreSQL does"})
PG_RUN = False


def _exp(app, key):
    why = EXPECTED_DIFF.get((app, key))
    if why and why.startswith("sqlite: "):
        return None if PG_RUN else why[len("sqlite: "):]
    if why and why.startswith("pg: "):
        return why[len("pg: "):] if PG_RUN else None
    return why

# XG/D1838 (encrypt previous-key schemes, commerce decimal read): secrets and EN15 now agree.
EXPECTED_DIFF.update({("callbacksx3", s): "D2207: a CREATE whose around_* does not yield: Rails hands the unsaved in-memory record to after_save (and returns success for around_create); Loco has no record before the INSERT (the Id is assigned by it), so the after halves run and the create ends as a halt" for s in ("X01", "X02", "X03")})

# D1831: values in step OUTPUT that are derived from ids handed out after a racy step. commerce
# 21-23 burn a scheduling-dependent number of order sequence values (D1360), so the order number
# ("#" + 1000 + id) printed by later steps (39, 40) differs under load; the rest of the output is compared.
STEP_SUBS = {"commerce": ({"21", "22", "23"}, [(re.compile(r'"number":"#\d+"'), '"number":"#<seq>"')]),
             # B03: whether Rails' background thread has already answered is a race in Rails.
             "asyncx2": ({"B03"}, [(re.compile(r'"pending_before":\s*(true|false)'), '"pending_before":"<race>"')])}


def _sub_steps(app, steps, outs):
    racy, subs = STEP_SUBS.get(app, (set(), []))
    if not subs or not (racy & set(steps or outs)):
        return outs
    for rx, rep in subs:
        outs = {k: rx.sub(rep, v) if isinstance(v, str) else v for k, v in outs.items()}
    return outs

def report(a, loco, ar, dl, da, rc1, rc2, e1, e2, steps):
    bad = 0
    loco, ar = _sub_steps(a.app, steps, loco), _sub_steps(a.app, steps, ar)
    for s in sorted(set(loco) | set(ar)):
        why = _exp(a.app, s)
        if why:
            if loco.get(s) != ar.get(s):
                print(f"XDIFF {s} (expected until {why})\n  loco: {loco.get(s)}\n  ar:   {ar.get(s)}")
            else:
                bad += 1
                print(f"XPASS {s}: now equal; remove it from EXPECTED_DIFF ({why})")
        elif loco.get(s) != ar.get(s):
            bad += 1
            print(f"DIFF {s}\n  loco: {loco.get(s)}\n  ar:   {ar.get(s)}")
        else:
            print(f"ok   {s}" + (f"  {loco.get(s)}" if os.environ.get("CORPUS_DIFF_SHOW") else ""))
    for t in sorted(set(dl) | set(da)):
        twhy = _exp(a.app, "table:" + t)
        if twhy and dl.get(t) == da.get(t):
            bad += 1
            print(f"XPASS table {t}: now equal; remove it from EXPECTED_DIFF ({twhy})")
        if dl.get(t) != da.get(t):
            bad += 0 if twhy else 1
            print(f"{'XDIFF' if twhy else 'DIFF'} table {t}" + (f" (expected until {twhy})" if twhy else ""))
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


# D976: CONVENTIONS section 1 says every step starts from the seeded snapshot. jobs J37-J44 create or
# consume rows (queue "drain", the anchor:claimed-* executions) that earlier steps also touch, so a
# one-process full run breaks them on both sides alike. A full jobs run therefore does J01-J36 together
# and each later step alone, on its own clone.
ISOLATE = {"jobs": [f"J{n:02d}" for n in range(37, 45)]}


_OWNED = []


def _mkwork(app):
    """A scratch work directory this run owns: removed when `main` returns (a `--workdir` the caller gave is left alone)."""
    d = tempfile.mkdtemp(prefix=f"corpus-{app}-")
    _OWNED.append(d)
    return d


def main():
    try:
        return _main()
    finally:
        for d in _OWNED:
            shutil.rmtree(d, ignore_errors=True)


def _main():
    ap = argparse.ArgumentParser()
    ap.add_argument("app")
    ap.add_argument("--steps", default="")
    ap.add_argument("--workdir", default=None)
    ap.add_argument("--pg", default=None, help="admin postgres:// URL: run the PG tier (D646)")
    ap.add_argument("--unordered", default="", help="comma list of tables compared without their surrogate pk (concurrent steps)")
    ap.add_argument("--seed", type=int, default=None, help="data seed: passed to `setup` as CORPUS_SEED")
    ap.add_argument("--seed-check", type=int, default=None, metavar="N", help="compare the seed-1 snapshot with the seed-N one; runs no steps")
    a = ap.parse_args()
    _CTX.update(app=a.app, dialect="postgres" if a.pg else "sqlite")
    steps = [s for s in a.steps.split(",") if s]
    if a.seed is not None:
        print(f"seed {a.seed}")
    if a.seed_check is not None:
        exe = os.environ.get("CORPUS_BIN") or os.path.join(ROOT, "target", "debug", a.app)
        return seed_check(a, exe, a.workdir or _mkwork(a.app))
    if a.app in ISOLATE and not steps:
        base_wd = a.workdir or _mkwork(a.app)
        rest = [f"J{n:02d}" for n in range(1, 37)]
        total = bad = 0
        for i, grp in enumerate([rest] + [[x] for x in ISOLATE[a.app]]):
            cmd = [sys.executable, os.path.abspath(__file__), a.app, "--steps", ",".join(grp), "--workdir", os.path.join(base_wd, f"g{i}")] + (["--pg", a.pg] if a.pg else []) + (["--seed", str(a.seed)] if a.seed is not None else [])
            r = subprocess.run(cmd, capture_output=True, text=True)
            sys.stdout.write(r.stdout)
            m = re.search(r"^\w+: (\d+) steps, (\d+) differences", r.stdout, re.M)
            total += int(m.group(1)) if m else 0
            bad += int(m.group(2)) if m else 1
            if not m:
                sys.stderr.write(r.stderr[-2000:])
        print(f"{a.app}: {total} steps, {bad} differences")
        return 1 if bad else 0
    wd = a.workdir or _mkwork(a.app)
    base = os.path.join(wd, "snapshot.db")
    app_dir = os.path.join(ROOT, "loco-orm-corpus", "apps", a.app)
    exe = os.environ.get("CORPUS_BIN") or os.path.join(ROOT, "target", "debug", a.app)
    if a.pg:
        return main_pg(a, app_dir, exe, steps, wd)
    setup(exe, base, a.seed)
    loco_db, ar_db = os.path.join(wd, "loco.db"), os.path.join(wd, "ar.db")
    for dst in (loco_db, ar_db):  # backup API: a plain file copy misses a live -wal
        src_c, dst_c = sqlite3.connect(base), sqlite3.connect(dst)
        src_c.backup(dst_c)
        src_c.close()
        dst_c.close()
    loco, rc1, e1 = lines([exe, "run", loco_db, *steps])
    ar, rc2, e2 = lines(["ruby", os.path.join(app_dir, "ruby", "run.rb"), ar_db, *steps],
                        env={**{k: v for k, v in os.environ.items() if k != "DATABASE_URL"}, "BUNDLE_GEMFILE": os.environ.get("CORPUS_AR_GEMFILE") or os.path.join(ROOT, "research/orm-eval/activerecord/Gemfile"), "RUBYOPT": "-rbundler/setup"})
    bad = 0
    for s in sorted(set(loco) | set(ar)):
        why = _exp(a.app, s)
        if why:
            if loco.get(s) != ar.get(s):
                print(f"XDIFF {s} (expected until {why})\n  loco: {loco.get(s)}\n  ar:   {ar.get(s)}")
            else:
                bad += 1
                print(f"XPASS {s}: now equal; remove it from EXPECTED_DIFF ({why})")
        elif loco.get(s) != ar.get(s):
            bad += 1
            print(f"DIFF {s}\n  loco: {loco.get(s)}\n  ar:   {ar.get(s)}")
        else:
            print(f"ok   {s}")
    un = [t for (app, st), ts in SCHED_IDS.items() if app == a.app and (not steps or st in steps) for t in ts]
    un += [t for t in a.unordered.split(",") if t]
    racy, mask = RACY.get(a.app, (set(), {}))
    mask = mask if racy & set(steps or list(loco)) else {}
    dl, da = dump(loco_db, un, mask), dump(ar_db, un, mask)
    for t in sorted(set(dl) | set(da)):
        twhy = _exp(a.app, "table:" + t)
        if twhy and dl.get(t) == da.get(t):
            bad += 1
            print(f"XPASS table {t}: now equal; remove it from EXPECTED_DIFF ({twhy})")
        if dl.get(t) != da.get(t):
            bad += 0 if twhy else 1
            print(f"{'XDIFF' if twhy else 'DIFF'} table {t}" + (f" (expected until {twhy})" if twhy else ""))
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


if __name__ == "__main__":
    sys.exit(main())

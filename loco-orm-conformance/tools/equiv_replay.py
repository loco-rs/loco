#!/usr/bin/env python3
"""Run every declared SQL equivalence on real rows and compare what the two sides return.

An entry of manifest/sql-equivalences.toml (or .d/*.toml) says that the text Rails sent and the
text loco-orm sends are the same query. The harness checks the texts; this script runs them.

  1. Capture (once per dialect, the whole suite; every accepted pair becomes one JSON line):
       ORACLE_EQUIV_DUMP=$D/sqlite.jsonl                 cargo test -p loco-orm-conformance
       ORACLE_EQUIV_DUMP=$D/postgres.jsonl ORM_PG_URL=.. cargo test -p loco-orm-conformance
  2. Replay (needs `psycopg`; creates and drops its own database next to ORM_PG_URL):
       ORM_PG_URL=.. tools/equiv_replay.py $D/sqlite.jsonl $D/postgres.jsonl [--out results.jsonl]

Both sides run on the same rows, each with its own binds: Rails' as the trace recorded them,
loco-orm's as the harness captured them. The stages are Rails' fixtures, then generated rows
(`varied`: every column drawn from the statement's own literals, their case-swapped and off-by-one
neighbours, a small pool and NULL) with the tables' keys kept, then without them, so that
duplicates exist. A write is compared by the rows it leaves in the table.

Verdicts, one per entry and database:
  same          both ran on every stage they could, returned the same rows and values in the same
                order, and at least one stage had rows to compare
  same-type     the same, but a value has another SQL type (`1` against `1.0`)
  differs       some stage gave different rows, values or columns
  rails-error   only loco-orm's text runs
  loco-error    only Rails' text runs
  both-error    neither text runs
  no-rows       both ran, no stage gave a row
  tied          the same rows in another order, where an order was asked
  unplaced      Arel's fragment has no counterpart in loco-orm's statement
  not-captured  no test accepted a pair through the entry
  undeclared    the pair is equal, but only with a stand-in or a changed schema that the entry does not name, or it
                names one that is not needed. `runs_with` of the entry must be the list this script prints
Only `same` and `same-type` prove an entry; any other verdict makes the exit status 1.
"""
import argparse
import base64
import collections
import datetime
import difflib
import functools
import glob
import json
import multiprocessing
import os
import queue
import random
import re
import resource
import sqlite3
import sys
import tomllib
from decimal import Decimal

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOKEN = re.compile(
    r"""\s+|(?P<str>[EeXx]?'(?:[^']|'')*')|(?P<id>"(?:[^"]|"")*")|(?P<ph>\$\d+|\?)"""
    r"""|(?P<num>\d+(?:\.\d+)?)|(?P<word>[A-Za-z_]\w*)|(?P<op>!=|<>|<=|>=|::|\|\||.)""",
    re.S,
)


def toks(sql):
    return [(m.lastgroup, m.group(), m.start(), m.end()) for m in TOKEN.finditer(sql) if m.lastgroup]


def norm(sql):
    """A text up to spacing, letter case of words and placeholder spelling."""
    out = []
    for k, t, _, _ in toks(sql):
        out.append("?" if k == "ph" else t.upper() if k == "word" else "<>" if t == "!=" else t)
    return " ".join(out)


def q(name):
    return '"' + name.replace('"', '""') + '"'


# ---- entries and captures


def entries():
    files = [os.path.join(ROOT, "manifest/sql-equivalences.toml")]
    files += sorted(glob.glob(os.path.join(ROOT, "manifest/sql-equivalences.d/*.toml")))
    for f in files:
        with open(f, "rb") as h:
            for i, e in enumerate(tomllib.load(h).get("equivalent", [])):
                yield {**e, "file": os.path.relpath(f, os.path.join(ROOT, "manifest")), "n": i}


# ---- binds


def rails_bind(v, dialect):
    """Rails' bind as its adapter sends it: text of unknown type on PostgreSQL."""
    if isinstance(v, dict):
        if "__float" in v:
            return float(v["__float"].replace("Infinity", "inf")) if dialect == "sqlite" else v["__float"]
        if ":value" in v:
            v = v[":value"]
        if isinstance(v, dict) and "__binary" in v:
            return base64.b64decode(v["__binary"])
    if v is None or isinstance(v, bytes):
        return v
    if dialect == "sqlite":
        return int(v) if isinstance(v, bool) else v
    if isinstance(v, bool):
        return "t" if v else "f"
    return str(v)


def sqlite_time(t):
    s = t.strftime("%Y-%m-%d %H:%M:%S")
    return s + (f".{t.microsecond:06}" if t.microsecond else "")


def loco_bind(tagged, dialect):
    """loco-orm's bind as its driver sends it (loco-orm/src/driver/{sqlite,postgres}.rs)."""
    kind, v = tagged
    if v is None:
        return None
    if kind == "bytes":
        return bytes(v)
    if dialect == "sqlite":
        if kind == "bool":
            return int(v)
        if kind in ("timestamp", "datetime"):
            t = datetime.datetime.fromisoformat(v)
            return sqlite_time(t.astimezone(datetime.UTC) if t.tzinfo else t)
        if kind == "time":
            return "2000-01-01 " + v
        if kind == "decimal":
            d = Decimal(v)
            return int(d) if d == d.to_integral_value() else float(d)
        return json.dumps(v) if kind == "json" else v
    from psycopg.types.json import Jsonb
    from psycopg.types.numeric import Float4, Float8, Int2, Int4, Int8

    if kind == "text":
        return v if v.endswith(" ") else PgText(v)
    if kind == "array":
        return [loco_bind(x, dialect) for x in v]
    conv = {
        "i16": Int2, "i32": Int4, "i64": Int8, "f32": Float4, "f64": Float8, "decimal": Decimal, "json": Jsonb,
        "timestamp": datetime.datetime.fromisoformat, "datetime": datetime.datetime.fromisoformat,
        "date": datetime.date.fromisoformat, "time": datetime.time.fromisoformat,
    }
    if kind == "uuid":
        import uuid

        return uuid.UUID(v)
    return conv[kind](v) if kind in conv else v


class PgText(str):
    """A string sent as `text`, as sqlx does, not as an untyped literal."""


# ---- databases

@functools.cache
def fixture_docs():
    out = []
    for f in sorted(glob.glob(os.path.join(ROOT, "oracle/fixtures/*.json"))):
        if not os.path.basename(f).startswith(("_", "other_")):
            with open(f) as h:
                out.append(json.load(h))
    return out


class Db:
    def __init__(self, dialect, arel):
        self.dialect, self.arel = dialect, arel
        self.schema_file = os.path.join(ROOT, "src/arel_schema.sql" if arel else f"oracle/schema/{dialect}.sql")

    def fixtures(self, tables):
        for doc in fixture_docs():
            for t in doc.get("tables", []):
                name = t["table"] if isinstance(t["table"], str) else t["table"].get(self.dialect) or next(iter(t["table"].values()))
                if name in tables:
                    types = {c["name"]: c["sql_type"] for c in t["columns"]}
                    for r in t["rows"]:
                        yield name, {k: self.stored(v, types.get(k, "")) for k, v in r.items()}

    def stored(self, v, ty):
        if isinstance(v, dict) and "__binary" in v:
            return base64.b64decode(v["__binary"])
        if isinstance(v, str) and ty.startswith(("datetime", "timestamp", "time")):
            v = v.replace("T", " ").rstrip("Z")
            return v.split(" ")[1] if ty.startswith("time") and not ty.startswith("timestamp") and self.dialect == "postgres" else v
        if isinstance(v, (dict, list)):
            return json.dumps(v)
        if self.dialect == "sqlite":
            return int(v) if isinstance(v, bool) else v
        if v is None:
            return None
        return bool(v) if ty.startswith("bool") else str(v)

    def insert(self, table, row):
        self.run(f"INSERT INTO {q(table)} ({','.join(map(q, row))}) VALUES ({','.join('?' * len(row))})", list(row.values()))


class Sqlite(Db):
    def __init__(self, arel, _url):
        super().__init__("sqlite", arel)
        self.c = sqlite3.connect(":memory:", isolation_level=None)
        # loco-orm and Rails (`strict: true`) both refuse a double-quoted string.
        for op in (sqlite3.SQLITE_DBCONFIG_DQS_DML, sqlite3.SQLITE_DBCONFIG_DQS_DDL):
            self.c.setconfig(op, False)
        with open(self.schema_file) as h:
            self.c.executescript(h.read())
        self.c.execute("PRAGMA foreign_keys = OFF")
        # The functions Arel's tests name without a database behind them.
        for name in ("omg", "generate_series"):
            self.c.create_function(name, -1, lambda *a: f"{len(a)}:{a!r}", deterministic=True)
        self.tables = {r[0] for r in self.c.execute("SELECT name FROM sqlite_master WHERE type IN ('table','view')")}

    def begin(self):
        self.c.execute("BEGIN")

    def rollback(self):
        if self.c.in_transaction:
            self.c.execute("ROLLBACK")

    def run(self, sql, binds=()):
        steps = [0]

        def tick():
            steps[0] += 1
            return steps[0] > 3000

        self.c.set_progress_handler(tick, 100_000)
        try:
            cur = self.c.execute(re.sub(r"\$(\d+)", r"?\1", sql), binds)
            return [d[0] for d in cur.description or []], cur.fetchall()
        finally:
            self.c.set_progress_handler(None, 0)

    def attempt(self, sql, binds, after=None):
        self.c.execute("SAVEPOINT attempt")
        try:
            out = self.run(sql, binds)
            return (after() if after else out), None
        except (sqlite3.Error, ValueError, OverflowError) as e:
            return None, f"{type(e).__name__}: {e}"
        finally:
            self.c.execute("ROLLBACK TO attempt")

    def columns(self, table):
        return [
            {"name": r[1], "type": r[2].lower(), "null": not r[3] and not r[5], "pk": r[5] > 0, "default": r[4] is not None}
            for r in self.c.execute(f"PRAGMA table_xinfo({q(table)})")
            if r[6] == 0
        ]

    def drop_keys(self, tables):
        for t in tables:
            row = self.c.execute("SELECT sql FROM sqlite_master WHERE name = ? AND type = 'table'", (t,)).fetchone()
            if not row:
                continue
            ddl = re.sub(r"\s+PRIMARY KEY(\s+AUTOINCREMENT)?(?!\s*\()", "", row[0], flags=re.I)
            ddl = re.sub(r",\s*PRIMARY KEY\s*\([^)]*\)", "", ddl, flags=re.I)
            idx = [r[0] for r in self.c.execute("SELECT sql FROM sqlite_master WHERE tbl_name = ? AND type = 'index' AND sql NOT LIKE '%UNIQUE%'", (t,))]
            self.c.execute(f"DROP TABLE {q(t)}")
            self.c.execute(ddl)
            for i in idx:
                self.c.execute(i)

    def add_column(self, table, name):
        self.c.execute(f"ALTER TABLE {q(table)} ADD COLUMN {q(name)} BIGINT")

    def reset_sequences(self, tables):
        pass

    def close(self):
        self.c.close()


class Postgres(Db):
    def __init__(self, arel, url):
        super().__init__("postgres", arel)
        import psycopg

        self.pg = psycopg
        self.root, self.name = url.split("?")[0].rsplit("/", 1)[0], f"orm_equiv_{os.getpid()}_{int(arel)}"
        self.admin(f"DROP DATABASE IF EXISTS {self.name}", f"CREATE DATABASE {self.name}")
        self.c = psycopg.connect(f"{self.root}/{self.name}", autocommit=True, cursor_factory=psycopg.RawCursor)
        from psycopg.types.string import StrDumper

        class TextDumper(StrDumper):
            oid = 25

        self.c.adapters.register_dumper(PgText, TextDumper)
        with open(self.schema_file) as h:
            import subprocess

            r = subprocess.run(["psql", "-q", "-v", "ON_ERROR_STOP=0", f"{self.root}/{self.name}"], input=h.read(), text=True, capture_output=True)
            bad = [l for l in r.stderr.splitlines() if "ERROR" in l]
            if bad:
                print(f"schema {os.path.basename(self.schema_file)}: {len(bad)} statement(s) refused, e.g. {bad[0]}", file=sys.stderr)
        for s in ("session_replication_role = replica", "lock_timeout = '3s'", "statement_timeout = '20s'", "timezone = 'UTC'", "client_min_messages = error"):
            self.c.execute("SET " + s)
        # The function Arel's tests name without a database behind them.
        self.c.execute("CREATE FUNCTION omg(VARIADIC numeric[]) RETURNS numeric LANGUAGE sql AS 'SELECT sum(x) FROM unnest($1) x'")
        self.tables = {r[0] for r in self.c.execute("SELECT relname FROM pg_class WHERE relkind IN ('r','v','m','p') AND relnamespace = 'public'::regnamespace").fetchall()}

    def admin(self, *stmts):
        with self.pg.connect(f"{self.root}/postgres", autocommit=True) as c:
            for s in stmts:
                c.execute(s)

    def begin(self):
        self.c.execute("BEGIN")

    def rollback(self):
        self.c.execute("ROLLBACK")

    def run(self, sql, binds=()):
        if "$1" not in sql:
            n = 0
            out, last = [], 0
            for k, t, a, b in toks(sql):
                if k == "ph":
                    n += 1
                    out.append(sql[last:a] + f"${n}")
                    last = b
            sql = "".join(out) + sql[last:]
        cur = self.c.cursor()
        cur.execute(sql, list(binds))
        if cur.description is None:
            return [], []
        return [d.name for d in cur.description], cur.fetchall()

    def attempt(self, sql, binds, after=None):
        self.c.execute("SAVEPOINT attempt")
        try:
            out = self.run(sql, binds)
            return (after() if after else out), None
        except (self.pg.Error, ValueError, OverflowError) as e:
            return None, f"{type(e).__name__}: {str(e).splitlines()[0]}"
        finally:
            self.c.execute("ROLLBACK TO attempt")

    def columns(self, table):
        pk = {r[0] for r in self.c.execute("SELECT a.attname FROM pg_index i JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey) WHERE i.indisprimary AND i.indrelid = to_regclass($1)", (q(table),)).fetchall()}
        rows = self.c.execute(
            "SELECT column_name, format_type(a.atttypid, a.atttypmod), is_nullable, column_default FROM information_schema.columns c "
            "JOIN pg_attribute a ON a.attrelid = to_regclass($2) AND a.attname = c.column_name "
            "WHERE table_schema = current_schema() AND table_name = $1 AND is_generated = 'NEVER' ORDER BY ordinal_position",
            (table, q(table)),
        ).fetchall()
        return [{"name": r[0], "type": r[1], "null": r[2] == "YES", "pk": r[0] in pk, "default": r[3] is not None} for r in rows]

    def drop_keys(self, tables):
        for t in tables:
            for (n,) in self.c.execute("SELECT conname FROM pg_constraint WHERE conrelid = to_regclass($1) AND contype IN ('p','u')", (q(t),)).fetchall():
                self.c.execute(f"ALTER TABLE {q(t)} DROP CONSTRAINT {q(n)} CASCADE")
            for (n,) in self.c.execute("SELECT c.relname FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid WHERE i.indisunique AND i.indrelid = to_regclass($1)", (q(t),)).fetchall():
                self.c.execute(f"DROP INDEX {q(n)}")

    def add_column(self, table, name):
        self.c.execute(f"ALTER TABLE {q(table)} ADD COLUMN {q(name)} BIGINT")

    def reset_sequences(self, tables):
        if self.c.execute("SELECT to_regclass('equiv_ids')").fetchone()[0]:
            self.c.execute("ALTER SEQUENCE equiv_ids RESTART")
        for t in tables:
            for c in self.columns(t):
                seq = self.c.execute("SELECT pg_get_serial_sequence($1, $2)", (q(t), c["name"])).fetchone()[0] if c["pk"] else None
                if seq:
                    self.c.execute(f"SELECT setval('{seq}', 900000, false)")

    def close(self):
        self.c.close()
        self.admin(f"DROP DATABASE IF EXISTS {self.name} WITH (FORCE)")


# ---- generated rows


def literals(pair):
    """The values the pair mentions, by kind, and by the column they are compared with."""
    every, by_col = {"int": set(), "num": set(), "str": set()}, collections.defaultdict(list)

    def add(v, col):
        if v is None or isinstance(v, (bytes, list, dict)):
            return
        if isinstance(v, bool):
            v = int(v)
        kind = "int" if isinstance(v, int) else "num" if isinstance(v, (float, Decimal)) else "str"
        if kind == "int" and abs(v) > 2**63:
            return
        every[kind].add(v)
        if col:
            by_col[col].append(v)

    for sql, binds in ((pair["rails"], pair["rails_binds"] or []), (pair["loco"], [b[1] for b in pair["loco_binds"]])):
        n, col, since = 0, None, 0
        for k, t, _, _ in toks(sql):
            since += 1
            if k == "id":
                col, since = t[1:-1], 0
            elif k == "ph":
                i = int(t[1:]) - 1 if t[0] == "$" else n
                n += 1
                if i < len(binds):
                    add(binds[i], col if since < 40 else None)
            elif k == "num":
                add(int(t) if t.isdigit() else Decimal(t), col)
            elif k == "str":
                add(t[t.index("'") + 1 : -1].replace("''", "'"), col)
    return every, by_col


WORDS = ["a", "A", "b", "Bob", "bob", "", "x y", "zed"]
DATES = ["2003-07-16", "2004-04-15", "2004-07-15"]


def value(rng, col, every, by_col, dialect, dense=False):
    ty = col["type"]
    if col["null"] and rng.random() < 0.15:
        return None
    if re.search(r"\[\]|array", ty):
        items = sorted(x for x in every["str"] if not x.startswith("{"))
        for lit in every["str"]:
            if lit.startswith("{"):
                items += [w.strip('"') for w in lit.strip("{}").split(",") if w]
        if re.search(r"char|text", ty):
            pick = rng.sample(sorted(set(items + ["a", "b"])), k=min(2, len(set(items + ["a", "b"]))))
            return "{" + ",".join('"' + w.replace('"', "") + '"' for w in pick) + "}"
        return None if col["null"] else "{}"
    mine = by_col.get(col["name"], [])
    ints = [v for v in mine if isinstance(v, int)]
    strs = [v for v in mine if isinstance(v, str)]
    near = rng.random() < 0.6
    if re.search(r"^(big|small|tiny|medium)?(int|integer|serial)", ty):
        top = 32767 if ty.startswith("small") else 2**31 - 1 if ty.startswith("int") and dialect == "postgres" else 2**62
        pool = [v + d for v in (ints if near and ints else list(every["int"])) for d in (0, 0, 0, 1)] or [1]
        pool += [int(s) for s in strs if s.lstrip("-").isdigit()]
        pool = [v for v in pool if abs(v) <= top] or [1]
        if dense:
            return rng.choice(ints) if ints and rng.random() < 0.5 else rng.randint(1, 3)
        return rng.choice(pool) if rng.random() < 0.6 else rng.randint(-1, 8)
    if re.search(r"^(decimal|numeric|float|double|real|money)", ty):
        pool = [v for v in mine if not isinstance(v, str)] + [1, 2, Decimal("2.5"), 50, 53]
        m = re.search(r"\((\d+)(?:,\s*(\d+))?\)", ty)
        top = 10 ** (int(m.group(1)) - int(m.group(2) or 0)) if m else 10_000_000
        pool += [v + d for v in pool for d in (-1, 1)]
        v = rng.choice(pool)
        v = v if abs(v) < top else 7
        return float(v) if dialect == "sqlite" and not isinstance(v, int) else v if dialect == "sqlite" else str(v)
    if ty.startswith("bool"):
        v = rng.random() < 0.5
        return int(v) if dialect == "sqlite" else v
    stamps = [s.replace("T", " ") for s in strs + sorted(every["str"]) if re.match(r"\d{4}-\d\d-\d\d", s)]
    if re.match(r"date$", ty):
        return rng.choice([s[:10] for s in stamps] + DATES)
    if re.match(r"(datetime|timestamp)", ty):
        v = rng.choice(stamps + [d + " 14:28:00" for d in DATES])
        return v if len(v) > 10 else v + " 00:00:00"
    if re.match(r"time", ty):
        return ("2000-01-01 " if dialect == "sqlite" else "") + rng.choice(["11:25:00", "15:30:00"])
    if re.search(r"char|text|^string|citext|^$", ty):
        lits = strs if near and strs else sorted(every["str"])
        # Also what a LIKE pattern matches, with its escape character read, and two literals in one.
        plain = [re.sub(r"[\\\\!](?=[%_])", "", s.strip("%")) for s in lits]
        pool = lits * 3 + [s.swapcase() for s in lits] + plain * 2 + [re.sub(r"[\\\\!](?=[%_])", "", s) for s in lits] + [a + b for a in plain[:3] for b in plain[:3]] + WORDS * (not dense)
        v = rng.choice(pool or WORDS)
        m = re.search(r"\((\d+)\)", ty)
        return v[: int(m.group(1))] if m else v
    if re.search(r"json", ty):
        return rng.choice([s for s in every["str"] if s.startswith(("{", "["))] + ['{"a": 1}', "{}"])
    if re.search(r"blob|bytea|binary", ty):
        return rng.choice([b"a", b"b"])
    if ty == "uuid":
        u = [s for s in every["str"] if re.fullmatch(r"[0-9a-f-]{36}", s)]
        return rng.choice(u + ["a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11", "b0eebc99-9c0b-4ef8-bb6d-6bb9bd380a12"])
    return None


def vary(db, pair, tables, seed, keyless, per_table, dense=False):
    """Fill `tables`; a row the schema refuses is dropped."""
    rng = random.Random(seed)
    every, by_col = literals(pair)
    for t in tables:
        cols = db.columns(t)
        pks = [c for c in cols if c["pk"]]
        ids = sorted({v for v in every["int"] if -(2**31) < v < 2**31} | set(range(-1, per_table + 1)))
        rng.shuffle(ids)
        if dense:
            ids = sorted(ids, key=lambda v: not 0 < v < 4)
        elif seed % 2:
            ids = [v + 5 for v in ids]
        rows = []
        for i in range(per_table):
            r = {c["name"]: value(rng, c, every, by_col, db.dialect, dense) for c in cols}
            if not keyless and len(pks) == 1 and re.search("int|serial", pks[0]["type"]):
                r[pks[0]["name"]] = ids[i]
            rows.append(r)
        if keyless:
            rows += [dict(r) for r in rows[: per_table // 3]]
        for r in rows:
            for _ in range(2):
                db.run("SAVEPOINT ins")
                try:
                    db.insert(t, r)
                    db.run("RELEASE SAVEPOINT ins")
                    break
                except Exception as e:  # noqa: BLE001 - any refusal of a generated row
                    db.run("ROLLBACK TO SAVEPOINT ins")
                    # A column whose type the generator does not know: leave it to its default.
                    r = {k: v for k, v in r.items() if v is not None}


OPENS = {"SELECT", "DISTINCT", "WHERE", "ON", "HAVING", "BY", "FROM", "JOIN", "WITH", "RECURSIVE", "AND", "OR", ",", "(", "VALUES", "SET"}
CLOSES = {"FROM", "WHERE", "GROUP", "HAVING", "ORDER", "LIMIT", "OFFSET", "UNION", "INNER", "LEFT", "RIGHT", "FULL", "CROSS", "JOIN", "ON", "AND", "OR", "AS", "SELECT", ",", ")", "ASC", "DESC"}


def nearest(lt, canon, want, fragment):
    """The whole term of a clause (a select item, a condition, an order term, a source, ..) that
    is most like `want`; None when none is like it."""
    word = [t.upper() if k in ("word", "op") else "" for k, t, _, _ in lt]
    clauses = {"SELECT", "FROM", "WHERE", "GROUP", "HAVING", "ORDER", "LIMIT", "OFFSET", "UNION", "JOIN", "ON"}
    own, depth = set(), 0
    for _, t, _, _ in fragment:
        depth += {"(": 1, ")": -1}.get(t, 0)
        if depth == 0:
            own.add(t.upper())
    ends = fragment[-1][1].upper()
    star = len(fragment) == 3 and ends == "*"
    best = (0.3, 0, None)
    for i in range(len(lt)):
        if i and word[i - 1] not in OPENS:
            continue
        if i > 1 and word[i - 1] == "(" and word[i - 2] and word[i - 2] not in OPENS | {"IN", "EXISTS", "AS", "NOT", "LATERAL", "UNION", "ALL"}:
            continue  # the arguments of a function
        depth = 0
        for j in range(i, len(lt)):
            depth += {"(": 1, ")": -1}.get(word[j], 0)
            if depth < 0 or depth == 0 and word[j] in clauses - own:
                break
            if star and word[i - 1] == "SELECT" and j + 1 < len(lt) and depth == 0 and word[j + 1] == "FROM":
                return i, j
            if depth == 0 and (j + 1 == len(lt) or word[j + 1] in CLOSES):
                if ends in ("ASC", "DESC") and word[j] != ends:
                    continue
                r = difflib.SequenceMatcher(None, canon(i, j), want, autojunk=False).ratio()
                best = max(best, (r, i - j, (i, j)), key=lambda b: b[:2])
    return best[2]


# ---- placing what Rails recorded without a statement around it


def splice(pair):
    """Arel records a node on its own (`"users"."id" = 1`). Put Rails' text where loco-orm's
    statement has the same node. Returns the statement and the binds before the node, or None."""
    rails = pair["rails"].strip()
    lt = toks(pair["loco"])
    binds = [b[1] for b in pair["loco_binds"]]

    def canon(ts, first):
        out, n = [], first
        for i, (k, t, _, _) in enumerate(ts):
            if t in "()" or (k == "word" and t.upper() in ("AS", "ASC")):
                continue
            if k == "ph":
                v = binds[n] if n < len(binds) and first >= 0 else None
                n += 1
                if isinstance(v, bool):
                    out.append("B" + str(v))
                elif v is None and first >= 0:
                    out.append("NULL")
                else:
                    out.append("V" + str(v))
            elif k in ("num", "str"):
                s = t[t.index("'") + 1 : -1].replace("''", "'") if k == "str" else t
                out.append("V" + s)
            elif t == "<>" or t == "!=":
                out.append("<>")
            else:
                out.append(t.upper() if k == "word" else t)
        return out

    want = canon(toks(rails), -1)
    bare = [w for i, w in enumerate(want)]

    def same(got):
        if len(got) == len(bare) and all(a == b or a[:1] == "B" and b in ("V1", "V0", "Vt", "Vf", "TRUE", "FALSE") for a, b in zip(got, bare)):
            return True
        # An unqualified column: drop loco-orm's `"table".` prefixes that Rails does not write.
        slim, i = [], 0
        while i < len(got):
            if got[i].startswith('"') and i + 2 < len(got) and got[i + 1] == "." and not (len(slim) < len(bare) and bare[len(slim)] == got[i]):
                i += 2
            slim.append(got[i])
            i += 1
        return slim == bare

    best = None
    for i in range(len(lt)):
        depth, first = 0, sum(1 for t in lt[:i] if t[0] == "ph")
        for j in range(i, len(lt)):
            depth += {"(": 1, ")": -1}.get(lt[j][1], 0)
            if depth < 0:
                break
            if depth == 0 and (best is None or j - i < best[1] - best[0]) and same(canon(lt[i : j + 1], first)):
                best = (i, j)
    if not best:
        best = nearest(lt, lambda i, j: canon(lt[i : j + 1], sum(1 for t in lt[:i] if t[0] == "ph")), bare, toks(rails))
    if not best:
        return None
    i, j = best
    name = lambda t: t.strip('"').lower()
    if j + 2 < len(lt) and lt[j + 1][1].upper() == "AS" and name(lt[j + 2][1]) == name(toks(rails)[-1][1]):
        j += 2  # Rails' text carries the alias
    n = sum(1 for t in lt[i : j + 1] if t[0] == "ph")
    before = sum(1 for t in lt[:i] if t[0] == "ph")
    k = sum(1 for t in toks(rails) if t[0] == "ph")
    keep = pair["loco_binds"]
    # Rails' own placeholders: loco-orm's bind for the value at the same place.
    at = [t[0] == "ph" for t in toks(rails) if t[0] in ("ph", "num", "str")]
    own = [b for b, ph in zip(keep[before : before + n], at) if ph] if len(at) == n else keep[before : before + n]
    kept = keep[:before] + (own if k else []) + keep[before + n :]
    text = pair["loco"][: lt[i][2]] + rails + pair["loco"][lt[j][3] :]
    if k != n and "$" in text:  # renumber
        c = iter(range(1, 999))
        text = re.sub(r"\$\d+", lambda _: f"${next(c)}", text)
    return text, kept


def bare_conjuncts(ts):
    """The tokens without the parentheses that only group conditions joined by AND."""
    i = 1
    while i < len(ts):
        if ts[i][1] == "(" and ts[i - 1][1].upper() in ("WHERE", "AND") or ts[i][1] == "(" and ts[i - 1][1] == "(":
            depth, words = 0, set()
            for j in range(i, len(ts)):
                depth += {"(": 1, ")": -1}.get(ts[j][1], 0)
                if depth == 1:
                    words.add(ts[j][1].upper())
                if depth == 0:
                    break
            after = ts[j + 1][1].upper() if j + 1 < len(ts) else ""
            if after in ("", "AND", "GROUP", "ORDER", "LIMIT", ")") and not words & {"SELECT", "OR", ","}:
                ts = ts[:i] + ts[i + 1 : j] + ts[j + 1 :]
                continue
        i += 1
    return ts


def by_condition(sql, binds):
    """`SELECT .. FROM t WHERE a AND b` as `SELECT (a), (b) FROM t`: what each condition says of every
    row, for a statement no generated row satisfies as a whole. None for any other shape."""
    ts, n, out = toks(sql), 0, []
    for k, t, a, b in ts:  # numbered placeholders keep their value when the text moves
        if k == "ph" and t == "?":
            n += 1
            t = f"${n}"
        out.append((k, t, a, b))
    out = bare_conjuncts(out)
    depth, at, ands, between = 0, {}, [], False
    for i, (k, t, _, _) in enumerate(out):
        depth += {"(": 1, ")": -1}.get(t, 0)
        w = t.upper() if k == "word" else ""
        if depth or not w:
            continue
        if w in ("UNION", "INTERSECT", "EXCEPT", "HAVING", "WITH", "OR"):
            return None
        between |= w == "BETWEEN"
        if w == "AND" and between:
            between = False
        elif w == "AND" and "WHERE" in at and not {"GROUP", "ORDER", "LIMIT", "OFFSET"} & at.keys():
            ands.append(i)
        at.setdefault(w, i)
    if "FROM" not in at or "WHERE" not in at:
        return None
    end = min([at[w] for w in ("GROUP", "ORDER", "LIMIT", "OFFSET", "FOR") if at.get(w, 0) > at["WHERE"]] + [len(out)])
    text = lambda a, b: " ".join(t for _, t, _, _ in out[a:b])
    cuts = [at["WHERE"], *ands, end]
    terms = [f"({text(a + 1, b)})" for a, b in zip(cuts, cuts[1:])]
    used, order = f"SELECT {', '.join(terms)} {text(at['FROM'], at['WHERE'])}", []
    for m in re.findall(r"\$(\d+)", used):
        if m not in order:
            order.append(m)
    used = re.sub(r"\$(\d+)", lambda m: f"${order.index(m.group(1)) + 1}", used)
    return used, [binds[int(m) - 1] for m in order]


# ---- comparing


def keyed(rows):
    return [tuple((type(v).__name__, repr(bytes(v) if isinstance(v, memoryview) else v)) for v in r) for r in rows]


def loose(rows):
    def one(v):
        if isinstance(v, bool) or v is None:
            return repr(v)
        if isinstance(v, (int, float, Decimal)):
            d = Decimal(repr(v)) if isinstance(v, float) else Decimal(v)
            return "n" + (str(d) if not d.is_finite() else f"{d:.12e}")
        return repr(bytes(v) if isinstance(v, memoryview) else v)

    return [tuple(map(one, r)) for r in rows]


def compare(a, b, ordered):
    (ac, ar), (bc, br) = a, b
    if len(ac) != len(bc):
        return "differs", f"{len(ac)} columns against {len(bc)}"
    ka, kb = keyed(ar), keyed(br)
    note = "" if ac == bc else f"labels {[x for x, y in zip(ac, bc) if x != y][:4]} / {[y for x, y in zip(ac, bc) if x != y][:4]}"
    if ka == kb:
        return "same", note
    la, lb = loose(ar), loose(br)
    if la == lb:
        return "same-type", next((f"{x[0]} against {y[0]}" for p, r in zip(ka, kb) for x, y in zip(p, r) if x != y), "")
    if not ordered and collections.Counter(ka) == collections.Counter(kb):
        return "same", (note + " other order, none asked").strip()
    if sorted(la) == sorted(lb):
        return "tied", "the same rows in another order"
    diff = next(((x, y) for x, y in zip(la, lb) if x != y), None)
    return "differs", f"{len(ar)} rows against {len(br)}; {str(diff)[:300]}"


def telling(rows, count=False):
    """Rows that could show a difference: not only NULLs and zero counts. For a statement with no
    columns, or one that shows each condition of every row, the rows themselves count."""
    return bool(rows) if count else any(any(v is not None and v != 0 for v in r) for r in rows)


# What no database runs, or the arel test schema lacks, on both sides alike: (database or None, test,
# pattern, replacement, why). The same replacement is made in both texts and binds stay as they are.
STAND_INS = [
    ("sqlite", r"^arel__", r"\bSELECT\s+FROM\b", "SELECT * FROM", "a select with no list is a syntax error on SQLite"),
    (None, r"^arel__.*having", r"\bHAVING\b", 'GROUP BY "users"."id", foo HAVING', "HAVING on a column needs a GROUP BY"),
    (None, r"^arel__.*(built_in_functions|named_functions|with_lists)", r"(?<=[(, ])\*(?=[,)])", "7", "no function but COUNT takes a star"),
    ("postgres", r"^arel__", r"\bGENERATE_SERIES\b", "POWER", "a series from 4 to 2 is empty"),
    (None, r"on_converts_to_sqlliterals", r"\bomg\b", '"users"."id" = "users_2"."id"', "raw SQL used as a condition"),
    ("postgres", r"on_converts_to_sqlliterals", r"\b123\b", "TRUE", "PostgreSQL has no numbers as conditions"),
    ("postgres", r"test_coalesce", r'"active"', '"age"', "COALESCE of a boolean and a number"),
    (None, r"from_should_support_any_ast", r"\blol\b", "name", "the derived table has no column lol"),
    ("sqlite", r"test_insert_works_with", r"\bDEFAULT\b", "NULL", "SQLite has no DEFAULT in VALUES"),
    ("sqlite", r"lateral", r"\bLATERAL\b", "", "SQLite has no LATERAL"),
    ("sqlite", r"lateral", r"\bILIKE\b", "LIKE", "SQLite has no ILIKE"),
]
# (database or None, test, statements, why): changes to the schema both sides then run on. An UPDATE
# runs once the rows are there.
SCHEMA = [
    ("postgres", r"^arel__.*(time|inserts_time)", ["ALTER TABLE users ALTER COLUMN created_at TYPE TIMESTAMP"], "the arel schema has a DATE where the test compares times"),
    ("sqlite", r"^arel__.*visit_datetime", ["UPDATE users SET created_at = created_at || ' 17:01:52'"], "the arel schema has a DATE where the test compares times"),
    ("postgres", r"^arel__.*_encloses_select", ["ALTER TABLE users ALTER COLUMN name TYPE BIGINT USING NULL"], "the test compares name with a number"),
    ("postgres", r"^arel__.*having_converts", ["ALTER TABLE users ADD COLUMN omg BOOLEAN", "ALTER TABLE users ADD COLUMN foo BOOLEAN"], "raw SQL used as a condition"),
    (None, r"^arel__.*test_having_adds", ["ALTER TABLE users ADD COLUMN foo BIGINT"], "the GROUP BY of the stand-in needs a column foo"),
    ("postgres", r"^arel__visitors__postgres__test_nodes_infix", ["ALTER TABLE products ADD COLUMN IF NOT EXISTS tags TEXT[]"], "the arel schema has no array"),
    ("postgres", r"test_association_enum_works_properly_with_nested_join", ["ALTER TABLE subscriptions ALTER COLUMN subscriber_id TYPE BIGINT USING NULL"], "the join compares a string with a number"),
    ("sqlite", r"test_association_enum_works_properly_with_nested_join", ["UPDATE subscriptions SET subscriber_id = (SELECT id FROM books LIMIT 1)"], "the join compares a string with a number"),
]


def stand_in(sql, pair, dialect, used):
    for d, test, pattern, new, why in STAND_INS:
        if d in (None, dialect) and re.search(test, pair["test"]):
            sql, n = re.subn(pattern, new, sql, flags=re.I)
            if n and why not in used:
                used.append(why)
    return sql


def tables_of(sql, db):
    names = {t[1:-1] if k == "id" else t for k, t, _, _ in toks(sql) if k in ("id", "word")}
    return sorted(names & db.tables)


def missing_name(db, error):
    """The table or (table, column) an arel statement names and the schema lacks."""
    m = re.search({"sqlite": r"no such table: (\w+)", "postgres": r'relation "(\w+)" does not exist'}[db.dialect], error)
    if m:
        return m.group(1), None
    m = re.search({"sqlite": r'no such column: (?:"?(\w+)"?\.)?"?(\w+)', "postgres": r'column "?(?:(\w+)\.)?(\w+)"? does not exist'}[db.dialect], error)
    return m.groups() if m else None


def replay(db, pair):
    """The verdict of one captured pair on its database."""
    rails, rb = pair["rails"], pair["rails_binds"]
    loco, lb = pair["loco"], [loco_bind(b, db.dialect) for b in pair["loco_binds"]]
    if pair["fragment"]:
        placed = splice(pair)
        if not placed:
            return "unplaced", "Rails' fragment not found in loco-orm's statement", {}
        rails, kept = placed
        rb = [loco_bind(b, db.dialect) for b in kept]
    else:
        n = sum(1 for t in toks(rails) if t[0] == "ph")
        rb = [rails_bind(v, db.dialect) for v in rb] if rb is not None and len(rb) == n else lb if n == len(lb) else []
        if pair["arel"] and rails.lstrip().startswith("(") and closes_at_end(rails):
            # Arel wraps a set operation in parentheses so it can stand in a FROM: run both there.
            rails, loco = f"SELECT * FROM {rails.strip()} AS equiv", f"SELECT * FROM ({loco}) AS equiv"
    why = []
    rails, loco = (stand_in(t, pair, db.dialect, why) for t in (rails, loco))
    run = Replay(db, pair, (rails, rb), (loco, lb))
    if why:
        run.detail["stand_ins"] = why
    altered = any(d in (None, db.dialect) and re.search(t, pair["test"]) for d, t, _, _ in SCHEMA)
    stages = [("fixtures", None, False)] if not pair["arel"] and not altered else []
    stages += [("varied", s, False) for s in range(4)]
    if not run.write:
        stages += [("keyless", s, True) for s in range(4)]
    for stage in stages:
        run.stage(*stage)
    if run.verdict()[0] == "no-rows" and not run.write:
        # A deep join or a narrow condition: few distinct values, until rows appear.
        for s in range(100, 140):
            run.stage("dense", s, s % 2 == 1)
            if run.rows and s > 103:
                break
    if run.verdict()[0] == "no-rows" and not run.write:
        a, b = by_condition(rails, rb), by_condition(loco, lb)
        if a and b:
            per_row = Replay(db, pair, a, b, any_order=True)
            for s in range(24):
                per_row.stage("varied", s, False)
                per_row.stage("dense", s, True)
                if s > 2 and per_row.rows:
                    break
            if per_row.verdict()[0] != "both-error":
                per_row.detail.update(run.detail, by_condition=True)
                return *per_row.verdict(), per_row.summary()
    return *run.verdict(), run.summary()


class Replay:
    """Two statements run on the same rows, stage after stage."""

    ORDER = ["differs", "rails-error", "loco-error", "tied", "same-type", "same"]

    def __init__(self, db, pair, rails, loco, any_order=False):
        self.db, self.pair, self.rails, self.loco, self.any_order = db, pair, rails, loco, any_order
        text = loco[0]
        self.tables = tables_of(text + " " + rails[0], db)
        self.verb = next((t.upper() for k, t, _, _ in toks(rails[0]) if k == "word"), "")
        top, depth = [], 0
        for _, t, _, _ in toks(text):
            depth += {"(": 1, ")": -1}.get(t, 0)
            if depth == 0:
                top.append(t.upper())
        self.ordered = "ORDER" in top
        self.write = self.verb in ("INSERT", "UPDATE", "DELETE")
        self.target = next((t for t in self.tables if re.search(rf'(?:INTO|UPDATE|FROM)\s+"?{re.escape(t)}\b', text)), None) if self.write else None
        # A join of n tables can pair every row with every other: keep the product bounded.
        joined = max(1, sum(1 for t in top_words(text) if t in ("FROM", "JOIN", "INTO", "USING")), len(self.tables))
        self.size = max(4, min(30, int(3000 ** (1 / joined))))
        self.seen, self.rows, self.missing, self.detail = [], 0, [], {}

    def prepare(self, kind, seed, keyless):
        db, pair, late = self.db, self.pair, []
        for d, test, stmts, why in SCHEMA:
            if d in (None, db.dialect) and re.search(test, pair["test"]):
                for s in stmts:
                    late.append(s) if s.startswith("UPDATE") else db.run(s)
                self.detail["schema"] = why
        for t, c in self.missing:
            db.run(f"CREATE TABLE {q(t)} (id BIGINT)") if c is None else db.add_column(t, c)
        tables = sorted({*self.tables, *(t for t, c in self.missing if c is None)})
        if pair["arel"] and self.verb == "INSERT" and self.target == "users":
            insertable_users(db, "), (" in self.loco[0])
        if keyless:
            db.drop_keys(tables)
        if kind == "fixtures":
            for t, r in db.fixtures(tables):
                db.insert(t, r)
        else:
            vary(db, pair, tables, seed * 7919 + len(self.rails[0]), keyless, self.size, kind == "dense")
        for s in late:
            db.run(s)
        if self.verb == "INSERT":
            self.make_room()

    def make_room(self):
        """An INSERT that names its key must not meet a generated row with it."""
        pk = [c["name"] for c in self.db.columns(self.target) if c["pk"]]
        if len(pk) == 1 and re.search(rf'\(\s*(?:[^()]*[,\s])?"?{pk[0]}"?\s*[,)]', self.loco[0]):
            self.db.run(f"DELETE FROM {q(self.target)}")

    def stage(self, kind, seed, keyless):
        db = self.db
        after = (lambda: db.run(f"SELECT {', '.join(q(c['name']) for c in db.columns(self.target))} FROM {q(self.target)}")) if self.write else None
        for _ in range(8):
            db.begin()
            try:
                self.prepare(kind, seed, keyless)
                if self.write:
                    db.reset_sequences([self.target])
                a, ea = db.attempt(*self.rails, after)
                if self.write:
                    db.reset_sequences([self.target])
                b, eb = db.attempt(*self.loco, after)
            finally:
                db.rollback()
            # A table or column of Arel's test connection that the harness' schema does not have.
            lacks = self.pair["arel"] and (missing_name(db, ea or "") or missing_name(db, eb or ""))
            if not lacks:
                break
            if lacks[1]:
                home = lacks[0] if lacks[0] in db.tables or (lacks[0], None) in self.missing else next(iter(re.findall(r'\b(?:FROM|INTO|UPDATE)\s+"?(\w+)', self.loco[0])), None)
                lacks = (home, lacks[1])
            if lacks[0] is None or lacks in self.missing:
                break
            self.missing.append(lacks)
        if ea or eb:
            self.seen.append((kind, "both-error" if ea and eb else "rails-error" if ea else "loco-error", f"rails: {ea} | loco: {eb}"))
            return
        if self.any_order and compare(a, b, self.ordered)[0] not in ("same", "same-type"):
            a, b = ((c, sorted((tuple(sorted(r, key=repr)) for r in rows), key=repr)) for c, rows in (a, b))
        v, note = compare(a, b, self.ordered)
        if all(telling(x[1], self.any_order or not x[0]) for x in (a, b)):
            self.rows = max(self.rows, len(a[1]))
        self.seen.append((kind, v, note))

    def verdict(self):
        got = {v for _, v, _ in self.seen}
        worst = next((v for v in self.ORDER if v in got), "both-error")
        note = next(n for _, v, n in self.seen if v == worst)
        return ("no-rows" if worst in ("same", "same-type") and self.rows == 0 else worst), note

    def summary(self):
        return {**self.detail, "rows": self.rows, "stages": self.seen, "rails_run": self.rails[0], "loco_run": self.loco[0], "added": self.missing}


def top_words(sql):
    return [t.upper() for k, t, _, _ in toks(sql) if k == "word"]


def closes_at_end(sql):
    depth, ts = 0, toks(sql)
    for i, (_, t, _, _) in enumerate(ts):
        depth += {"(": 1, ")": -1}.get(t, 0)
        if depth == 0:
            return i == len(ts) - 1
    return False


def insertable_users(db, several):
    """Arel's `users` has no default for `id`, and Rails' INSERT names no id."""
    if db.dialect == "postgres":
        db.run('ALTER TABLE users ALTER COLUMN id SET DEFAULT 99')
        if several:
            # One row more than a constant default can take: number them after the INSERT's own order.
            db.run("CREATE TEMP SEQUENCE equiv_ids")
            db.run("ALTER TABLE users ALTER COLUMN id SET DEFAULT 900000 + nextval('equiv_ids')")
    else:
        ddl = db.c.execute("SELECT sql FROM sqlite_master WHERE name = 'users'").fetchone()[0]
        db.c.execute("DROP TABLE users")
        db.c.execute(ddl.replace('"id" BIGINT PRIMARY KEY NOT NULL', '"id" BIGINT PRIMARY KEY NOT NULL DEFAULT 99' if not several else '"id" INTEGER PRIMARY KEY'))


RANK = ["unplaced", "differs", "rails-error", "loco-error", "both-error", "tied", "no-rows", "same-type", "same"]


def runs_with(database, detail, texts):
    """What this script changed to run the pair on `database`, as `runs_with` of the entry lists it."""
    why = list(dict.fromkeys(detail.get("stand_ins") or []))
    why += [detail["schema"]] if detail.get("schema") else []
    why += [f"{t} has no column {c}" if c else f"there is no table {t}" for t, c in detail.get("added") or []]
    if re.search(r"\bomg\s*\(", texts, re.I):
        why.append("there is no function omg")
    return [f"{database}: {w}" for w in why]


def worker(todo, done, url):
    """Replays the (index, entry, database, pairs) of `todo` on databases of its own."""
    kinds, dbs = {"sqlite": Sqlite, "postgres": Postgres}, {}
    resource.setrlimit(resource.RLIMIT_AS, (2 << 30, 2 << 30))  # a runaway join fails, not the machine
    try:
        for i, e, d, pairs in iter(todo.get, None):
            verdict, note, detail = "not-captured", "", {}
            for pair in pairs:
                k = (d, pair["arel"])
                if k not in dbs:
                    dbs[k] = kinds[d](pair["arel"], url)
                got = replay(dbs[k], pair)
                if verdict == "not-captured" or RANK.index(got[0]) < RANK.index(verdict):
                    verdict, note, detail = got
            done.put((i, e, d, verdict, note, detail))
    except BaseException as x:  # noqa: BLE001 - the parent reports it and stops
        done.put((None, f"{type(x).__name__}: {x}", None, None, None, None))
    finally:
        for db in dbs.values():
            db.close()


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("dump", nargs="+", help="ORACLE_EQUIV_DUMP files")
    p.add_argument("--out", help="write one JSON line per entry and database")
    p.add_argument("--only", help="regular expression on the test id")
    p.add_argument("--jobs", type=int, default=os.cpu_count(), help="processes, each with its own databases")
    a = p.parse_args()
    captured = collections.defaultdict(dict)
    for f in a.dump:
        with open(f) as h:
            for line in h:
                x = json.loads(line)
                # An entry holds the text as sent, or the harness's tokens of it.
                for r, c in {(norm(x["rails"]), norm(x["loco"])), (norm(x["rails_tokens"]), norm(x["loco_tokens"]))}:
                    captured[(x["test"], x["key"], x["dialect"], r, c)].setdefault(json.dumps([x["rails_binds"], x["loco_binds"]]), x)
    dialects = sorted({k[2] for k in captured}, reverse=True)
    url = os.environ.get("ORM_PG_URL")
    if "postgres" in dialects and not url:
        sys.exit("equiv_replay: ORM_PG_URL is not set")
    work = []
    for e in entries():
        if a.only and not re.search(a.only, e["test"]):
            continue
        for d in dialects if e["dialect"] == "all" else [e["dialect"]]:
            if d in dialects:
                pairs = captured.get((e["test"], e["key"], d, norm(e["rails"]), norm(e["loco"])), {})
                work.append((len(work), e, d, list(pairs.values())))
    todo, done = multiprocessing.Queue(), multiprocessing.Queue()
    todo.cancel_join_thread()
    for w in work:
        todo.put(w)
    procs = [multiprocessing.Process(target=worker, args=(todo, done, url)) for _ in range(a.jobs)]
    for w in procs:
        todo.put(None)
    for w in procs:
        w.start()
    results = []
    while len(results) < len(work):
        try:
            results.append(done.get(timeout=5))
        except queue.Empty:
            if any(w.exitcode for w in procs):
                results.append((None, "a worker process died"))
            else:
                continue
        if results[-1][0] is None:
            for w in procs:
                w.terminate()
            sys.exit(f"equiv_replay: {results[-1][1]}")
    for w in procs:
        w.join()
    tally, bad = collections.defaultdict(collections.Counter), 0
    results.sort(key=lambda r: r[0])
    for at, (n, e, d, verdict, note, detail) in enumerate(results):
        if verdict in ("same", "same-type"):
            needs = runs_with(d, detail, e["rails"] + e["loco"])
            if needs != [w for w in e.get("runs_with", []) if w.startswith(f"{d}: ")]:
                results[at] = (n, e, d, "undeclared", f"runs_with = {json.dumps(needs)}", detail)
    for _, e, d, verdict, note, _ in results:
        tally[d][verdict] += 1
        if verdict not in ("same", "same-type"):
            bad += 1
            print(f"{verdict:12} {d:8} {e['file']}#{e['n']} {e['test']} {e['key']} [{e['reason']}] {note[:400]}")
    if a.out:
        with open(a.out, "w") as h:
            for _, e, d, verdict, note, detail in results:
                h.write(json.dumps({**e, "database": d, "verdict": verdict, "note": note, **detail}, default=str) + "\n")
    proven = [r for r in results if r[3] in ("same", "same-type", "undeclared")]
    for key, text in (("by_condition", "proven condition by condition"), ("stand_ins", "run with a stand-in on both sides"), ("schema", "run on a changed column")):
        n = [r for r in proven if r[5].get(key)]
        print(f"{len(n)} {text}")
    for d, c in tally.items():
        print(f"{d}: {sum(c.values())} entries: " + ", ".join(f"{n} {v}" for v, n in c.most_common()))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()

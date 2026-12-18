"""Deterministic seed data for the qgen schema. Writes through the stdlib sqlite3 driver, never through
the ORMs under test, so both interpreters read identical rows. usage: seed.py DB_FILE SEED"""
import random, sqlite3, sys

DDL = """
CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, age INTEGER, active INTEGER NOT NULL, city TEXT);
CREATE TABLE posts (id INTEGER PRIMARY KEY, author_id INTEGER NOT NULL REFERENCES authors(id), title TEXT NOT NULL,
  views INTEGER NOT NULL, rating INTEGER, status TEXT NOT NULL, published_at TEXT);
CREATE TABLE comments (id INTEGER PRIMARY KEY, post_id INTEGER NOT NULL REFERENCES posts(id), body TEXT NOT NULL,
  likes INTEGER NOT NULL, flagged INTEGER NOT NULL);
"""
NAMES = ["Ada", "Bo", "Cy", "Dee", "Eli", "Fay", "Gus", "Hal", "Ivy", "Jo", "Kai", "Lu", "Mo", "Ng", "Ola",
         "Pia", "Quin", "Rae", "Sol", "Tia", "ünï", "日本", "Zoë", "o'brien", "50%_off", ""]
CITIES = ["Oslo", "Paris", "Rome", "Lima", None, None, "São Paulo", "", "New York"]
WORDS = ["alpha", "beta", "Gamma", "delta", "epsilon", "100%", "a_b", "x y", "naïve", "émile", "  ", "Z"]
STATUS = ["draft", "review", "published", "archived"]

def rows(seed, n_authors=24, n_posts=160, n_comments=420):
    """The seed rows per table; one generator feeds both dialects."""
    r = random.Random(seed)
    authors = [(i, r.choice(NAMES), r.choice([None, 0, 17, 18, 18, 30, 30, 65, 99]), r.randint(0, 1), r.choice(CITIES)) for i in range(1, n_authors + 1)]
    posts = []
    for i in range(1, n_posts + 1):
        ts = None if r.random() < 0.3 else "2024-%02d-%02dT%02d:00:00.000000Z" % (r.randint(1, 12), r.randint(1, 28), r.randint(0, 23))
        posts.append((i, r.randint(1, n_authors), " ".join(r.choice(WORDS) for _ in range(r.randint(1, 3))),
                      r.choice([0, 1, 1, 5, 5, 5, 100, 100, 2**31 - 1]), r.choice([None, 1, 2, 3, 3, 4, 5]), r.choice(STATUS), ts))
    comments = [(i, r.randint(1, n_posts), r.choice(WORDS), r.choice([0, 0, 1, 2, 10]), r.randint(0, 1)) for i in range(1, n_comments + 1)]
    return authors, posts, comments

def build(path, seed, **kw):
    db = sqlite3.connect(path)
    db.executescript(DDL)
    for tbl, data, n in zip(("authors", "posts", "comments"), rows(seed, **kw), (5, 7, 5)):
        db.executemany(f"INSERT INTO {tbl} VALUES ({','.join('?' * n)})", data)
    db.commit()
    db.close()

PG_DDL = """
CREATE TABLE authors (id BIGINT PRIMARY KEY, name TEXT NOT NULL, age BIGINT, active BOOLEAN NOT NULL, city TEXT);
CREATE TABLE posts (id BIGINT PRIMARY KEY, author_id BIGINT NOT NULL REFERENCES authors(id), title TEXT NOT NULL,
  views BIGINT NOT NULL, rating BIGINT, status TEXT NOT NULL, published_at TEXT);
CREATE TABLE comments (id BIGINT PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), body TEXT NOT NULL,
  likes BIGINT NOT NULL, flagged BOOLEAN NOT NULL);
"""
BOOLS = {"authors": {3}, "comments": {4}}

def lit(v, boolean=False):
    if v is None: return "NULL"
    if boolean: return "TRUE" if v else "FALSE"
    return str(v) if isinstance(v, int) else "'" + v.replace("'", "''") + "'"

def build_pg(url, seed, **kw):
    """Same rows as build(), through psql so no ORM under test writes them."""
    import subprocess
    sql = [PG_DDL]
    for tbl, data in zip(("authors", "posts", "comments"), rows(seed, **kw)):
        for row in data:
            sql.append(f"INSERT INTO {tbl} VALUES (" + ",".join(lit(v, k in BOOLS.get(tbl, ())) for k, v in enumerate(row)) + ");")
    p = subprocess.run(["psql", "-X", "-q", "-v", "ON_ERROR_STOP=1", url], input="\n".join(sql), capture_output=True, text=True)
    if p.returncode: raise RuntimeError("psql seed failed: " + p.stderr[-400:])

if __name__ == "__main__":
    build(sys.argv[1], int(sys.argv[2]))

#!/usr/bin/env python3
"""qgen: random read trees, run through Loco and ActiveRecord, checked by the AR and metamorphic
oracles, shrunk and stored under maturity/regressions/ when they fail (PLAN 5A.6).

  qgen.py run  --seed S --n N [--dialect sqlite] [--keep DIR]   generate, run, check, shrink, store
  qgen.py replay [FILE ..]                                        re-run stored regressions

A tree is JSON, see README.md. Every random choice comes from random.Random(seed), so a tree is
reproducible from (seed, index) as well as from its stored JSON."""
import argparse, copy, json, os, random, subprocess, sys, tempfile
import seed as seeddb

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SCHEMA = json.load(open(os.path.join(HERE, "schema.json")))
REGRESSIONS = os.environ.get("QGEN_REGRESSIONS") or os.path.join(ROOT, "loco-orm-corpus", "maturity", "regressions")
COLS = {t: dict(d["columns"]) for t, d in SCHEMA["tables"].items()}
POOL = {"int": [0, 1, 2, 3, 5, 17, 18, 30, 100, 2**31 - 1], "text": ["Ada", "Bo", "alpha", "Gamma", "", "100%", "x y", "published", "draft", "Oslo", "naïve"],
        "bool": [True, False],
        "ts": ["2024-01-01T00:00:00.000000Z", "2024-03-05T07:00:00.000000Z", "2024-06-15T12:00:00.000000Z", "2024-06-15T12:00:00.000001Z", "2024-12-28T23:00:00.000000Z", "2025-01-01T00:00:00.000000Z", "1999-12-31T23:59:59.999999Z"]}
LIKE_PATS = ["%a%", "A%", "%o", "_o", "%", "", "a_b", "%\\%%", "x y", "%ï%"]

ENUMS = SCHEMA.get("enums", {})
def kind(k): return k.rstrip("?")
def enum_vals(table, c): return ENUMS[f"{table}.{c}"]
def nullable(k): return k.endswith("?")

def gen_pred(r, table):
    c = r.choice([c for c in COLS[table]])
    k = COLS[table][c]; b = kind(k)
    opts = ["cmp", "in"] + (["null"] if nullable(k) else []) + (["like"] if b == "text" else [])
    w = r.choice(opts)
    if b == "pk": b = "int"
    def val():
        if c == "id" or c.endswith("_id"): return r.randint(0, 30)
        if b == "enum": return r.choice(enum_vals(table, c))
        return r.choice(POOL[b])
    if w == "null": return {"null": {"col": c, "is": r.random() < .5}}
    if w == "like": return {"like": {"col": c, "pat": r.choice(LIKE_PATS)}}
    if w == "in": return {"in": {"col": c, "vals": [val() for _ in range(r.randint(0, 4))]}}
    ops = ["eq", "ne"] if b == "enum" or (b in ("bool", "text") and r.random() < .6) else ["eq", "ne", "lt", "le", "gt", "ge"]
    return {"cmp": {"col": c, "op": r.choice(ops), "val": val()}}

# insub: (table, via) -> (own column, target table, target column)
INSUB = {"authors": [(None, "id", "posts", "author_id")], "posts": [("author_id", "author_id", "authors", "id"), (None, "id", "comments", "post_id")],
         "comments": [(None, "post_id", "posts", "id")]}

def gen_sub(r, table, depth, subs, ctx):
    # ctx: "top" (still on the `and` spine of the query's filter, where exists/missing become joins
    # in Loco and Rails), "free" (under or/not: an EXISTS subquery) or "subtop" (top of a sub-filter,
    # where lifting is not modelled, so only `any`)
    if r.random() < .5:
        rel = r.choice(sorted(k for k, a in SCHEMA["assocs"][table].items() if "through" not in a))  # no fk to correlate on: sub-filters skip through
        tgt = SCHEMA["assocs"][table][rel]["table"]
        node = {"rel": rel, "kind": r.choice(["any"] if ctx == "subtop" else ["exists", "missing", "any"])}
    else:
        via, _, tgt, _ = r.choice(INSUB[table])
        node = {"neg": r.random() < .4, **({"via": via} if via else {})}
    if node.get("kind", "any") == "any": node["where"] = gen_filter(r, tgt, depth + 1, subs - 1, "subtop")
    return {"rel": node} if "rel" in node else {"insub": node}

def gen_filter(r, table, depth=0, subs=0, ctx="top"):
    if subs > 0 and r.random() < .3: return gen_sub(r, table, depth, subs, ctx)
    if depth >= 3 or r.random() < .45: return gen_pred(r, table)
    k = r.choice(["and", "or", "not"])
    c = ctx if k == "and" else "free"
    if k == "not": return {"not": gen_filter(r, table, depth + 1, subs, c)}
    return {k: [gen_filter(r, table, depth + 1, subs, c) for _ in range(r.randint(0, 3))]}

def gen_tree(r):
    table = r.choice(list(COLS))
    t = {"table": table, "op": r.choice(["rows", "rows", "ids", "count", "exists"])}
    if r.random() < .85: t["where"] = gen_filter(r, table, 0, 2 if r.random() < .35 else 0)
    if t["op"] in ("rows", "ids"):
        paged = r.random() < .4
        order = []
        if paged or r.random() < .5:
            cols = [c for c in COLS[table] if c != "id"]
            for _ in range(r.randint(0, 2)):
                order.append({"col": r.choice(cols), "dir": r.choice(["asc", "desc"])})
            order.append({"col": "id", "dir": r.choice(["asc", "desc"])})  # unique tie-break: total order
        if order: t["order"] = order
        if paged:
            t["limit"] = r.randint(0, 12)
            if r.random() < .5: t["offset"] = r.randint(0, 30)
    rels = sorted(SCHEMA["assocs"][table])
    if r.random() < .12 and t["op"] in ("rows", "ids"):
        t["op"] = "preload"; t["rel"] = r.choice(rels)
    elif r.random() < .25: t["join"] = {"rel": r.choice(rels), "kind": r.choice(["inner", "left"])}
    if t["op"] != "preload" and r.random() < .12: t["distinct"] = True
    if t["op"] in ("count", "exists") and not t.get("join") and r.random() < .3:
        gcols = [c for c in COLS[table] if c != "id" and not c.endswith("_id") and kind(COLS[table][c]) != "ts"]
        t = {"table": table, "op": "group", "group": r.choice(gcols), **({"where": t["where"]} if "where" in t else {}),
             **({"join": {"rel": r.choice(rels), "kind": r.choice(["inner", "left"])}} if r.random() < .3 else {})}
        if r.random() < .5: t["having"] = r.randint(1, 6)
    elif t["op"] in ("count", "exists") and not t.get("join") and not t.get("distinct") and r.random() < .7:  # (distinct is added below)
        icols = [c for c in COLS[table] if kind(COLS[table][c]) == "int" and c != "id" and not c.endswith("_id")]
        if icols:
            w = {"where": t["where"]} if "where" in t else {}
            jn = {"join": {"rel": r.choice(rels), "kind": r.choice(["inner", "left"])}} if r.random() < .35 else {}  # aggregate over a join
            t = {"table": table, "op": "agg", "fn": r.choice(["sum", "min", "max", "avg"]), "col": r.choice(icols), **w, **jn}
            if r.random() < .35: t["distinct"] = True  # SUM/AVG/MIN/MAX(DISTINCT col)
            if r.random() < .65:
                gcols = [c for c in COLS[table] if c != "id" and not c.endswith("_id") and kind(COLS[table][c]) != "ts"]
                t["op"] = "gagg"; t["group"] = r.choice(gcols)
                if r.random() < .7: t["having"] = r.randint(2, 6)
    return t

def total(t):  # compare as a sequence only when the tree fixes a total order
    return bool(t.get("order")) and t["order"][-1]["col"] == "id"

# ---- interpreters ----
def run_side(cmd, target, trees, env=None):
    p = subprocess.run(cmd + [target], input="".join(json.dumps(t) + "\n" for t in trees), capture_output=True, text=True, env=env, timeout=600)
    out = [json.loads(l) for l in p.stdout.splitlines() if l.strip()]
    if len(out) != len(trees): raise RuntimeError(f"{cmd[0]}: {len(out)} results for {len(trees)} trees\n{p.stderr[-2000:]}")
    return out

def binary(*envs):
    """The qgen-loco binary: the named env vars, then $CARGO_TARGET_DIR, then <repo>/target; release before debug (a debug build is several times slower per case)."""
    for k in envs:
        if os.environ.get(k): return os.environ[k]
    roots = [os.environ["CARGO_TARGET_DIR"]] if os.environ.get("CARGO_TARGET_DIR") else []
    roots.append(os.path.normpath(os.path.join(HERE, "..", "..", "target")))
    for r in roots:
        for prof in ("release", "debug"):
            p = os.path.join(r, prof, "qgen-loco")
            if os.path.exists(p): return p
    return os.path.join(roots[0], "debug", "qgen-loco")

def loco_cmd(): return [binary("QGEN_LOCO")]
def ar_cmd(): return ["ruby", os.path.join(HERE, "ar.rb")]
def ar_env(target=""):
    e = dict(os.environ); e["BUNDLE_GEMFILE"] = os.path.join(HERE, "Gemfile")
    if str(target).startswith("postgres"): e.pop("BUNDLE_WITHOUT", None)
    else: e["BUNDLE_WITHOUT"] = "postgres"; e["RUBYOPT"] = "-rbundler/setup"
    return e

def same(a, b, tol=0.0):
    """Equality; with tol, two floats agree to a relative tol (an average near 1e9 has no digits left past 1e-12,
    and the two sides convert the same double differently in the last place). Everything else is exact."""
    num = lambda x: isinstance(x, (int, float)) and not isinstance(x, bool)
    if tol and isinstance(a, float) and isinstance(b, float):
        return abs(a - b) <= tol * max(abs(a), abs(b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k], tol) for k in a)
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(same(x, y, tol) for x, y in zip(a, b))
    return a == b

def avgtol(t):
    return 1e-12 if t.get("op") in ("agg", "gagg") and t.get("fn") == "avg" else 0.0

def check_same():
    assert same(178956991.12180, 178956991.12179, 1e-12)
    assert not same(178956991.1218, 178956991.1228, 1e-12)
    assert not same(178956991.12180, 178956991.12179)  # exact without the tolerance
    assert not same({"ok": None}, {"ok": 1.0}, 1e-12)

def canon(v, seq):
    if isinstance(v, dict) and "ok" in v and isinstance(v["ok"], list) and not seq:
        return {"ok": sorted(v["ok"], key=lambda x: json.dumps(x, sort_keys=True))}
    return v

# ---- oracles ----
def conj(t, extra):
    u = copy.deepcopy(t); w = t.get("where")
    u["where"] = {"and": [w, extra]} if w else extra
    return u

def metamorphic(t):
    """(role, derived-tree) list for a base tree; check() below says what must hold."""
    d = []
    full = {k: v for k, v in t.items() if k not in ("limit", "offset", "order")}
    if t["op"] == "preload" and '"exists"' not in json.dumps(t.get("where")) and '"missing"' not in json.dumps(t.get("where")):  # a lifted join repeats the parent rows
        d.append(("joincount", {"table": t["table"], **({"where": t["where"]} if "where" in t else {}), "op": "count", "join": {"rel": t["rel"], "kind": "inner"}}))
    if t["op"] == "group" and "having" in t:
        d.append(("nohaving", {k: v for k, v in t.items() if k != "having"}))
    if t["op"] == "group" and "having" not in t:
        d.append(("rowcount", {"table": t["table"], "op": "count", **({"where": t["where"]} if "where" in t else {}), **({"join": t["join"]} if "join" in t else {})}))
    if t["op"] == "gagg" and "having" not in t:
        d.append(("aggwhole", {k: v for k, v in t.items() if k not in ("group", "having")} | {"op": "agg"}))
    if t["op"] == "gagg" and "having" in t:
        d.append(("aggnohaving", {k: v for k, v in t.items() if k != "having"}))
        d.append(("aggcount", {k: v for k, v in t.items() if k not in ("fn", "col")} | {"op": "group"}))
    if t["op"] in ("rows", "ids") and total(t) and t.get("limit") and not t.get("distinct") and not t.get("join"):
        lim = t["limit"]; whole = {k: v for k, v in t.items() if k not in ("limit", "offset")}
        d.append(("whole", whole))
        for i in range(4): d.append((f"page{i}", {**whole, "limit": lim, "offset": t.get("offset", 0) + i * lim}))
    wj = json.dumps(t.get("where"))
    if t["op"] in ("rows", "ids") and not t.get("join") and '"exists"' not in wj and '"missing"' not in wj and sum(map(ord, json.dumps(t, sort_keys=True))) % 3 == 0:
        # walking the filtered table in batches or by keyset cursor visits the id-ordered rows once each
        w = {"table": t["table"], **({"where": t["where"]} if "where" in t else {})}
        size = 1 + sum(map(ord, json.dumps(t, sort_keys=True))) % 7
        d += [("walkref", {**w, "op": "ids", "order": [{"col": "id", "dir": "asc"}]}), ("batched", {**w, "op": "batched", "size": size}),
              ("keyset_asc", {**w, "op": "keyset", "size": size, "dir": "asc"}), ("keyset_desc", {**w, "op": "keyset", "size": size, "dir": "desc"})]
    if t["op"] in ("rows", "ids"):
        d += [("count", {**full, "op": "count"}), ("exists", {**full, "op": "exists"})]
        w = t.get("where")
        # `col IN ()` is false for a NULL col too, so NOT p holds there and the three-way split
        # would count NULL rows twice: the identity only applies where p is unknown on NULL.
        if w and ("cmp" in w or "like" in w or ("in" in w and w["in"]["vals"])):
            p = w; c = (w.get("cmp") or w.get("in") or w.get("like"))["col"]
            base = {k: v for k, v in full.items() if k != "where"}
            base["op"] = "ids"
            d += [("p", {**base, "where": p}), ("notp", {**base, "where": {"not": p}}), ("nullc", {**base, "where": {"null": {"col": c, "is": True}}} if nullable(COLS[t["table"]][c]) else {**base, "where": {"or": []}}), ("all", base)]
    return d

def check_meta(t, res):
    """Returns a failure string or None. `res` maps role -> result of the Loco side."""
    out = []
    base = res["base"]
    if "rowcount" in res and "ok" in base and "ok" in res["rowcount"]:
        if sum(n for _, n in base["ok"]) != res["rowcount"]["ok"]: out.append("group counts do not add up to the row count")
    if "nohaving" in res and "ok" in base and "ok" in res["nohaving"]:
        want = [x for x in res["nohaving"]["ok"] if x[1] >= t["having"]]
        if sorted(map(json.dumps, want)) != sorted(map(json.dumps, base["ok"])): out.append("having != filtered groups")
    if "aggwhole" in res and "ok" in base and "ok" in res["aggwhole"]:
        vals = [v for _, v in base["ok"] if v is not None]
        whole = res["aggwhole"]["ok"]
        # a distinct sum does not decompose: a value in two groups counts once in the whole but once per group
        if t["fn"] == "sum" and not t.get("distinct"): want = sum(vals)
        elif t["fn"] == "min": want = min(vals) if vals else None
        elif t["fn"] == "max": want = max(vals) if vals else None
        else: want = "skip"
        if want != "skip" and want != whole: out.append(f"group {t['fn']}s combine to {want}, whole is {whole}")
    if "aggnohaving" in res and "ok" in base and "ok" in res["aggnohaving"] and "aggcount" in res and "ok" in res["aggcount"]:
        keep = {json.dumps(k) for k, n in res["aggcount"]["ok"]}
        want = [x for x in res["aggnohaving"]["ok"] if json.dumps(x[0]) in keep]
        if sorted(map(json.dumps, want)) != sorted(map(json.dumps, base["ok"])): out.append("having drops the wrong groups")
    if "count" in res and "ok" in base and "ok" in res["count"]:
        n = len(base["ok"])
        if not (t.get("limit") is not None or t.get("offset")) and res["count"]["ok"] != n: out.append(f"count {res['count']['ok']} != len {n}")
        if res["exists"]["ok"] != (res["count"]["ok"] > 0): out.append("exists != count>0")
    if "joincount" in res and "ok" in base and "ok" in res["joincount"] and not (t.get("limit") is not None or t.get("offset")):
        n = sum(len(x["ids"]) for x in base["ok"])
        if n != res["joincount"]["ok"]: out.append(f"preload children {n} != inner-join count {res['joincount']['ok']}")
    if "whole" in res and all("ok" in res[k] for k in ("whole", "page0", "page1", "page2", "page3")):
        lim, off = t["limit"], t.get("offset", 0)
        got = [x for i in range(4) for x in res[f"page{i}"]["ok"]]
        if got != res["whole"]["ok"][off:off + 4 * lim]: out.append("pages concatenated != whole")
    if "walkref" in res and "ok" in res["walkref"]:
        ref = res["walkref"]["ok"]
        for role, want in (("batched", ref), ("keyset_asc", ref), ("keyset_desc", ref[::-1])):
            if "ok" in res[role] and res[role]["ok"] != want: out.append(f"{role} walk != id-ordered ids")
    if "p" in res and all("ok" in res[k] for k in ("p", "notp", "nullc", "all")):
        part = sorted(res["p"]["ok"] + res["notp"]["ok"] + res["nullc"]["ok"])
        if part != sorted(res["all"]["ok"]): out.append("p/not p/null partition != whole")
    return "; ".join(out) or None

def likes(f):
    k, v = next(iter(f.items()))
    if k in ("and", "or"): return [p for x in v for p in likes(x)]
    if k == "not": return likes(v)
    if k in ("rel", "insub"): return likes(v["where"]) if "where" in v else []
    return [v["pat"]] if k == "like" else []

# Known library divergences awaiting a fix: (id, owner, applies(tree, dialect)). A failing case matching one is counted
# as an xfail ("known_divergences" in result.json) instead of a finding. Empty: add an entry with a narrow predicate and
# delete it when the fix lands.
KNOWN_DIVERGENCES = []

def known_divergence(t, dialect):
    return next((i for i, _, p in KNOWN_DIVERGENCES if p(t, dialect)), None)

def cross_rule(t):
    """Closed list of known native differences between sqlite and postgres (qgen/NORMALISE.md).
    Returns (rule, compare_as_sequence): rule None when the tree is compared as is; compare_as_sequence
    False means rows compare as a set; rule with sequence None means the tree is not compared."""
    pats = likes(t["where"]) if t.get("where") else []
    if any("\\" in p or any(c.isascii() and c.isalpha() for c in p) for p in pats):
        return "N3", None  # LIKE: case-sensitive on postgres, ASCII-insensitive on sqlite; backslash escapes on postgres only
    cols = [COLS[t["table"]][o["col"]] for o in t.get("order", [])]
    if any(nullable(k) for k in cols):
        return "N1", None if ("limit" in t or "offset" in t) else False  # NULLs sort first on sqlite, last on postgres
    if any(kind(k) == "text" for k in cols):
        return "N2", None if ("limit" in t or "offset" in t) else False  # text collation: binary on sqlite, locale on postgres
    return None, total(t)

XDB = None  # set to a sqlite path to add the cross-dialect oracle on a postgres run

def evaluate(trees, db):
    """Run trees through both sides; return the failures [{kind, tree, detail}]."""
    expanded, index = [], []
    for i, t in enumerate(trees):
        expanded.append(t); index.append((i, "base"))
        for role, d in metamorphic(t): expanded.append(d); index.append((i, role))
    lo = run_side(loco_cmd(), db, expanded)
    ar = run_side(ar_cmd(), db, expanded, ar_env(db))
    fails, per = [], {}
    for (i, role), tr, a, b in zip(index, expanded, lo, ar):
        per.setdefault(i, {})[role] = a
        if role in ("base", "all", "p", "notp", "nullc"):
            seq = total(tr) if role == "base" else False
            if not same(canon(a, seq), canon(b, seq), avgtol(tr)) and not (("err" in a) and ("err" in b)):
                fails.append({"kind": "qgen-ar", "tree": tr, "loco": a, "ar": b})
    if XDB:  # cross-dialect: the same trees through Loco on the other dialect's copy of the data
        other = run_side(loco_cmd(), XDB, list(trees))
        for t, (i, role) in zip(trees, [(k, "base") for k in range(len(trees))]):
            a, b = per[i]["base"], other[i]
            rule, seq = cross_rule(t)
            if rule and seq is None: continue
            if not same(canon(a, seq), canon(b, seq), avgtol(t)) and not (("err" in a) and ("err" in b)):
                fails.append({"kind": "qgen-dialect", "tree": t, "loco": a, "other": b})
    for i, res in per.items():
        m = check_meta(trees[i], res)
        if m: fails.append({"kind": "qgen-meta", "tree": trees[i], "detail": m})
    return fails

# ---- shrinker ----
def shrinks(t):
    """Smaller candidates of a tree, simplest first."""
    for k in ("offset", "limit", "order", "join", "distinct"):
        if k in t: u = copy.deepcopy(t); del u[k]; yield u
    if t["op"] == "group" and "having" in t:
        u = copy.deepcopy(t); del u["having"]; yield u
    if t["op"] != "rows":
        u = copy.deepcopy(t); u["op"] = "rows"; u.pop("fn", None); u.pop("col", None); u.pop("group", None); u.pop("having", None); u.pop("rel", None); yield u
    if "where" in t:
        u = copy.deepcopy(t); del u["where"]; yield u
        for f in filter_shrinks(t["where"]): u = copy.deepcopy(t); u["where"] = f; yield u
    for i in range(len(t.get("order", [])) - 1):
        u = copy.deepcopy(t); del u["order"][i]; yield u

def filter_shrinks(f):
    k, v = next(iter(f.items()))
    if k in ("and", "or"):
        for i, x in enumerate(v):
            yield x
            for y in filter_shrinks(x): yield {k: v[:i] + [y] + v[i + 1:]}
            yield {k: v[:i] + v[i + 1:]}
    elif k == "not":
        yield v
        for y in filter_shrinks(v): yield {"not": y}
    elif k in ("rel", "insub"):
        if "where" in v:
            yield v["where"]
            for y in filter_shrinks(v["where"]): yield {k: {**v, "where": y}}
        if k == "rel" and v["kind"] == "any": yield {k: {"rel": v["rel"], "kind": "exists"}}
        if k == "insub" and v.get("neg"): yield {k: {**v, "neg": False}}
    elif k == "in":
        for i in range(len(v["vals"])): yield {"in": {**v, "vals": v["vals"][:i] + v["vals"][i + 1:]}}

def shrink(fail, db, evaluate_fn=evaluate, candidates=None):
    candidates = candidates or shrinks
    kind_, t = fail["kind"], fail["tree"]
    def still(c):
        try: return any(f["kind"] == kind_ for f in evaluate_fn([c], db))
        except (RuntimeError, KeyError): return False  # a candidate whose filter no longer fits its table is not a reproduction
    changed = True
    while changed:
        changed = False
        for c in candidates(t):
            if still(c): t, changed = c, True; break
    return {**fail, "tree": t}

def store(fail, seed, idx, dialect):
    os.makedirs(REGRESSIONS, exist_ok=True)
    name = f"qgen-{seed}-{idx}-{fail['kind']}.json"
    json.dump({"instrument": fail["kind"], "seed": seed, "index": idx, "dialect": dialect, "db_seed": seed, "tree": fail["tree"], "found": {k: v for k, v in fail.items() if k not in ("tree",)}}, open(os.path.join(REGRESSIONS, name), "w"), indent=1, sort_keys=True)
    return name

def cmd_run(a):
    r = random.Random(a.seed)
    trees = [gen_tree(r) for _ in range(a.n)]
    with tempfile.TemporaryDirectory() as d:
        db = os.path.join(d, "q.db"); seeddb.build(db, a.seed)
        fails = []
        for lo in range(0, len(trees), a.batch):
            fails += evaluate(trees[lo:lo + a.batch], db)
        seen = set(); stored = []
        for f in fails:
            f = shrink(f, db); key = json.dumps([f["kind"], f["tree"]], sort_keys=True)
            if key in seen: continue
            seen.add(key); stored.append(store(f, a.seed, len(stored), "sqlite"))
    print(json.dumps({"seed": a.seed, "trees": a.n, "failures": len(stored), "stored": stored}))
    return 1 if stored else 0

def cmd_replay(a):
    files = a.files or sorted(os.path.join(REGRESSIONS, f) for f in os.listdir(REGRESSIONS) if f.startswith("qgen-")) if os.path.isdir(REGRESSIONS) else a.files
    bad = 0
    for f in files:
        j = json.load(open(f))
        with tempfile.TemporaryDirectory() as d:
            db = os.path.join(d, "q.db"); seeddb.build(db, j["db_seed"])
            fl = [x for x in evaluate([j["tree"]], db) if x["kind"] == j["instrument"]]
        print(("FAIL " if fl else "ok   ") + os.path.basename(f)); bad += bool(fl)
    return 1 if bad else 0

if __name__ == "__main__":
    check_same()
    ap = argparse.ArgumentParser(); sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("run"); p.add_argument("--seed", type=int, required=True); p.add_argument("--n", type=int, default=1000); p.add_argument("--batch", type=int, default=500); p.set_defaults(f=cmd_run)
    p = sub.add_parser("replay"); p.add_argument("files", nargs="*"); p.set_defaults(f=cmd_replay)
    a = ap.parse_args(); sys.exit(a.f(a))

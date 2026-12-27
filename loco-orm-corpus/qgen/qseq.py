"""qgen write sequences: create/update/delete/count steps and tx blocks, run through Loco and
ActiveRecord against the same seeded database (inside one rolled-back transaction per sequence),
compared step by step and on the final table dumps. See README.md."""
import copy, json, random
import qgen

BASE = {"authors": 24, "posts": 160, "comments": 420}  # seeded rows per table: ids above are created ones
FK = {"posts": {"author_id": "authors"}, "comments": {"post_id": "posts"}}
RELS = {"authors": ["posts", "comments"], "posts": ["comments"], "comments": ["post_author"]}  # has_many (and through) paths read after writes
SETCOLS = {"authors": ["name", "age", "active", "city", "posts_count"], "posts": ["title", "views", "rating", "status", "published_at"], "comments": ["body", "likes", "flagged"]}
NEWTEXT = ["new", "", "o'brien", "100%", "naïve", "日本", "  ", "Z"]

def val(r, table, c):
    k = qgen.COLS[table][c]; b = qgen.kind(k)
    if qgen.nullable(k) and r.random() < .25: return None
    if b == "enum": return r.choice(qgen.enum_vals(table, c))
    if b == "text": return r.choice(NEWTEXT + qgen.POOL["text"])
    return r.choice(qgen.POOL[b])

def clamp(f, table):
    """Created ids are engine-dependent (postgres sequences never roll back), so a filter on a key column
    must not name an id above the seeded rows."""
    k, v = next(iter(f.items()))
    if k in ("and", "or"): return {k: [clamp(x, table) for x in v]}
    if k == "not": return {k: clamp(v, table)}
    if k in ("cmp", "in"):
        c = v["col"]; top = BASE[table] if c == "id" else BASE[FK[table][c]] if c in FK.get(table, {}) else None
        if top is not None:
            if k == "cmp": return {k: {**v, "val": min(v["val"], top)}}
            return {k: {**v, "vals": [min(x, top) for x in v["vals"]]}}
    return f

def gen_step(r, st, in_tx=False):
    """One simple step. st = {'labels': {table: [labels]}, 'n': next label}."""
    w = r.choices(["create", "update", "delete", "count", "destroy", "assoc", "reassign"], [4, 4, 2, 2, 2, 2, 2])[0]
    table = r.choice(list(BASE))
    if w == "reassign":
        mine = st["labels"]["authors"]
        to = {"ref": r.choice(mine)} if mine and r.random() < .3 else r.randint(1, BASE["authors"])
        return {"w": "reassign", "table": "posts", "where": clamp(qgen.gen_filter(r, "posts"), "posts"), "to": to}
    if w == "assoc":
        table = r.choice(list(RELS)); where = clamp(qgen.gen_filter(r, table), table)
        return {"w": "assoc", "table": table, "rel": r.choice(RELS[table]), "where": where}
    if w == "create":
        vals = {}
        for c, k in qgen.COLS[table].items():
            if c == "id" or c == "posts_count": continue  # the counter cache is maintained, not given
            if c in FK.get(table, {}):
                parent = FK[table][c]; mine = st["labels"][parent]
                if mine and r.random() < .35: vals[c] = {"ref": r.choice(mine)}
                else: vals[c] = r.randint(1, BASE[parent]) if r.random() < .93 else 9999
            elif qgen.nullable(k) and r.random() < .3: continue  # left out: NULL
            else: vals[c] = val(r, table, c)
        lab = st["n"]; st["n"] += 1; st["labels"][table].append(lab)
        return {"w": "create", "table": table, "vals": vals, "as": lab}
    where = clamp(qgen.gen_filter(r, table), table)
    if w == "update":
        cols = r.sample(SETCOLS[table], r.randint(1, 2)); sets = {}
        for c in cols:
            if qgen.kind(qgen.COLS[table][c]) == "int" and r.random() < .4: sets[c] = {"inc": r.choice([-1, 1, 5])}
            else: sets[c] = val(r, table, c)
        return {"w": "update", "table": table, "where": where, "set": sets}
    return {"w": w, "table": table, "where": where}

def gen_seq(r, max_len=20):
    st = {"labels": {t: [] for t in BASE}, "n": 0}; steps = []
    for _ in range(r.randint(1, min(max_len, 10))):
        x = r.random()
        if x < .2:
            sub = [gen_step(r, st) for _ in range(r.randint(1, 3))]
            steps.append({"w": "tx", "steps": sub, "end": r.choice(["commit", "rollback"])})
        elif x < .35:  # count then write with the same filter: the affected number must equal the count
            s = gen_step(r, st)
            if s["w"] in ("update", "delete", "destroy", "reassign"):
                steps.append({"w": "count", "table": s["table"], "where": s["where"]})
            steps.append(s)
        else: steps.append(gen_step(r, st))
        if len(steps) >= max_len: break
    return {"seq": steps}

def flat(seq):
    for s in seq["seq"]:
        if s["w"] == "tx": yield from s["steps"]
        else: yield s

# ---- normalising results ----
def norm_err(x):
    if isinstance(x, dict) and "err" in x: return {"err": True}  # messages differ by driver; the fact of failing is compared
    if isinstance(x, dict) and "tx" in x: return {"tx": [norm_err(y) for y in x["tx"]], "failed": x["failed"]}
    return x

def norm_dump(d):
    """New row ids depend on the engine's id generator: rank them among the created rows."""
    rank = {}
    for t, rows in d.items(): rank[t] = {r["id"]: i for i, r in enumerate(x for x in rows if x["id"] > BASE[t])}
    out = {}
    for t, rows in d.items():
        out[t] = []
        for r in rows:
            r = dict(r)
            if r["id"] > BASE[t]: r["id"] = f"n{rank[t][r['id']]}"
            for c, parent in FK.get(t, {}).items():
                if r[c] > BASE[parent]: r[c] = f"n{rank[parent].get(r[c], r[c])}"
            out[t].append(r)
    return out

def norm(res):
    if "ok" not in res: return {"err": True}
    return {"steps": [norm_err(x) for x in res["ok"]["steps"]], "dump": norm_dump(res["ok"]["dump"])}

def has_err(res): return "ok" not in res or "err" in json.dumps(res["ok"]["steps"])
def has_rollback(seq): return any(s["w"] == "tx" and s["end"] == "rollback" for s in seq["seq"])

def meta(seq, res):
    """count immediately followed by a write with the same filter: affected == counted."""
    if "ok" not in res: return None
    steps, out = res["ok"]["steps"], []
    for i, (s, nxt) in enumerate(zip(seq["seq"], seq["seq"][1:])):
        if s["w"] == "count" and nxt["w"] in ("update", "delete", "destroy", "reassign") and s["where"] == nxt["where"] and s["table"] == nxt["table"]:
            a, b = steps[i], steps[i + 1]
            if isinstance(a, int) and isinstance(b, int) and a != b: out.append(f"count {a} != affected {b} (step {i + 1})")
    return "; ".join(out) or None

def cross_ok(seq):
    """Native dialect differences (NORMALISE.md N3) and engine id reuse after rollback or delete exclude a sequence."""
    if has_rollback(seq): return False
    deleted = set()
    for s in flat(seq):
        if s["w"] in ("delete", "destroy"): deleted.update(["authors", "posts", "comments"] if s["w"] == "destroy" else [s["table"]])
        if s["w"] == "create" and s["table"] in deleted: return False  # sqlite reuses the max id, postgres keeps counting
        if "where" in s and any("\\" in p or any(c.isascii() and c.isalpha() for c in p) for p in qgen.likes(s["where"])): return False
    return True

def evaluate(seqs, db):
    lo = qgen.run_side(qgen.loco_cmd(), db, seqs)
    ar = qgen.run_side(qgen.ar_cmd(), db, seqs, qgen.ar_env(db))
    other = qgen.run_side(qgen.loco_cmd(), qgen.XDB, seqs) if qgen.XDB else None
    fails = []
    for i, (s, a, b) in enumerate(zip(seqs, lo, ar)):
        if norm(a) != norm(b): fails.append({"kind": "qgen-ar", "tree": s, "loco": a, "ar": b})
        m = meta(s, a)
        if m: fails.append({"kind": "qgen-meta", "tree": s, "detail": m})
        if other is not None and cross_ok(s) and not has_err(a) and not has_err(other[i]) and norm(a) != norm(other[i]):
            fails.append({"kind": "qgen-dialect", "tree": s, "loco": a, "other": other[i]})
    return fails

# ---- shrinker ----
def shrinks(seq):
    steps = seq["seq"]
    for i in range(len(steps)):
        yield {"seq": steps[:i] + steps[i + 1:]}
    for i, s in enumerate(steps):
        if s["w"] == "tx":
            yield {"seq": steps[:i] + s["steps"] + steps[i + 1:]}  # unwrap
            for j in range(len(s["steps"]) if len(s["steps"]) > 1 else 0):
                u = copy.deepcopy(s); del u["steps"][j]; yield {"seq": steps[:i] + [u] + steps[i + 1:]}
            if s["end"] == "rollback": u = {**s, "end": "commit"}; yield {"seq": steps[:i] + [u] + steps[i + 1:]}
        elif "where" in s:
            for f in qgen.filter_shrinks(s["where"]): yield {"seq": steps[:i] + [{**s, "where": f}] + steps[i + 1:]}
        if s["w"] == "update" and len(s["set"]) > 1:
            for c in s["set"]:
                u = copy.deepcopy(s); del u["set"][c]; yield {"seq": steps[:i] + [u] + steps[i + 1:]}
        if s["w"] == "create":
            for c in [c for c in s["vals"] if qgen.nullable(qgen.COLS[s["table"]][c])]:
                u = copy.deepcopy(s); del u["vals"][c]; yield {"seq": steps[:i] + [u] + steps[i + 1:]}

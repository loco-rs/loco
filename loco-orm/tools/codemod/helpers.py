#!/usr/bin/env python3
"""Step B, pass 2 (D3822): model helpers lose their `db` parameter and their callers drop it.

    pub async fn find_by_email(email: &str, db: &Db) -> Result<Self> { Self::filter(..).first(db).await }
    User::find_by_email(&e, &ctx.db)

becomes

    pub async fn find_by_email(email: &str) -> Result<Self> { Self::filter(..).first().await }
    User::find_by_email(&e)

A function is a candidate when its LAST parameter is a db-like name (`db`, `conn`, `*_db`..) and every
use of that name in its body is (a) the executor argument of a terminal (names from orm-index, as in
terminals.py) or (b) the last argument of a call to another candidate. Candidates that fail are
dropped to a fixpoint and listed as `blocked` with the offending line. Scope is one project root
(`examples/<x>`, `loco-new/base_template`, `skills`, `website`) so a name is resolved inside it.

A candidate name that is ALSO defined as a function without that parameter in the same project
is reported as `collision` and left alone. Call sites whose executor is something other than the
ambient db, the enclosing tx, or the caller's own dropped `db` are reported as `other-arg`.

Dry run by default: counts per area and the cascade depth. `--apply` writes the rewrite; run
terminals.py afterwards (or before: it only touches the terminal sites that are left).

    python3 helpers.py --root /scratch/copy --area-depth 3 examples loco-new/base_template skills website/src
"""
import argparse, collections, os, re, sys, bisect
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import terminals as T

FN = re.compile(r'\bfn\s+(\w+)\s*(?:<[^()]*?>)?\s*\(')


# `db.now()` -> `now()`, `db.transaction(..)` -> `transaction(..)` (loco_orm::{now, transaction}, D3822)
RECV = re.compile(r'(?<![\w.])(\w+)\s*\.\s*(now|transaction)\s*\(')
AMB_RECV = re.compile(r'(?<![\w])((?:[A-Za-z_]\w*\.)*(?:ctx|app_context|context|app_ctx|state)\.db)\s*\.\s*(now|transaction)\s*\(')


# loco-rs `Authenticable` (D3822: drops `db` in B) and the finder every impl delegates to
TRAIT_FNS = {'find_by_api_key', 'find_by_claims_key'}
KNOWN = {'find_by_pid'}


def project_of(rel):
    p = rel.split(os.sep)
    return '/'.join(p[:2]) if p[0] in ('examples', 'loco-new') else p[0]


def load(root, paths, exts):
    files = []
    for p in paths:
        full = os.path.join(root, p)
        if os.path.isfile(full):
            files.append(full)
            continue
        for d, ds, fs in os.walk(full):
            ds[:] = [x for x in ds if x not in {'target', 'node_modules', '.git', 'dist'}]
            files += [os.path.join(d, f) for f in fs if f.endswith(exts)]
    out = []
    for f in sorted(files):
        try:
            text = open(f, encoding='utf-8').read()
        except (UnicodeDecodeError, OSError):
            continue
        if T.opens_many_dbs(text) and not f.endswith(('.md', '.mdx')):
            print(f'MULTI-DB-SKIP {os.path.relpath(f, root)}')
            continue
        for a, b in T.code_regions(f, text):
            out.append(dict(path=f, rel=os.path.relpath(f, root), text=text, a=a, b=b))
    return out


def body_span(text, close_paren, limit):
    """Span of the `{ .. }` after a fn signature, or None for a bodiless fn."""
    i = close_paren + 1
    while i < limit and text[i] not in '{;':
        i += 1
    if i >= limit or text[i] == ';':
        return None
    depth, j = 0, i
    while j < limit:
        c = text[j]
        if c == '"':
            j += 1
            while j < limit and text[j] != '"':
                j += 2 if text[j] == '\\' else 1
        elif c == '/' and text.startswith('//', j):
            while j < limit and text[j] != '\n':
                j += 1
            continue
        elif c == '{':
            depth += 1
        elif c == '}':
            depth -= 1
            if depth == 0:
                return i, j
        j += 1
    return None


def find_fns(reg):
    text, a, b = reg['text'], reg['a'], reg['b']
    frag = text[a:b]
    for m in FN.finditer(frag):
        op = m.end() - 1
        cl = T.match_paren(frag, op)
        if cl < 0:
            continue
        params = T.split_top(frag[op + 1:cl])
        last = params[-1].strip() if params else ''
        pm = re.match(r'^(?:mut\s+)?(\w+)\s*:\s*(.+)$', last, re.S)
        dbp = None
        if pm and T.DB_NAME.match(pm.group(1)) and re.search(r'\b(Db|Transaction|impl|Executor|E)\b', pm.group(2)):
            dbp = pm.group(1)
        bs = body_span(frag, cl, len(frag))
        yield dict(reg=reg, name=m.group(1), s=m.start(), op=op, cl=cl, params=params, db=dbp, body=bs)


def idents(frag, lo, hi, name):
    return [m.start() for m in re.finditer(r'(?<![\w.])' + re.escape(name) + r'\b', frag[lo:hi])]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('paths', nargs='+')
    ap.add_argument('--root', default='.')
    ap.add_argument('--index', default='skills/loco/orm-index.md')
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--area-depth', type=int, default=2)
    ap.add_argument('--list', action='store_true')
    ap.add_argument('--exts', default='.rs,.t,.md,.mdx')
    a = ap.parse_args()
    idx = os.path.join(a.root, a.index)
    terms = T.names_from_index(idx if os.path.exists(idx) else a.index)
    regs = load(a.root, a.paths, tuple(a.exts.split(',')))
    byproj = collections.defaultdict(list)
    for r in regs:
        byproj[project_of(r['rel'])].append(r)

    result = []  # (kind, rel, line, detail)
    edits = collections.defaultdict(list)  # path -> [(s,e,repl)]
    depth_hist = collections.Counter()

    for proj, rs in sorted(byproj.items()):
        fns = [f for r in rs for f in find_fns(r)]
        defs_by_name = collections.defaultdict(list)
        for f in fns:
            defs_by_name[f['name']].append(f)
        cand = {}
        for f in fns:
            if f['db'] and (f['body'] or f['name'] in TRAIT_FNS):
                cand[id(f)] = f
        # names that exist both with and without the db param -> collision
        coll = {n for n, fl in defs_by_name.items() if any(id(x) in cand for x in fl) and any(id(x) not in cand for x in fl)}
        for n in coll:
            for f in defs_by_name[n]:
                if id(f) in cand:
                    cand.pop(id(f))
                    result.append(('collision', f['reg']['rel'], 0, n))
        cand_names = lambda: {f['name'] for f in cand.values()}
        # fixpoint: drop candidates with a non-droppable use of the db name
        blocked = {}
        changed = True
        while changed:
            changed = False
            names = cand_names() | KNOWN
            for k, f in list(cand.items()):
                if not f['body']:
                    continue
                frag = f['reg']['text'][f['reg']['a']:f['reg']['b']]
                bs, be = f['body']
                uses = idents(frag, bs, be, f['db'])
                ok_uses = set()
                pat = re.compile(r'(?:\.|::|\b)(' + '|'.join(map(re.escape, sorted(terms | names, key=len, reverse=True))) + r')\s*(?:::<[^()]*>)?\s*\(')
                for m in pat.finditer(frag, bs, be):
                    op = m.end() - 1
                    cl = T.match_paren(frag, op)
                    if cl < 0:
                        continue
                    args = T.split_top(frag[op + 1:cl])
                    if not args:
                        continue
                    la = args[-1]
                    mm = T.BARE.match(la.strip())
                    if mm and (mm.group(1) or mm.group(2)) == f['db']:
                        li = frag.rfind(la, op, cl)
                        ok_uses.add(li + la.index(f['db']) - bs)
                for m in RECV.finditer(frag, bs, be):
                    if m.group(1) == f['db']:
                        ok_uses.add(m.start(1) - bs)
                bad = [u for u in uses if (u + 0) not in ok_uses]
                if bad:
                    line = frag.count('\n', 0, bs + bad[0]) + 1
                    blocked[k] = (f, line, re.sub(r'\s+',' ',frag[bs+bad[0]:bs+bad[0]+24]).strip())
                    del cand[k]
                    changed = True
        for k, (f, line, why) in blocked.items():
            result.append(('blocked', f['reg']['rel'], f['reg']['text'][:f['reg']['a']].count('\n') + line, f['name'] + '  <- ' + why))
        names = cand_names() | KNOWN | TRAIT_FNS
        # candidate fn definitions + cascade depth via call graph
        calls = collections.defaultdict(set)
        for f in cand.values():
            if not f['body']:
                continue
            frag = f['reg']['text'][f['reg']['a']:f['reg']['b']]
            bs, be = f['body']
            for m in re.finditer(r'(?:\.|::|\b)(' + '|'.join(map(re.escape, names or {'$^'})) + r')\s*\(', frag[bs:be]):
                calls[f['name']].add(m.group(1))
        memo = {}
        def depth(n, seen=()):
            if n in memo: return memo[n]
            if n in seen: return 1
            d = 1 + max([depth(c, seen + (n,)) for c in calls[n] if c != n] or [0])
            memo[n] = d; return d
        for n in names:
            depth_hist[depth(n)] += 1
        # edits: definitions
        for f in cand.values():
            reg = f['reg']; off = reg['a']; frag = reg['text'][off:reg['b']]
            params = f['params']
            keep = ','.join(params[:-1]).rstrip()
            line = reg['text'].count('\n', 0, off + f['s']) + 1
            result.append(('def', reg['rel'], line, f['name']))
            lastp = params[-1]
            inner = frag[f['op'] + 1:f['cl']]
            if len(params) == 1:
                new = ''
            else:
                new = ','.join(params[:-1]).rstrip()
                if inner.rstrip().endswith(',') or '\n' in inner[inner.rfind(lastp) + len(lastp):]:
                    new += ',' + inner[inner.rfind(lastp) + len(lastp):]
            edits[reg['path']].append((off + f['op'] + 1, off + f['cl'], new))
        # edits: `db.now()` / `db.transaction(` inside candidate bodies, `ctx.db.now()` anywhere
        for f in cand.values():
            if not f['body']:
                continue
            reg = f['reg']; off = reg['a']; frag = reg['text'][off:reg['b']]
            bs, be = f['body']
            for m in RECV.finditer(frag, bs, be):
                if m.group(1) == f['db']:
                    kind = 'now' if m.group(2) == 'now' else 'tx-open'
                    result.append((kind, reg['rel'], reg['text'].count('\n', 0, off + m.start(1)) + 1, m.group(2)))
                    edits[reg['path']].append((off + m.start(1), off + m.start(2), ''))
        for r in rs:
            off = r['a']; frag = r['text'][off:r['b']]
            for m in AMB_RECV.finditer(frag):
                kind = 'now' if m.group(2) == 'now' else 'tx-open'
                result.append((kind, r['rel'], r['text'].count('\n', 0, off + m.start(1)) + 1, m.group(2)))
                edits[r['path']].append((off + m.start(1), off + m.start(2), ''))
        # edits: call sites (any region of the project)
        if names:
            pat = re.compile(r'(?:\.|::|(?<![\w]))(' + '|'.join(map(re.escape, sorted(names, key=len, reverse=True))) + r')\s*\(')
            defstarts = {(id(f['reg']), f['op']) for f in fns}
            for r in rs:
                off = r['a']; frag = r['text'][off:r['b']]
                spans = T.tx_spans(frag)
                for m in pat.finditer(frag):
                    op = m.end() - 1
                    if (id(r), op) in defstarts:
                        continue
                    if re.search(r'\bfn\s+$', frag[max(0, m.start() - 6):m.start() + (1 if frag[m.start()] != '.' else 0)] if False else frag[max(0, m.start() - 4):m.start(1)]):
                        continue
                    cl = T.match_paren(frag, op)
                    if cl < 0:
                        continue
                    args = T.split_top(frag[op + 1:cl])
                    if not args:
                        continue
                    la = args[-1]
                    cls = T.classify(la, op, spans)
                    line = r['text'].count('\n', 0, off + m.start(1)) + 1
                    if cls is None:
                        continue  # not our executor shape: a different fn of the same name
                    inner = frag[op + 1:cl]
                    li = inner.rfind(la)
                    before = inner[:li].rstrip()
                    if before.endswith(','):
                        before = before[:-1]
                    if cls == 'tx-escape':
                        result.append(('tx-escape', r['rel'], line, m.group(1)))
                        continue
                    if cls == 'other':
                        result.append(('other-arg', r['rel'], line, f'{m.group(1)}({la.strip()})'))
                        continue
                    result.append(('call-' + cls, r['rel'], line, m.group(1)))
                    new = before.rstrip() if before.strip() else ''
                    tail = inner[li + len(la):]
                    if before.strip() and tail.strip() == '' and '\n' in tail:
                        new = before + ',' + tail
                    edits[r['path']].append((off + op + 1, off + cl, new))

    # report
    kinds = ['def', 'call-ambient', 'call-tx', 'call-param', 'now', 'tx-open', 'other-arg', 'tx-escape', 'blocked', 'collision']
    cnt = collections.defaultdict(collections.Counter)
    for k, rel, line, d in result:
        parts = rel.split(os.sep)
        area = '/'.join(parts[:a.area_depth]) if len(parts) > a.area_depth else '/'.join(parts[:-1])
        cnt[area][k] += 1
    print(f'{len(terms)} terminal names; mode={"APPLY" if a.apply else "dry-run"}')
    print(f'{"area":38}' + ''.join(f'{k:>12}' for k in kinds))
    tot = collections.Counter()
    for area in sorted(cnt):
        tot.update(cnt[area])
        print(f'{area:38}' + ''.join(f'{cnt[area][k]:>12}' for k in kinds))
    print(f'{"TOTAL":38}' + ''.join(f'{tot[k]:>12}' for k in kinds))
    print('cascade depth (1 = calls only terminals): ' + ', '.join(f'{d}:{n}' for d, n in sorted(depth_hist.items())))
    for k, rel, line, d in result:
        if k in ('other-arg', 'tx-escape', 'blocked', 'collision') or (a.list):
            print(f'{k.upper():12} {rel}:{line} {d}')
    if a.apply:
        for path, es in edits.items():
            text = open(path, encoding='utf-8').read()
            open(path, 'w', encoding='utf-8').write(T.apply_edits(text, es))


if __name__ == '__main__':
    main()

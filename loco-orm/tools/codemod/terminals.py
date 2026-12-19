#!/usr/bin/env python3
"""Step B codemod (D3822): terminals take no executor argument.

    Post::filter(..).first(&ctx.db)      ->  Post::filter(..).first()
    Post::create(new, &ctx.db)           ->  Post::create(new)
    db.transaction(async |tx| { x.first(tx) })   ->  x.first()      (the block scopes itself;
                                                     --tx-mode on: x.first().on(tx))
    Post::find(id, &replica)             ->  Post::find(id).on(&replica)

Resolution order of the new API: explicit `.on(..)` > `Db::scope` > process default >
Error::Configuration. A terminal is any method or associated fn whose last argument is an
executor. The names come from `--names` (default: the `skills/loco/orm-index.md` entries whose
last parameter is a `db`/`tx`), so the set follows the API.

Every site is classified by its last argument:

  ambient   `&ctx.db`, `&app_context.db`, `&boot.app_context.db`, `&self.ctx.db`: dropped.
            Handlers, workers, tasks, seeds and tests run inside the app's db scope.
  param     a bare `db` / `&db` that is not ctx.db: a function parameter or a local. Dropped:
            the app opens a Db::scope around its steps.
  tx        the closure parameter of the enclosing `transaction(async |tx| ..)`: dropped, the
            transaction block resolves it through scope (`--tx-mode on`: `.on(tx)` after the call).
  tx-escape the same name used after the closure ended, or the closure is not a
            `transaction(..)` call: `.on(arg)` after the call; the site is listed for a human.
  other     any other executor expression (`&replica`, `&other_db`): `.on(arg)` after the call, listed.

`.on(arg)` is inserted after the terminal's `)`, before the `.await`, for method and associated-fn
forms alike (`Post::find(id).on(&tx).await`). The argument is kept as written.

Default is a dry run that prints counts per area (`--area-depth` path parts);
nothing is written without `--apply`. Handles `.rs`, `.t` templates and the
fenced ```rust blocks of `.md`/`.mdx` files.

    python3 terminals.py --root /scratch/copy examples loco-new/base_template/src skills website
    python3 terminals.py --apply --root . examples
"""
import argparse
import collections
import os
import re
import sys

AMBIENT = re.compile(
    r'^&?\s*(?:[A-Za-z_][\w]*\.)*(?:ctx|app_context|context|app_ctx|state|ctx_ref)\.db$'
)
BARE = re.compile(r'^&\s*(?:\*\s*)?(?:mut\s+)?(\$?[A-Za-z_]\w*)$|^(\$?[A-Za-z_]\w*)$')
EXEC_LIKE = re.compile(r'^&?\s*(?:mut\s+)?(?:[A-Za-z_]\w*\.)*[A-Za-z_]*(?:db|tx|conn|pool|txn)\w*$', re.I)
TX_CLOSURE = re.compile(r'transaction(?:_with\w*)?\s*\(\s*(?:move\s+)?(?:async\s+)?(?:move\s+)?\|\s*(?:mut\s+)?(\w+)\s*(?::[^|]*)?\|')
DB_NAME = re.compile(r'^\$?(?:db|database|conn|connection|executor|exec|pool|[a-z_]*_db|db_[a-z_]*)$')
IDENT_ROLE_TX = {'tx', 'txn', 'trx', 'transaction'}


NOT_TERMINALS = {'connect', 'get'}
# Until CORE converts them (Graph::save/save_ref/save_saved, with_lock); `.save` cannot be told from a model's by name.
DEFERRED = {'save', 'save_ref', 'save_saved', 'with_lock'}


def names_from_index(path):
    out = set()
    pat = re.compile(r'^- (?:`fn` )?\*\*([a-z_0-9]+)\*\*`\((.*?)\)(?: ->|`|$)')
    for line in open(path, encoding='utf-8'):
        m = pat.match(line)
        if not m:
            continue
        params = [p.strip() for p in split_top(m.group(2))]
        if not params:
            continue
        last = params[-1]
        if re.match(r'^_?(db|tx|exec|executor)\s*:', last) and re.search(r':\s*&?\s*(E|Db|Transaction|impl)', last):
            out.add(m.group(1))
    # closure/callback tails (`each(db, f)`, `assert_*(db, fut)`) keep the executor first: not terminals here.
    # Not terminals: `Registry::connect(app, shard, db: Db)` takes the handle by value, and fixture
    # `Fixtures::get(label, db)` is a fixture API (unchanged by e9).
    return out - NOT_TERMINALS - DEFERRED


def split_top(s):
    """Split on top-level commas (not inside (), [], {}, <> or strings)."""
    parts, depth, cur, i, n = [], 0, [], 0, len(s)
    while i < n:
        c = s[i]
        if c == '"':
            j = i + 1
            while j < n and s[j] != '"':
                j += 2 if s[j] == '\\' else 1
            cur.append(s[i:j + 1]); i = j + 1; continue
        if c in '([{':
            depth += 1
        elif c in ')]}':
            depth -= 1
        elif c == '<' and i + 1 < n and s[i + 1] not in ' =':
            # generic only after `::` or an identifier; treat as depth for `Vec<A, B>`
            if i > 0 and (s[i - 1].isalnum() or s[i - 1] in '_:'):
                depth += 1
        elif c == '>' and depth > 0 and i > 0 and s[i - 1] != '-' and s[i - 1] != '=':
            # only close a generic we opened; a lone `>` comparison has depth 0 here
            pass
        if c == ',' and depth == 0:
            parts.append(''.join(cur)); cur = []
        else:
            cur.append(c)
        i += 1
    parts.append(''.join(cur))
    return [p for p in parts if p.strip() != '' or len(parts) == 1]


def match_paren(text, open_idx):
    """Index of the `)` matching text[open_idx] == '(' (strings / chars / comments skipped), or -1."""
    depth, i, n = 0, open_idx, len(text)
    while i < n:
        c = text[i]
        if c == '"':
            i += 1
            while i < n and text[i] != '"':
                i += 2 if text[i] == '\\' else 1
        elif c == '/' and text.startswith('//', i):
            while i < n and text[i] != '\n':
                i += 1
            continue
        elif c == '/' and text.startswith('/*', i):
            j = text.find('*/', i + 2)
            i = n if j < 0 else j + 1
        elif c == '(':
            depth += 1
        elif c == ')':
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return -1


def match_brace_span(text, start):
    """Span (start, end) of the call text[start..] `(..)` for a transaction( ... )."""
    p = text.find('(', start)
    if p < 0:
        return None
    e = match_paren(text, p)
    return (p, e) if e > 0 else None


def tx_spans(text):
    """[(open, close, closure_param)] for every `transaction(async |tx| ..)` call."""
    spans = []
    for m in TX_CLOSURE.finditer(text):
        sp = match_brace_span(text, m.start())
        if sp and sp[1] > 0:
            spans.append((sp[0], sp[1], m.group(1)))
    return spans


def classify(arg, pos, spans):
    a = arg.strip()
    if AMBIENT.match(a):
        return 'ambient'
    m = BARE.match(a)
    ident = (m.group(1) or m.group(2)) if m else None
    if ident:
        inner = [s for s in spans if s[0] < pos < s[1] and s[2] == ident]
        if inner:
            return 'tx'
        if ident in IDENT_ROLE_TX or any(s[2] == ident for s in spans):
            return 'tx-escape'
        if DB_NAME.match(ident):
            return 'param'
        return None
    if EXEC_LIKE.match(a):
        return 'other'
    return None


def find_sites(text, names):
    """Yield (name_start, open_paren, close_paren, args, form) for terminal call sites."""
    pat = re.compile(r'(?:\.|::)\s*(' + '|'.join(sorted(map(re.escape, names), key=len, reverse=True)) + r')\s*(?:::<[^()]*>)?\s*\(')
    for m in pat.finditer(text):
        op = m.end() - 1
        cl = match_paren(text, op)
        if cl < 0:
            continue
        inner = text[op + 1:cl]
        args = split_top(inner)
        if not args or not args[-1].strip():
            continue
        yield m.start(1), op, cl, args, m.group(1)


def rewrite_text(text, names, tx_mode, report, fname, line_of):
    spans = tx_spans(text)
    edits = []  # (start, end, replacement)
    for ns, op, cl, args, name in find_sites(text, names):
        last = args[-1]
        cls = classify(last, op, spans)
        if cls is None:
            continue
        inner = text[op + 1:cl]
        # position of the last arg inside `inner`, including the comma before it
        li = inner.rfind(last)
        before = inner[:li].rstrip()
        if before.endswith(','):
            before = before[:-1]
        had_other_args = bool(before.strip())
        report.append((cls, fname, line_of(ns), name, last.strip()))
        if cls in ('ambient', 'param') or (cls == 'tx' and tx_mode == 'drop'):
            # the scope (Db::scope, or the transaction closure) supplies the executor
            new_inner = before.rstrip() if had_other_args else ''
            if had_other_args and inner[li + len(last):].strip() == '' and '\n' in inner[li + len(last):]:
                new_inner = before + ',' + inner[li + len(last):]
            edits.append((op + 1, cl, new_inner))
        else:
            # explicit executor (tx with --tx-mode on, tx-escape, other): `.on(arg)` goes after the
            # terminal's `)`, before the `.await` (`Post::find(id).on(&tx).await`), so method and
            # associated-fn forms are handled alike. The argument is kept as written.
            edits.append((op + 1, cl, before.rstrip() if had_other_args else ''))
            edits.append((cl + 1, cl + 1, f'.on({last.strip()})'))
    return edits


def apply_edits(text, edits):
    out, pos = [], 0
    for s, e, r in sorted(edits, key=lambda x: (x[0], x[1])):
        if s < pos:
            continue
        out.append(text[pos:s]); out.append(r); pos = e
    out.append(text[pos:])
    return ''.join(out)


def code_regions(path, text):
    """(start, end) regions of Rust code in the file: the whole file, or fenced rust blocks of markdown."""
    if path.endswith(('.md', '.mdx')):
        regs = []
        for m in re.finditer(r'^```+\s*(?:rust|rs)[^\n]*\n(.*?)^```', text, re.S | re.M):
            regs.append((m.start(1), m.end(1)))
        # inline samples such as `post.change().set(..)` stay prose: not rewritten
        return regs
    return [(0, len(text))]


def process_file(path, rel, names, apply, tx_mode, report):
    try:
        text = open(path, encoding='utf-8').read()
    except (UnicodeDecodeError, OSError):
        return False
    if opens_many_dbs(text) and not path.endswith(('.md', '.mdx')) and rel not in FORCE_MULTI_DB:
        MULTI_DB.append(rel)
        return False
    starts = [0] + [m.end() for m in re.finditer('\n', text)]
    import bisect
    line_of = lambda off: bisect.bisect_right(starts, off)
    all_edits = []
    for a, b in code_regions(path, text):
        frag = text[a:b]
        fl = lambda off, a=a: line_of(a + off)
        for s, e, r in rewrite_text(frag, names, tx_mode, report, rel, fl):
            all_edits.append((a + s, a + e, r))
    if apply and all_edits:
        open(path, 'w', encoding='utf-8').write(apply_edits(text, all_edits))
    return bool(all_edits)


MULTI_DB = []
FORCE_MULTI_DB = set()


def opens_many_dbs(text):
    """D3822: a file that opens more than one `Db` (replicas, sharding) keeps its explicit executors."""
    return len(re.findall(r'\bDb::connect(?:_with)?\s*\(|\.connect_with\s*\(', text)) > 1


def area_of(rel, depth):
    parts = rel.split(os.sep)
    return '/'.join(parts[:depth]) if len(parts) > depth else '/'.join(parts[:-1]) or '.'


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('paths', nargs='+', help='files or directories under --root')
    ap.add_argument('--root', default='.')
    ap.add_argument('--names', help='file with one terminal name per line (default: derived from --index)')
    ap.add_argument('--index', default='skills/loco/orm-index.md')
    ap.add_argument('--apply', action='store_true', help='write the rewrites (default: dry run)')
    ap.add_argument('--tx-mode', choices=['on', 'drop'], default='drop', help="tx sites: drop the arg (default; the transaction block scopes itself) or `.on(tx)`")
    ap.add_argument('--force-multi-db', nargs='*', default=[], help='files (relative to --root) that open several Dbs but whose terminals all use one handle: process them anyway')
    ap.add_argument('--area-depth', type=int, default=2)
    ap.add_argument('--list', action='store_true', help='print every site, not only the counts')
    ap.add_argument('--exts', default='.rs,.t,.md,.mdx')
    a = ap.parse_args()
    FORCE_MULTI_DB.update(a.force_multi_db)

    if a.names:
        names = {l.strip() for l in open(a.names) if l.strip()}
    else:
        names = names_from_index(os.path.join(a.root, a.index) if not os.path.isabs(a.index) and os.path.exists(os.path.join(a.root, a.index)) else a.index)
    if not names:
        sys.exit('no terminal names (pass --names or --index)')
    exts = tuple(a.exts.split(','))
    skip = {'target', 'node_modules', '.git', 'dist'}
    report, changed = [], 0
    for p in a.paths:
        full = os.path.join(a.root, p)
        files = []
        if os.path.isfile(full):
            files = [full]
        else:
            for d, ds, fs in os.walk(full):
                ds[:] = [x for x in ds if x not in skip]
                files += [os.path.join(d, f) for f in fs if f.endswith(exts)]
        for f in sorted(files):
            changed += process_file(f, os.path.relpath(f, a.root), names, a.apply, a.tx_mode, report)

    counts = collections.defaultdict(lambda: collections.Counter())
    for cls, rel, line, name, arg in report:
        counts[area_of(rel, a.area_depth)][cls] += 1
    classes = ['ambient', 'tx', 'param', 'other', 'tx-escape', 'unhandled']
    print(f'{len(names)} terminal names; {len(report)} sites; mode={"APPLY" if a.apply else "dry-run"}')
    print(f'{"area":42}' + ''.join(f'{c:>10}' for c in classes) + f'{"total":>8}')
    tot = collections.Counter()
    for area in sorted(counts):
        c = counts[area]; tot.update(c)
        print(f'{area:42}' + ''.join(f'{c[k]:>10}' for k in classes) + f'{sum(c.values()):>8}')
    print(f'{"TOTAL":42}' + ''.join(f'{tot[k]:>10}' for k in classes) + f'{sum(tot.values()):>8}')
    if a.list or True:
        for cls, rel, line, name, arg in report:
            if cls in ('other', 'tx-escape', 'unhandled') or (a.list and cls != 'ambient'):
                print(f'{cls.upper():10} {rel}:{line} .{name}({arg.strip()})')
    for rel in MULTI_DB:
        print(f'MULTI-DB-SKIP {rel}')
    if a.list:
        for cls, rel, line, name, arg in report:
            if cls == 'ambient':
                print(f'AMBIENT    {rel}:{line} .{name}({arg.strip()})')


if __name__ == '__main__':
    main()

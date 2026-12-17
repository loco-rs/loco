#!/usr/bin/env python3
"""Rewrite per-field builder/changeset setters to the generic `.set(..)` form.

Compiler-driven: it reads E0599 errors ("no method `title` on `Build<Post>`" or
"on `PostChangeset<..>`") and rewrites each error site plus the setter links
that follow it in the same chain:

    Post::new().title("a").body("b")   ->  Post::new().set(Post::title, "a").set(Post::body, "b")
    pic.change().imageable(x)          ->  pic.change().set_morph(Picture::imageable, x)

Usage (see README.md next to this file):

    setters.py --dump DUMP --json CARGO_JSON_LOG [--fallback] [--report]
    setters.py --dump DUMP --doctest RUSTDOC_TEXT_LOG [--fallback] [--report]

--report      list what would change and every unhandled site (file:line reason); write nothing
--fallback    a model missing from DUMP gets the plain `.set(Model::method, ..)` form (reported)

Apply each log exactly once: offsets come from the log, so a second run on the
same log edits already-rewritten text. Rebuild, then run again on the new log.
"""
import argparse, collections, json, re, sys

ap = argparse.ArgumentParser()
ap.add_argument('--dump', required=True)
src = ap.add_mutually_exclusive_group(required=True)
src.add_argument('--json')
src.add_argument('--doctest')
ap.add_argument('--fallback', action='store_true')
ap.add_argument('--report', action='store_true')
args = ap.parse_args()

dump = collections.defaultdict(set)
for line in open(args.dump):
    parts = line.split()
    if len(parts) == 4:
        m, meth, kind, tgt = parts
        dump[(m, meth.replace('r#', ''))].add((kind, tgt))

# Methods that end a setter chain (never rewritten by chain-following).
BUILD = {'set', 'set_morph', 'set_decimal', 'set_some', 'context', 'skip_validation', 'will_change',
         'create', 'create_saved', 'insert', 'validate', 'validate_with', 'update', 'save', 'compose',
         'lock_version'}
# With --fallback, chain links on models missing from the dump are assumed to be setters
# unless they look like builder options.
NOT_SETTER = re.compile(r'^(?:(?:expect|with|without|on|skip|validate)_\w*|touch|no_touch|validate|lock|returning|update|create'
                        r'|insert|save|set|run|new_record|unsaved|all|within|get|map|related|first|count|reload|has_changes_to_save|attribute_change)$')
KNOWN = {k for k in dump}
FN = {'plain': 'set', 'morph': 'set_morph', 'decimal': 'set_decimal'}


def close_paren(b, i):
    """Index of the `)` closing the call whose `(` is just before `i` (string/char aware)."""
    depth = 1
    n = len(b)
    while i < n:
        c = b[i]
        if c == '"':
            i += 1
            while i < n and b[i] != '"':
                i += 2 if b[i] == '\\' else 1
        elif c == "'" and i + 2 < n and (b[i + 2] == "'" or (b[i + 1] == '\\' and i + 3 < n and b[i + 3] == "'")):
            i += 3 if b[i + 2] == "'" else 4
            continue
        elif c == '(':
            depth += 1
        elif c == ')':
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return None


def resolve(model, meth, text):
    kinds = dump.get((model, meth))
    if not kinds:
        return None
    if len(kinds) > 1:
        ks = ({k for k in kinds if k[0] != 'decimal'} if 'transient(decimal' not in text
              else {k for k in kinds if k[0] == 'decimal'})
        if len(ks) > 1:
            ks = {k for k in ks if re.search(r'pub\s+(?:r#)?' + k[1] + r'\s*:', text)}
            if len({k[1] for k in ks}) == 1 and len(ks) > 1:
                ks = {next(iter(ks))}
        if len(ks) != 1:
            return None
        kinds = ks
    return next(iter(kinds))


def model_of(ty):
    if 'Build<' in ty:
        inner = ty[ty.index('Build<') + 6:-1]
    else:
        g = re.match(r'(?:.*::)?(\w+)Changeset<', ty)
        if not g:
            return None
        inner = g.group(1)
    return re.sub(r'<.*', '', inner).split('::')[-1]


edits = collections.defaultdict(dict)
unresolved = []


def spell(model, text, start):
    """The name the file uses for `model`: an alias (`use ..::Post as P`, `type P = Post`)
    or the receiver of the nearest preceding `X::new(` when `model` itself is not in scope."""
    if re.search(r'\b' + model + r'\b', text.replace('::' + model, '')):
        return model
    a = re.search(r'(?:\b' + model + r'\s+as\s+(\w+)|type\s+(\w+)\s*=\s*[\w:]*\b' + model + r'\b)', text)
    if a:
        return a.group(1) or a.group(2)
    found = re.findall(r'(\w+)::new(?:_from)?\(', text[:start][-1500:])
    return found[-1] if found else model


def site(f, ln, model, meth, text, start, chain_re):
    model = spell(model, text, start)
    r = resolve(model, meth, text)
    if not r and args.fallback and not NOT_SETTER.match(meth):
        r = ('plain', meth)
        unresolved.append((f, ln, model, meth, 'fallback'))
    if not r:
        unresolved.append((f, ln, model, meth, 'nodump'))
        return
    end = start + len(meth)
    edits[f][start] = (end, meth, f"{FN[r[0]]}({model}::{r[1]}, ", ln)
    pos = end + 1
    while True:
        cp = close_paren(text, pos)
        if cp is None:
            break
        mm2 = chain_re.match(text, cp + 1)
        if not mm2 or mm2.group(1) in BUILD:
            break
        r2 = resolve(model, mm2.group(1).replace('r#', ''), text)
        if not r2 and args.fallback and (model, mm2.group(1)) not in KNOWN and not NOT_SETTER.match(mm2.group(1)):
            r2 = ('plain', mm2.group(1).replace('r#', ''))
        if not r2:
            break
        edits[f][mm2.start(1)] = (mm2.end(1), mm2.group(1), f"{FN[r2[0]]}({model}::{r2[1]}, ", ln)
        pos = mm2.end()


E0599 = re.compile(r"(?:no method named `([^`]+)` found for (?:struct|enum) `(.+)` in the current scope"
                   r"|the method `([^`]+)` exists for struct `(.+)`, but)")
LABEL = re.compile(r'(?:method not found in|method cannot be called on) `(.+)`')

if args.json:
    # Byte offsets: read files as latin-1 so str offsets equal byte offsets.
    chain = re.compile(r'\s*\.((?:r#)?\w+)\(')
    for line in open(args.json):
        try:
            j = json.loads(line)
        except Exception:
            continue
        if j.get('reason') != 'compiler-message':
            continue
        msg = j['message']
        if not msg.get('code') or msg['code'].get('code') != 'E0599':
            continue
        mm = E0599.search(msg['message'])
        if not mm:
            continue
        meth, ty = (mm.group(1), mm.group(2)) if mm.group(1) else (mm.group(3), mm.group(4))
        span = [s for s in msg['spans'] if s['is_primary']][0]
        f, ln = span['file_name'], span['line_start']
        text = open(f, 'rb').read().decode('latin-1')
        lm = LABEL.search(span.get('label') or '')
        if lm:
            ty = lm.group(1)
        elif 'Build<M>' in ty:
            found = re.findall(r'(\w+)::new(?:_from)?\(', text[:span['byte_start']][-1500:])
            if found:
                ty = 'Build<' + found[-1] + '>'
        model = model_of(ty)
        if not model:
            continue
        if span.get('expansion'):
            unresolved.append((f, ln, model, meth, 'macro (fix by hand: use $Model::col)'))
            continue
        site(f, ln, model, meth, text, span['byte_start'], chain)
    enc = 'latin-1'
else:
    # rustdoc's text output: `--> file:line:col`, then the displayed source line.
    # Displayed lines drop the hidden `# ` prefix and may sit inside a `| |` gutter.
    chain = re.compile(r'\s*(?:///?\s*|#\s*)?\.((?:r#)?\w+)\(')
    lines = open(args.doctest).read().split('\n')
    G = lambda x: re.sub(r'^[\s|_/\\]*', '', x).strip()

    def hidden(x):
        m3 = re.match(r'(\s*# ?)', x)
        s = x.lstrip()
        return len(m3.group(1)) if m3 and s.startswith('#') and not s.startswith(('#[', '#!')) else 0

    i = 0
    while i < len(lines):
        m = re.match(r"error\[E0599\]: " + E0599.pattern, lines[i])
        if not m:
            i += 1
            continue
        meth = m.group(1) or m.group(3)
        loc = re.match(r"\s*--> (.+):(\d+):(\d+)", lines[i + 1])
        if not loc:
            i += 1
            continue
        f, ln, col = loc.group(1), int(loc.group(2)), int(loc.group(3))
        srcline = ty = None
        for k in range(i + 2, min(i + 12, len(lines))):
            sm = re.match(r'\s*%d \| (.*)$' % ln, lines[k])
            if sm:
                srcline = sm.group(1)
                break
        for k in range(i + 2, min(i + 12, len(lines))):
            lm = LABEL.search(lines[k])
            if lm:
                ty = lm.group(1)
                break
        i += 2
        if not ty:
            unresolved.append((f, ln, '?', meth, 'nolabel'))
            continue
        model = model_of(ty)
        if not model:
            unresolved.append((f, ln, '?', meth, 'type ' + ty))
            continue
        text = open(f).read()
        starts = [0] + [mm.end() for mm in re.finditer('\n', text)]
        flines = text.split('\n')
        cands = []
        for jx in range(max(0, ln - 6), min(len(flines), ln + 5)):
            if srcline is None:
                break
            p = hidden(flines[jx])
            if flines[jx].rstrip() == srcline.rstrip() or G(flines[jx][p:]) == G(srcline):
                cands.append((jx, p))
        if not cands:
            unresolved.append((f, ln, model, meth, 'noline'))
            continue
        jx, p = min(cands, key=lambda c: abs(c[0] - (ln - 1)))
        site(f, ln, model, meth, text, starts[jx] + col - 1 + p, chain)
    enc = 'utf-8'

n = 0
for f, es in edits.items():
    t = open(f, 'rb').read().decode(enc)
    for start in sorted(es, reverse=True):
        end, meth, repl, ln = es[start]
        if t[start:end].replace('r#', '') != meth.replace('r#', '') or t[end:end + 1] != '(':
            unresolved.append((f, ln, '', meth, 'shape (already rewritten? apply each log once)'))
            continue
        if args.report:
            print(f'{f}:{ln} .{meth}( -> .{repl}')
        t = t[:start] + repl + t[end + 1:]
        n += 1
    if not args.report:
        open(f, 'wb').write(t.encode(enc))
print(('would rewrite' if args.report else 'rewrote'), n, 'sites in', len(edits), 'files')
for u in unresolved:
    print('UNHANDLED %s:%s %s.%s %s' % u)

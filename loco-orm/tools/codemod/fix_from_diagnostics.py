#!/usr/bin/env python3
"""Compiler-guided follow-up to terminals.py.

Feed it `cargo build --message-format=json` output. Three repairs, all driven
by rustc's own span for the call:

  extra   `m(.., EXEC)` that no longer takes the executor -> `m(..).on(EXEC)`
          (also the first-arg form `each(EXEC, closure)`)
  restore `m()` / `m(x)` that still takes the executor      -> original args,
          read back from the pre-codemod commit (--base REV). The method names
          are listed so they can be added to DEFERRED in terminals.py.
Usage: fix_from_diagnostics.py DIAG.json --base REV [--dry]
"""
import json, re, subprocess, sys, collections

EXEC_TY = re.compile(r'`&?(?:loco_orm::)?(?:Db|Routed|Savepoint|Transaction|Cached|E|impl Executor|&impl Executor)\b')
BARE = re.compile(r'^&\s*(?:\*\s*)?(?:mut\s+)?[A-Za-z_]\w*(?:\.preventing_writes\(\))?$|^[A-Za-z_]\w*$')

def find_call(b, pos):
    """From method-name start `pos`, return (open, close, [(s,e) arg spans])."""
    i = b.index(b'(', pos)
    # skip turbofish ::<..> between name and (
    depth, args, start, j = 0, [], i + 1, i
    while True:
        j += 1
        c = b[j:j+1]
        if c in b'([{': depth += 1
        elif c in b')]}':
            if depth == 0:
                if b[start:j].strip(): args.append((start, j))
                return i, j, args
            depth -= 1
        elif c == b'"':
            j += 1
            while b[j:j+1] != b'"':
                if b[j:j+1] == b'\\': j += 1
                j += 1
        elif c == b',' and depth == 0:
            args.append((start, j)); start = j + 1
        elif c == b'|' and depth == 0 and False: pass

def main():
    diag, base, dry = sys.argv[1], None, '--dry' in sys.argv
    if '--base' in sys.argv: base = sys.argv[sys.argv.index('--base') + 1]
    extra, restore = collections.defaultdict(dict), collections.defaultdict(dict)
    for l in open(diag):
        try: d = json.loads(l)
        except Exception: continue
        if d.get('reason') != 'compiler-message': continue
        m = d['message']
        if m['level'] != 'error': continue
        msg = m['message']
        if not re.match(r'this (method|function) takes', msg): continue
        p = [s for s in m['spans'] if s['is_primary']]
        if not p: continue
        p = p[0]
        lab = ' '.join(s['label'] or '' for s in m['spans'] if not s['is_primary'])
        key = (p['byte_start'])
        if 'unexpected argument' in lab:
            extra[p['file_name']][key] = (lab, p['line_start'])
        elif 'is missing' in lab:
            restore[p['file_name']][key] = (lab, p['line_start'])
    names = collections.Counter(); skipped = []
    for f in set(extra) | set(restore):
        b = open(f, 'rb').read()
        old = None
        edits = []  # (start, end, replacement)
        for pos, (lab, ln) in extra[f].items():
            o, c, args = find_call(b, pos)
            txt = [b[s:e].decode().strip() for s, e in args]
            idx = None
            mm = re.search(r'argument #(\d+)', lab)
            if EXEC_TY.search(lab):
                idx = int(mm.group(1)) - 1 if mm else len(args) - 1
            elif mm and txt and BARE.match(txt[0]) and re.match(r'^&?\s*(db|e|ex|tx|conn|c|admin|later|h|sp)\w*$', txt[0].lstrip('& ')):
                idx = 0
            if idx is None or idx < 0 or idx >= len(args):
                skipped.append((f, ln, lab)); continue
            ex = txt[idx]
            rest = [t for i, t in enumerate(txt) if i != idx]
            nm = b[pos:o].decode()
            edits.append((o + 1, c + 1, ', '.join(rest) + ').on(' + ex + ')'))
        for pos, (lab, ln) in restore[f].items():
            if base is None: continue
            if old is None:
                old = subprocess.run(['git', 'show', f'{base}:{f}'], capture_output=True).stdout
            mt = re.match(rb'(?:[A-Za-z_]\w*::)*([A-Za-z_]\w*)', b[pos:])
            if not mt: skipped.append((f, ln, 'noname')); continue
            nm = mt.group(1)
            if b[pos:pos+len(mt.group(0))] != nm and False: pass
            olines = old.split(b'\n')
            if ln > len(olines): skipped.append((f, ln, 'no-base')); continue
            ol = olines[ln - 1]
            nl = b.split(b'\n')[ln - 1]
            k = nl.count(nm + b'(', 0, max(0, nl.find(b'\n')) or None)
            # which occurrence on the new line is ours
            lstart = b.rfind(b'\n', 0, pos) + 1
            occ = b[lstart:pos].count(nm + b'(')
            ms = [m.start() for m in re.finditer(re.escape(nm) + rb'\s*(?:::<[^>]*>)?\(', ol)]
            if occ >= len(ms): skipped.append((f, ln, 'no-old ' + nm.decode())); continue
            o2, c2, a2 = find_call(ol, ms[occ])
            o, c, _ = find_call(b, pos)
            edits.append((o + 1, c + 1, ol[o2 + 1:c2 + 1].decode()))
            names[nm.decode()] += 1
        for s, e, r in sorted(set(edits), reverse=True):
            b = b[:s] + r.encode() + b[e:]
        if not dry: open(f, 'wb').write(b)
    print('edits applied to', len(set(extra) | set(restore)), 'files; restore names:', dict(names))
    for s in skipped[:60]: print('SKIP', s)
    print(len(skipped), 'skipped')
main()

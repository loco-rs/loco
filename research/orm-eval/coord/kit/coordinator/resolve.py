"""Resolve append-style conflicts: keep ours, then theirs' lines not already in ours.
Usage: resolve.py FILE [--strip-prefix 'RACY = {']"""
import re, sys
p = sys.argv[1]
strip = sys.argv[sys.argv.index('--strip-prefix') + 1] if '--strip-prefix' in sys.argv else None
s = open(p).read()
def fix(m):
    ours, theirs = m.group(1), m.group(2)
    have = set(l.strip() for l in ours.splitlines() if l.strip())
    out = []
    for l in theirs.splitlines(True):
        if l.strip() and l.strip() in have:
            continue
        if strip and l.startswith(strip):
            l = ' ' * len(strip) + l[len(strip):]
        out.append(l)
    return ours + ''.join(out)
s = re.sub(r'<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n', fix, s, flags=re.S)
open(p, 'w').write(s)

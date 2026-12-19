import sys, re, glob
# usage: flip.py DECISION DIALECTS(comma or -) id1 id2 ...
decision, dialects, *ids = sys.argv[1:]
want = set(ids)
n = 0
for f in glob.glob("/home/user/loco/loco-orm-conformance/manifest/**/*.toml", recursive=True):
    t = open(f).read()
    if not any(i in t for i in want): continue
    blocks = re.split(r'(?m)^(?=\[\[test\]\])', t)
    out = []
    for b in blocks:
        m = re.search(r'(?m)^id = "([^"]+)"', b)
        if m and m.group(1) in want:
            b = re.sub(r'(?m)^status = ".*"$', 'status = "port"', b)
            b = re.sub(r'(?m)^decision = ".*"\n', '', b)
            b = re.sub(r'(?m)^dialects = .*\n', '', b)
            extra = f'decision = "{decision}"\n'
            if dialects != '-':
                extra += 'dialects = [' + ', '.join(f'"{d}"' for d in dialects.split(',')) + ']\n'
            b = re.sub(r'(?m)^(status = "port"\n)', r'\1' + extra, b)
            want.discard(m.group(1)); n += 1
        out.append(b)
    open(f, 'w').write(''.join(out))
print("flipped", n, "missing", sorted(want))

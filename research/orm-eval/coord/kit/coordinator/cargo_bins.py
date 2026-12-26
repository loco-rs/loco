"""Resolve a conflicted corpus Cargo.toml: keep both sides, then drop [[bin]] blocks whose name already appeared."""
import re, sys
p = sys.argv[1]
s = open(p).read()
s = re.sub(r'^(<<<<<<<|=======|>>>>>>>)[^\n]*\n', '', s, flags=re.M)
seen, out = set(), []
for chunk in re.split(r'\n(?=\[)', s):
    m = re.match(r'\[\[bin\]\]\s*\nname = "([^"]+)"', chunk)
    if m:
        if m.group(1) in seen:
            continue
        seen.add(m.group(1))
    out.append(chunk.rstrip('\n') + '\n')
open(p, 'w').write('\n'.join(out))

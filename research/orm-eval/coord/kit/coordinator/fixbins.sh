#!/bin/bash
# Resolve and normalise loco-orm-corpus/Cargo.toml: markers out, missing [[bin]] headers back, duplicate bins dropped.
K=$(dirname "$0"); F=loco-orm-corpus/Cargo.toml
python3 - "$F" <<'PY'
import re, sys
p = sys.argv[1]; s = open(p).read()
s = re.sub(r'^(<<<<<<<|=======|>>>>>>>)[^\n]*\n', '', s, flags=re.M)
s = re.sub(r'(\npath = "[^"]+"\n)(name = )', r'\1\n[[bin]]\n\2', s)
open(p, 'w').write(s)
PY
python3 "$K/cargo_bins.py" "$F"
python3 -c "import tomllib;d=tomllib.load(open('$F','rb'));n=[b['name'] for b in d['bin']];assert len(n)==len(set(n)),'dup';print('bins',len(n))"

#!/usr/bin/env python3
"""KPI 3 audit sampler: seeded 10% sample of all na(Rxx) manifest rows.
Usage: kpi3_sample.py [seed] > sample.json ; prints rows with Rails test body."""
import tomllib, glob, json, random, re, sys, os
SEED = int(sys.argv[1]) if len(sys.argv) > 1 else 20261209
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '../../../..'))
MAN = f'{ROOT}/loco-orm-conformance/manifest'
RAILS = os.environ.get('RAILS_TESTS', '/home/user/orm-ext/rails-8.1.4.1/activerecord/test/cases')
rows = []
for f in sorted(glob.glob(f'{MAN}/**/*.toml', recursive=True)):
    try: d = tomllib.load(open(f, 'rb'))
    except Exception: continue
    for t in d.get('test', []):
        if re.match(r'na\(R\d+\)', t.get('status', '')):
            t['_file'] = os.path.relpath(f, MAN); rows.append(t)
rows.sort(key=lambda t: t['id'])
random.Random(SEED).shuffle(rows)
sample = rows[: round(len(rows) * 0.10)]
def body(src):
    p, ln = src.rsplit(':', 1); ln = int(ln)
    try: L = open(f'{RAILS}/{p}').read().split('\n')
    except Exception: return ''
    ind = len(L[ln-1]) - len(L[ln-1].lstrip()); out = [L[ln-1]]
    for l in L[ln:]:
        out.append(l)
        if l.strip() and len(l) - len(l.lstrip()) == ind and l.strip().startswith('end'): break
        if len(out) > 60: break
    return '\n'.join(out)
res = [dict(id=t['id'], file=t['_file'], src=t['src'], status=t['status'], decision=t.get('decision'), tags=t.get('tags', []), body=body(t['src'])) for t in sample]
json.dump(dict(seed=SEED, population=len(rows), sample=res), sys.stdout, indent=1)

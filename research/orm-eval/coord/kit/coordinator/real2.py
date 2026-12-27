import sys,collections,re,json,os
import os; sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'../../../../../scripts/orm')); import ormlib as o
V=sys.argv[1]
rows=[r for r in o.load_manifest() if r['scope']=='in']
R=o.load_results(V,suite='conformance')
rs=collections.defaultdict(set)  # id -> dialects Rails skipped
for f in os.listdir(V):
    m=re.match(r'oracle-conformance-(sqlite|postgres)',f)
    if m:
        for r in o.read_jsonl(os.path.join(V,f)):
            if r.get('rails_skipped'): rs[r['id']].add(m.group(1))
def get(d,i):
    vals=[run.get(i) for run in R.get(d,[]) if run.get(i) is not None]
    if not vals: return 'notrun'
    if all(v=='ok' for v in vals): return 'pass'
    if any(v=='FAILED' for v in vals): return 'fail'
    return 'skip'
tot=collections.Counter(); ex=collections.defaultdict(list)
for r in rows:
    s=r['status']; i=r['id']
    if s.startswith('na'): k='na'
    elif s.startswith('deferred'): k='deferred'
    else:
        d=r.get('dialects') or (['postgres'] if 'postgresql' in i else ['sqlite'] if 'sqlite3' in i else ['sqlite','postgres'])
        if s=='compile-fail': d=['sqlite']
        need=[x for x in d if x not in rs[i]] or d
        res={x:get(x,i) for x in need}; v=set(res.values())
        if v=={'pass'}: k='pass'
        elif 'fail' in v: k='fail'
        elif v=={'notrun'}: k='notrun'
        elif 'skip' in v and 'fail' not in v: k='skip-only'
        else: k='partial:'+str(sorted(res.items()))
    tot[k if not k.startswith('partial') else 'partial']+=1; ex[k if not k.startswith('partial') else 'partial'].append((i,r.get('shard')))
for k,v in sorted(tot.items()): print(f'{v:6} {k}')
print(sum(tot.values()))
json.dump(ex,open(os.environ.get('REAL2_OUT','real2-ex.json'),'w'))

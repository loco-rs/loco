import json,sys,re,collections
def load(p):
    d=json.load(open(p)); ft=d['ftbl']; out=collections.Counter(); byt=collections.Counter()
    for pp in d['pps']:
        fs=[ft[i] for i in pp['fs']]
        # classify: first frame (from allocation point upward) in loco-orm / sqlx / bench
        site=None
        for f in fs:
            m=re.search(r'(loco_orm::[\w:<>, ]+|sqlx_[a-z]+::[\w:<>, ]+|loco_orm_eval_bench::[\w:<>]+)',f)
            if m and 'alloc::' not in f.split(': ')[1][:7]:
                site=m.group(1)[:90]; break
        if site is None: site='other: '+(fs[1] if len(fs)>1 else fs[0])[:90]
        out[site]+=pp['tbk']; byt[site]+=pp['tb']
    return out,byt
op,it=sys.argv[1],int(sys.argv[2])
a,ab=load(f'dh_{op}_{it}.json'); b,bb=load(f'dh_{op}_0.json')
rows=[]
for k in a:
    n=(a[k]-b.get(k,0))/it
    if n>0.4: rows.append((n,(ab[k]-bb.get(k,0))/it,k))
rows.sort(reverse=True)
tot=sum(r[0] for r in rows)
print(op,'blocks/op',round(tot,1))
for n,by,k in rows[:16]: print(f'{n:8.1f} {by:9.0f}B  {k}')

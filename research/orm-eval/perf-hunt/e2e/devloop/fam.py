import re,sys,collections
f=sys.argv[1]
fn=collections.Counter(); cur=None;n=0
dre=re.compile(r'^define .*?@("?)([^\s(]+)\1\(')
for l in open(f,errors='replace'):
    if l.startswith('define '):
        m=dre.match(l); cur=m.group(2) if m else '?'; n=1; continue
    if cur is not None:
        n+=1
        if l.startswith('}'): fn[cur]+=n; cur=None
def idents(s,i):
    out=[]
    while True:
        m=re.compile(r'(\d+)').search(s,i)
        if not m: break
        k=int(m.group(1)); a=m.end()
        if a+k>len(s): break
        out.append(s[a:a+k]); i=a+k
    return out
fam=collections.defaultdict(lambda:[0,0])
for s,n in fn.items():
    i=s.find('8loco_orm')
    if i<0: continue
    ids=idents(s,i+1)  # first is loco_orm? starts after '8'
    # ids[0]='loco_orm'
    if len(ids)<2: continue
    mod=ids[1]
    fnn=next((x for x in ids[2:] if x and x[0].islower() and x not in ('models','exec','cache','erased')),'?')
    k=(mod,fnn); fam[k][0]+=1; fam[k][1]+=n
rows=sorted(fam.items(),key=lambda kv:-kv[1][1])[:60]
for (m,f_),(c,n) in rows: print(f'{n:8d} {c:5d} {m}::{f_}')

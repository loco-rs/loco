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
def ident(s,i):
    m=re.compile(r'(\d+)').match(s,i)
    if not m: return None,i
    k=int(m.group(1)); a=m.end(); return s[a:a+k],a+k
agg=collections.Counter(); cnt=collections.Counter()
for s,n in fn.items():
    i=s.find('8loco_orm')
    if i<0: continue
    mod,j=ident(s,i+9)
    # method: first E<len><ident> after j
    m=re.search(r'E(\d+)([a-z_][a-z0-9_]*)',s[j:])
    meth=None
    if m and int(m.group(1))==len(m.group(2)): meth=m.group(2)
    if meth is None:
        nm,_=ident(s,j)
        meth=nm if nm and not nm.isupper() else '(type)'
    # closure marker
    clo='{closure}' if s.startswith('_RNC') else ''
    k=f'{mod}::{meth}{clo}'
    agg[k]+=n; cnt[k]+=1
tot=sum(fn.values())
print('loco_orm-rooted total',sum(agg.values()),'of',tot)
bm=collections.Counter(); bc=collections.Counter()
for k,v in agg.items(): bm[k.split("::")[0]]+=v; bc[k.split("::")[0]]+=cnt[k]
for k,v in bm.most_common(20): print(f"{v:9d} {100*v/tot:5.1f}% {bc[k]:5d} fns {k}")

import re,sys,collections
f=sys.argv[1]; pat=sys.argv[2]
fn=collections.Counter(); cur=None;n=0
dre=re.compile(r'^define .*?@("?)([^\s(]+)\1\(')
for l in open(f,errors='replace'):
    if l.startswith('define '):
        m=dre.match(l); cur=m.group(2) if m else '?'; n=1; continue
    if cur is not None:
        n+=1
        if l.startswith('}'): fn[cur]+=n; cur=None
c=collections.defaultdict(lambda:[0,0])
for s,n in fn.items():
    if not re.search(pat,s): continue
    # last ident (method)
    ids=re.findall(r'(?<![A-Za-z0-9])(\d+)([A-Za-z_]\w*)',s)
    names=[b[:int(a)] for a,b in ids if int(a)<=len(b)]
    key=' '.join(names[-1:]) if names else s[:40]
    # include trait name guess: second last
    key=' / '.join(names[-3:-1]+names[-1:])
    c[key][0]+=1; c[key][1]+=n
for k,(a,b) in sorted(c.items(),key=lambda kv:-kv[1][1])[:40]: print(f'{b:7d} {a:4d} {k}')

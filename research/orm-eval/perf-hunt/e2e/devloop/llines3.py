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
tot=sum(fn.values())
def cls(s):
    # instantiated-by-loco_orm-generic or loco_orm path
    a='loco_orm' in s; b='4blog' in s; c='loco_rs' in s
    return ('orm' if a else '')+('+blog' if b else '')+('+rs' if c else '') or 'other'
c=collections.Counter(); k=collections.Counter()
for s,n in fn.items(): c[cls(s)]+=n; k[cls(s)]+=1
print('total',tot)
for x,v in c.most_common(): print(f'{v:9d} {100*v/tot:5.1f}% {k[x]:5d} fns  {x}')
# model-specific instantiations: group by model name (posts/users/comments/tags...) for orm+blog
m=collections.Counter()
for s,n in fn.items():
    if 'loco_orm' in s and '4blog' in s:
        mm=re.findall(r'6models(?:\d+\w+?)?(\d+)(posts|users|comments|tags|post_tags|\w+?)',s)
        m[re.search(r'6models\d+(\w+?)\d',s).group(1) if re.search(r'6models\d+(\w+?)\d',s) else '?']+=n
print(m.most_common(10))

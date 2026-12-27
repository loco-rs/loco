import re,sys,difflib,collections,json
P='loco-orm/docs/guide/querying.md'
def parse(t):
    L=t.split('\n'); out=[]; fence=False; cur=None; pre=[]
    for l in L:
        if fence and re.match(r'^## (\d+\.|§)',l):
            fence=False; cur.append('```'); sys.stderr.write('UNCLOSED FENCE before: '+l[:70]+'\n')
        if not fence and re.match(r'^\s*(```|~~~)',l): fence=True
        elif fence and re.match(r'^\s*(```|~~~)\s*$',l): fence=False
        if not fence and l.startswith('## '):
            cur=[l]; out.append(cur)
        elif cur is None: pre.append(l)
        else: cur.append(l)
    return pre,out
def title(h): 
    t=re.sub(r'^## ((\d+\.|§\d+)\s*)?','',h); return t
def key(h):
    t=re.sub(r'\s*\((?:[A-Z]{1,3},\s*)?D\d+[^)]*\)\s*$','',title(h)).strip().lower()
    return t
def num(h):
    m=re.match(r'^## (?:§)?(\d+)(?:\.|\s)',h); return int(m.group(1)) if m else None
def body(s): return '\n'.join(s[1:]).strip()
def fences(b): return re.findall(r'```[^\n]*\n.*?\n```',b,flags=re.S)
def score(s):
    b=body(s); f=fences(b)
    ign=sum(1 for x in f if x.startswith('```rust,ignore'))
    tested=sum(1 for x in f if re.match(r'```rust(,no_run)?\n',x))
    return (tested,-ign,len(f),len(b))
def norm(f): return re.sub(r'\s+',' ',f)
if __name__=='__main__':
    t=open(P).read(); pre,secs=parse(t)
    groups=collections.defaultdict(list)
    for i,s in enumerate(secs): groups[key(s[0])].append(i)
    for k,ix in groups.items():
        ne=[i for i in ix if body(secs[i])]
        if len(ne)>1:
            r=[round(difflib.SequenceMatcher(None,body(secs[ne[0]]),body(secs[j])).quick_ratio(),2) for j in ne[1:]]
            print(k[:50],[len(body(secs[i])) for i in ne],r)

def vis(f):
    return [re.sub(r'\s+',' ',l.strip()) for l in f.split('\n') if not l.startswith('#') and l.strip()]
def apply(t, report=None):
    pre,secs=parse(t)
    gnums=collections.defaultdict(list)
    for s_ in secs:
        if num(s_[0]) is not None: gnums[key(s_[0])].append(num(s_[0]))
    secs=[s for s in secs if body(s)]
    groups=collections.defaultdict(list)
    for i,s in enumerate(secs): groups[key(s[0])].append(i)
    drop=set(); lost=[]
    for k,ix in groups.items():
        if len(ix)<2: continue
        ix=sorted(ix,key=lambda i:score(secs[i]),reverse=True)
        w=ix[0]; nums=[num(secs[i][0]) for i in ix if num(secs[i][0]) is not None]
        for j in ix[1:]:
            r=difflib.SequenceMatcher(None,body(secs[w]),body(secs[j]),autojunk=False).ratio()
            wf={tuple(vis(f)) for f in fences(body(secs[w]))}
            uniq=[f for f in fences(body(secs[j])) if tuple(vis(f)) not in wf and re.match(r'```rust(,no_run)?\n',f)]
            if r>=0.85 or not uniq:
                drop.add(j)
                lost.append((k,secs[j][0],r,len(uniq)))
        if num(secs[w][0]) is None and nums:
            secs[w][0]='## %d. '%min(nums)+title(secs[w][0])
    secs=[s_ for i,s_ in enumerate(secs) if i not in drop]
    seen=set(); mx=max(num(s_[0]) or 0 for s_ in secs); ren=[]
    for s_ in secs:
        own=num(s_[0]); c=([own] if own is not None else [])+sorted(gnums[key(s_[0])])
        n=next((x for x in c if x not in seen),None)
        if n is None: mx+=1; n=mx
        if n!=own or not re.match(r'^## \d+\. ',s_[0]):
            new='## %d. %s'%(n,title(s_[0])); ren.append((s_[0],new)); s_[0]=new
        seen.add(n)
    out='\n'.join(pre)+'\n'+'\n'.join('\n'.join(s) for s in secs)
    out=re.sub(r'\n{3,}','\n\n',out)
    if report is not None: report.extend(lost); report.extend(('REN',a,b,0) for a,b in ren)
    return out

def post(out):
    """Hand decisions for the stale/glued copies that dedupe cannot decide (re-runnable)."""
    pre,secs=parse(out)
    byh=lambda pat:[s for s in secs if re.match(pat,s[0])]
    seenb={}
    for s_ in list(secs):
        b=body(s_)
        if len(b)>150 and b in seenb:
            secs.remove(s_)
        else: seenb[b]=s_
    for s_ in secs:
        if re.match(r'## \d+\. SQLite shared cache and read uncommitted \(RF, D970\)',s_[0]):
            s_[0]=re.sub(r'\. .*',r'. SQLite connection settings (RF, D970)',s_[0])
        for k in range(len(s_)):
            s_[k]=s_[k].replace('(sections 183 to 185 above)','(see "Connection and driver settings", section 200)')
    # the complete no_run version of 'Preloading a scope' replaces the bare `rust` fragment
    old=byh(r'## 197\. Preloading a scope that reads the owner')
    new=byh(r'## \d+\. Preloading a scope that reads the owner')
    if len(new)==2:
        secs.remove(old[0]); new=[s for s in new if s is not old[0]][0]; new[0]='## 197. '+title(new[0])
    # a pool example glued under a second 'Truncate a timestamp' belongs to the pool counters section
    tr=[s for s in secs if re.match(r'## \d+\. Truncate a timestamp',s[0]) and 'flush_idle(1)' in body(s)]
    pool=byh(r'## \d+\. Pool counters, flush')
    if tr and pool:
        pool[0].extend(['']+tr[0][1:]); secs.remove(tr[0])
    out='\n'.join(pre)+'\n'+'\n'.join('\n'.join(s) for s in secs)
    return re.sub(r'(?m)([^\n])\n(## )',r'\1\n\n\2',out)

if __name__=='__main__' and len(sys.argv)>1 and sys.argv[1]=='apply':
    rep=[]; t=open(P).read(); o=post(apply(t,rep)); o=re.sub(r'\n{3,}','\n\n',o); open(P,'w').write(o)
    for r in rep: print(r)

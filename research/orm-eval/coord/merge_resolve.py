import re,os,sys
# usage: kb.py GUIDE_NEW_NUM
def kb(p, fix=lambda s:s, both=None):
    s=open(p).read()
    def r(m):
        if both: return both(m.group(1),m.group(2))
        a=m.group(1); return a+("" if a.endswith("\n\n") else "\n")+fix(m.group(2))
    s=re.sub(r'^<<<<<<< [^\n]*\n(.*?)^=======\n(.*?)^>>>>>>> [^\n]*\n', r, s, flags=re.S|re.M)
    open(p+'.tmp','w').write(s); os.replace(p+'.tmp',p)
n=sys.argv[1]
kb('loco-orm-conformance/src/ar.rs', both=lambda a,b: a+b)
kb('loco-orm/docs/guide/querying.md', lambda t: re.sub(r'^## 43\.', f'## {n}.', t, flags=re.M))
for f in ('research/orm-eval/state/DECISIONS.md','research/orm-eval/state/GAPS-PP.md'): kb(f)
p='research/orm-eval/state/DECISIONS.md'; s=open(p).read()
i=s.index('\n## D'); head,body=s[:i+1],s[i+1:]
bl=[b.rstrip('\n')+'\n\n' for b in re.split(r'(?m)^(?=## D\d+)',body) if b]
bl.sort(key=lambda b:int(re.match(r'## D(\d+)',b).group(1)))
open(p+'.tmp','w').write(head+''.join(bl).rstrip('\n')+'\n'); os.replace(p+'.tmp',p)

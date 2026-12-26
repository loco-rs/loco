import re,sys,glob
# usage: flip.py <new-status> <id-substring-or-exact>...  (flips only rows currently na(R04))
import os
SRC=os.environ.get('FROM','na(R04)')
new=sys.argv[1]; want=sys.argv[2:]
n=0
for f in glob.glob('manifest/**/*.toml',recursive=True):
    t=open(f).read(); o=t
    def sub(m):
        global n
        rid=m.group(1)
        if m.group(2)==SRC and any(rid==w or rid.endswith('__'+w) or rid.endswith(w) for w in want):
            n+=1; return m.group(0).replace(SRC,new)
        return m.group(0)
    t=re.sub(r'id = "([^"]+)"(?:(?!\[\[test\]\]).)*?status = "([^"]+)"',sub,t,flags=re.S)
    if t!=o: open(f,'w').write(t)
print('flipped',n,'of',len(want))

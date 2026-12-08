import sys,re
for p in sys.argv[1:]:
    out=[];st=0
    for l in open(p).read().split('\n'):
        if l.startswith('<<<<<<< '): st=1; continue
        if st and l.startswith('=======') and l.strip()=='=======': st=2; continue
        if st and l.startswith('>>>>>>> '): st=0; continue
        out.append(l)
    open(p,'w').write('\n'.join(out))

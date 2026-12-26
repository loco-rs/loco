import sys,re
p=sys.argv[1]; s=open(p).read()
s=re.sub(r'^(<<<<<<< .*|=======|>>>>>>> .*)\n','',s,flags=re.M)
L=s.split('\n'); idx=[i for i,l in enumerate(L) if l.startswith('mod ')]
if idx and idx==list(range(idx[0],idx[-1]+1)):
    L=L[:idx[0]]+sorted(set(L[i] for i in idx))+L[idx[-1]+1:]
    open(p,'w').write('\n'.join(L))

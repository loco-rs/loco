import re,sys,os
for d in sys.argv[1:]:
    out=[]
    for f in ("tests-conformance-sqlite.txt","tests-conformance-sqlite-rev.txt","perturb.txt","tests-loco-orm-sqlite.txt","tests-loco-orm-postgres.txt","tests-conformance-postgres.txt"):
        p=os.path.join(d,f)
        if not os.path.exists(p): out.append(f"{f[6:-4] if f.startswith('tests-') else f[:-4]}=-"); continue
        t=re.sub(r'\x1b\[[0-9;]*m','',open(p,errors='replace').read())
        tot=sum(float(x) for x in re.findall(r'finished in ([0-9.]+)s',t))
        out.append(f"{f.replace('tests-','').replace('.txt','')}={tot:.0f}s")
    print(d.split('/')[-1] or d, ' '.join(out))

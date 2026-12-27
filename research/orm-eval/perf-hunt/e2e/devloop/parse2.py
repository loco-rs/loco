import sys,re,glob,os,statistics as st
R='/tmp/claude-0/s/837519712543/scratchpad/dl/res'
def last_block(log):
    txt=open(log,errors='replace').read().splitlines()
    idx=[i for i,l in enumerate(txt) if l.endswith('\tparse_crate')]
    # one block per crate that really compiled; keep only the last
    blk=txt[idx[-1]:] if idx else []
    d={}
    for l in blk:
        m=re.match(r'time:\s+([\d.]+);.*\t(\S+)\s*$',l)
        if m: d[m.group(2)]=float(m.group(1))
    return d
def split(p):
    g=lambda k:p.get(k,0.0)
    mono=g('monomorphization_collector_graph_walk')
    return dict(macro=g('macro_expand_crate'),resolve=g('resolve_crate'),typeck=g('type_check_crate'),
      borrowck=g('MIR_borrow_checking'),mono=mono,meta_other=max(0,g('generate_crate_metadata')-mono),
      ir=g('codegen_to_LLVM_IR'),llvm=g('LLVM_passes'),link=g('link'),
      incr=g('serialize_dep_graph')+g('incr_comp_persist_result_cache'),total=g('total'))
def walls(d):
    w={}
    for l in open(d+'/walls.txt'):
        a=l.split(); w[a[0]]=float(a[2].split('=')[1])
    return w
def med(rows,k): return st.median([r[k] for r in rows])
def report(app,sc,labs,runs=None):
    dirs=sorted(glob.glob(f'{R}/{app}/{sc}/*/'))
    if runs: dirs=[d for d in dirs if os.path.basename(d.rstrip('/')) in runs]
    ws=[walls(d) for d in dirs]
    tot=[sum(w.get(l,0) for l in labs) for w in ws]
    print(f'== {app} {sc}: build wall per run {[round(t,2) for t in tot]} median {st.median(tot):.2f}')
    for l in labs:
        rows=[];cnt=0
        for d in dirs:
            lg=f'{d}{l}.log'
            if os.path.exists(lg):
                p=last_block(lg)
                if 'total' in p: rows.append(split(p))
        wl=st.median([w.get(l,0) for w in ws])
        if rows: print(f'  {l:3} wall={wl:5.2f} rustc_total={med(rows,"total"):5.2f} '+' '.join(f'{k}={med(rows,k):.2f}' for k in rows[0] if k!='total'))
        else: print(f'  {l:3} wall={wl:5.2f} (no rustc work: link/fresh only)')
for app in ['c2','sea']:
    report(app,'handler',['L','B'])
    report(app,'comment',['L','B'])
    report(app,'view',['L','B'])
    report(app,'template',['L','B'])
    report(app,'addcol',['L','B'],runs=['2','3'])
    report(app,'test',['L','B','TL','TB','TM','TS','R'],runs=['2','3','4'])

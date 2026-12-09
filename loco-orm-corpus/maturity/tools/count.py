import tomllib, fnmatch, itertools, collections, sys, json
import os
M=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))+'/'
T=tomllib.load(open(M+'taxonomy.toml','rb')); A=tomllib.load(open(M+'applicability.toml','rb'))
alias=T['facet_alias']; facets=set(T['facets'])
V={}
for ax in 'FDCEA':
    V[ax]={f'{ax}.{k}':dict(v) for k,v in T[ax]['values'].items()}
V['S']={'S.'+s['id']:dict(s) for s in T['S']}
for i,v in V['F'].items():
    e=set()
    for f in v['in']: e|=set(alias.get(f,[f]))
    if v['op']!='type': e.add('ident')
    assert e<=facets,(i,e-facets); v['in']=sorted(e)
for i,v in V['S'].items():
    assert set(v['facets'])<=facets,i; assert v['members'] and v['expect']
allfac=set().union(*[set(v['in']) for v in V['F'].values()])
for i,v in V['S'].items():
    assert set(v['facets'])&allfac,('S with no F',i)
DIA=['sqlite','postgres']
def sel(ax,lst):
    out=set()
    for s in lst:
        a,rest=s[0],s[2:]; assert a==ax,(ax,s)
        if s[1]==':':
            if rest=='*': out|=set(V[ax]); continue
            assert rest[0]=='@'; kv=rest[1:].split('=',1)
            for i,v in V[ax].items():
                x=v.get(kv[0])
                if len(kv)==1: ok=bool(x)
                else: ok=(kv[1] in x) if isinstance(x,list) else x==kv[1]
                if ok: out.add(i)
        else:
            m=[i for i in V[ax] if fnmatch.fnmatchcase(i,s)]
            assert m,('selector matches nothing',s); out|=set(m)
    return out
def expand(r):
    a,b=r['axes']
    xs=sel(a,r['a'])-sel(a,r.get('a_not',[])); ys=sel(b,r['b'])-sel(b,r.get('b_not',[]))
    return {(x,y) for x in xs for y in ys}
EX=collections.defaultdict(dict); AL=collections.defaultdict(set)
for r in A['exclude']:
    assert r['reason'] in A['reasons']
    for p in expand(r): EX[''.join(r['axes'])].setdefault(p,(r['id'],r['reason']))
for r in A['allow']: AL[''.join(r['axes'])]|=expand(r)
def dset(ax,i):
    v=V[ax][i]
    if ax=='D': return {i[2:]}
    return set(v.get('d',DIA))
pend={i for i,v in V['A'].items() if v.get('pending')}
core=set(T['A']['core_groups']); bc=T['A']['base_contexts']; bf=T['A']['base_faults']
groups={i.split('.')[1] for i in V['F']}
for i,v in V['A'].items():
    if i in pend: continue
    assert set(v['uses'])<=groups,(i,set(v['uses'])-groups)
    for c in v['contexts']: assert 'C.'+c in V['C'],c
    for e in v['faults']: assert 'E.'+e in V['E'],e
assert core<=groups, core-groups
carriers=set().union(*[set(v.get('requires',[])) for v in V['S'].values()])
for i,v in V['A'].items():
    if i not in pend: assert set(v['has'])<=carriers,(i,set(v['has'])-carriers)
for i,v in V['F'].items():
    for e in v.get('faults',[]): assert 'E.'+e in V['E'],(i,e)
    for d in v.get('unsup',[]): assert d in DIA
def applicable(pair,x,y):
    a,b=pair
    mode=A['pairs'][pair]['mode']; dr=A['pairs'][pair].get('default_reason')
    if 'A' in pair and pair!='DA' and y in pend: return None,'pending'
    if (x,y) in EX[pair]: return False,EX[pair][(x,y)][1]
    if a in 'DSCE' and b in 'DSCE' and not (dset(a,x)&dset(b,y)): return False,'dialect-disjoint'
    if mode=='cross': return True,None
    if mode=='facet': return (True,None) if set(V['F'][x]['in'])&set(V['S'][y]['facets']) else (False,dr)
    if mode=='uses': return (True,None) if x.split('.')[1] in core|set(V['A'][y]['uses']) else (False,dr)
    if mode=='carrier': return (True,None) if set(V['S'][x].get('requires',[]))<=set(V['A'][y]['has']) else (False,dr)
    if pair=='FE': ok=(y[2:] in V['F'][x].get('faults',[])) or (x,y) in AL[pair]
    elif pair=='CA': ok=x[2:] in bc+V['A'][y]['contexts']
    elif pair=='EA': ok=x[2:] in bf+V['A'][y]['faults']
    else: ok=(x,y) in AL[pair]
    return (True,None) if ok else (False,dr)
order='FDSCEA'; res={}; tot_app=tot_all=0; reasons=collections.Counter(); APP={}
for a,b in itertools.combinations(order,2):
    pair=a+b; n=len(V[a])*len(V[b]); app=set(); pe=0; rc=collections.Counter()
    for x in V[a]:
        for y in V[b]:
            ok,why=applicable(pair,x,y)
            if ok: app.add((x,y))
            elif ok is None: pe+=1
            else: rc[why]+=1
    APP[pair]=app; res[pair]=(n,len(app),pe,dict(rc)); tot_all+=n; tot_app+=len(app); reasons.update(rc)
    print(f'{pair}: product {n:6d} applicable {len(app):6d} pending {pe:4d} excluded {dict(rc)}')
print('axis sizes',{a:len(V[a]) for a in order},'1-way',sum(len(V[a]) for a in order))
print('2-way product',tot_all,'applicable',tot_app,'share',round(tot_app/tot_all,3)); print('reasons',dict(reasons))
unsup={(i,'D.'+d) for i,v in V['F'].items() for d in v.get('unsup',[])}
t3=sum(1 for (f,s) in APP['FS'] for d in V['D'] if (f,d) not in unsup and (d,s) in APP['DS'])
print('unsupported F×D cells (applicable, outcome Unsupported):',len(unsup))
print('3-way F×D×S applicable',t3,'of product',len(V['F'])*len(V['D'])*len(V['S']))
# every value in >=1 applicable pair with each non-A axis where sensible
for pair,app in APP.items():
    a,b=pair
    for ax,idx in ((a,0),(b,1)):
        miss=[i for i in V[ax] if i not in {p[idx] for p in app} and i not in pend]
        if miss: print('  no applicable',pair,'cell for',miss[:12],len(miss))
ops=collections.Counter(v['op'] for v in V['F'].values()); print(dict(ops))
print('F groups',len(groups)); print('S members',sum(len(v['members']) for v in V['S'].values()))
json.dump({k:sorted(v) for k,v in APP.items()},open('app.json','w'))

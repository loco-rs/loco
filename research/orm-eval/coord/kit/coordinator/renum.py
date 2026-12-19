# Renumber duplicate guide section numbers: later index rows get max+1.
import re,collections
d='loco-orm/docs/guide/'
idx=open(d+'index.md').read().split('\n')
row=re.compile(r'^\| (\d+) \| \[(.*)\]\(([\w-]+\.md)#(\d+)-([^)]*)\) \|')
nums=[int(m.group(1)) for l in idx if (m:=row.match(l))]
mx=max(nums); seen=set(); changed=[]; titles=set()
for i,l in enumerate(idx):
    m=row.match(l)
    if not m or int(m.group(1))<500: continue
    n=int(m.group(1))
    title=m.group(2); f=m.group(3)
    s=open(d+f).read()
    if title in titles: idx[i]=None; changed.append(('dropped dup row',n,title[:50])); continue
    titles.add(title)
    if n not in seen and '## %d. %s'%(n,title) in s: seen.add(n); continue
    h='## %d. %s'%(n,title)
    if h not in s:
        mm=re.search(r'^## (\d+)\. '+re.escape(title)+'$',s,flags=re.M)
        assert mm,(f,h)
        k=int(mm.group(1))
        if k not in seen:
            seen.add(k); idx[i]=l.replace('| %d |'%n,'| %d |'%k,1).replace('#%d-'%n,'#%d-'%k,1); changed.append((n,k,f,'fixed row')); continue
        h='## %d. %s'%(k,title); n=k
    mx+=1
    s=s.replace(h,'## %d. %s'%(mx,title),1); open(d+f,'w').write(s)
    idx[i]=l.replace('| %d |'%n,'| %d |'%mx,1).replace('#%d-'%n,'#%d-'%mx,1)
    changed.append((n,mx,f,title[:50]))
open(d+'index.md','w').write('\n'.join(x for x in idx if x is not None))
for c in changed: print(c)
# headings with no index row
heads=collections.Counter()
import glob
for f in glob.glob(d+'*.md'):
    for h in re.findall(r'^## (\d+)\. ',open(f).read(),flags=re.M): heads[int(h)]+=1
print('dup headings left:',[k for k,v in heads.items() if v>1])
# Same title twice on one page (a merge kept both headings): report it; fix by hand.
for f in glob.glob(d+'*.md'):
    t=collections.Counter(re.findall(r'^## \d+\. (.*)$',open(f).read(),flags=re.M))
    for k,v in t.items():
        if v>1: print('DUPLICATE HEADING', f, k[:60])

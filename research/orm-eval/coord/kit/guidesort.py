import re,sys
p='loco-orm/docs/guide/querying.md';t=open(p).read()
parts=re.split(r'(?m)^(?=## \d+\. )',t)
head=[x for x in parts if not re.match(r'## \d+\. ',x)]
secs=sorted([x for x in parts if re.match(r'## \d+\. ',x)],key=lambda s:int(re.match(r'## (\d+)\.',s).group(1)))
o=''.join(head)+''.join(s if s.endswith('\n') else s+'\n' for s in secs)
assert sorted(o.split('\n'))==sorted(t.split('\n')) or sorted(o.rstrip('\n').split('\n'))==sorted(t.rstrip('\n').split('\n'))
open(p,'w').write(o)

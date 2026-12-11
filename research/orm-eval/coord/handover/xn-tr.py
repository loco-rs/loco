import json,sys,re
f,names=sys.argv[1],sys.argv[2:]
d=json.load(open(f'oracle/traces/sqlite/{f}.json'))
for t in d['tests']:
    n=t['name']
    if any(n==x or n=='test_'+x for x in names) or (not names):
        print(n,t['outcome'],t.get('line'))
        for a in t['assertions']:
            print('   L%s %s exp=%s val=%s'%(a['line'],a['kind'],json.dumps(a.get('expected'))[:80],json.dumps(a.get('value'))[:80]))

#!/bin/bash
# usage: cells.sh <port> <conc> <label> ; prints one line per cell run
OHA=/home/user/orm-bench-target/oha-bin/bin/oha
port=$1; conc=$2; label=$3; secs=${4:-8}
body='{"title":"Bench post","content":"hello world","author_id":3,"tags":["tag3","fresh"],"publish":true}'
for cell in index show create; do
 for rep in 1 2 3; do
  case $cell in
   index) args=(--rand-regex-url "http://127.0.0.1:$port/api/posts\\?page=[1-9]&per_page=20");;
   show) args=(--rand-regex-url "http://127.0.0.1:$port/api/posts/[1-9][0-9]{1,2}");;
   create) f=/tmp/claude-0/s/837519712543/scratchpad/bodies_${label}_${conc}_$rep.txt; python3 -c "
import json,time
t=time.time_ns()
print('\\n'.join(json.dumps({'title':'B %d-%d'%(t,i),'content':'hello world','author_id':1+i%50,'tags':['tag%d'%(1+i%20),'fresh'],'publish':True}) for i in range(60000)))" > $f
   args=(-m POST -H "Content-Type: application/json" -Z $f "http://127.0.0.1:$port/api/posts");;
  esac
  $OHA -z ${secs}s -c $conc --no-tui --output-format json "${args[@]}" 2>&1 | python3 -c "
import json,sys
d=json.load(sys.stdin); s=d['summary']; p=d['latencyPercentiles']
codes=d['statusCodeDistribution']
print('$label conc=$conc $cell rep=$rep rps=%.0f p50=%.2fms p99=%.2fms ok=%s success=%.3f'%(s['requestsPerSec'],p['p50']*1e3,p['p99']*1e3,codes,s['successRate']))"
 done
done

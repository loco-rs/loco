#!/bin/bash
S=/tmp/claude-0/s/837519712543/scratchpad
for rep in 1 2 3; do for op in b1 b2 b5; do for v in before after; do
  su postgres -c "dropdb --if-exists perf_conc; createdb -O orm perf_conc"
  r=$(BENCH_BACKEND=postgres BENCH_PG_URL=postgres://orm:orm@localhost/perf_conc BENCH_MODE=concurrent BENCH_CONC=8,32 BENCH_CONC_SECS=5 BENCH_OP=$op /home/user/orm-bench-target/conc-$v/release/bench 2>/dev/null | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['concurrent_b1_ops_per_s'])")
  echo "$v $op rep=$rep $r"
done; done; done
echo done

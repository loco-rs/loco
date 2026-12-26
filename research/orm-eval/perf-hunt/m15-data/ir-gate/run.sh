#!/bin/bash
cd /home/user/orm-bench-work/ab11
mode(){ case $1 in c*) echo extra;; *) echo serial;; esac; }
OPS="b1 b2 b3 b4 b5 c1 c2 c3 c4 c5 c6 c7 c8 c9 c10 c11 c12"
for n in 1 3; do for w in old new; do for op in $OPS; do rm -f cg.db*
  BENCH_RAW_TUNED=1 BENCH_MODE=$(mode $op) BENCH_EXIT=$op BENCH_BACKEND=sqlite BENCH_SQLITE=$PWD/cg.db BENCH_OPS_ONLY=$op BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=/dev/null ./bench_$w >/dev/null 2>cg_${w}_${op}_$n.err
done; done; done
echo done > DONE

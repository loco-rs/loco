#!/bin/bash
T=/home/user/orm-bench-target; cd /home/user/orm-bench-work/m6/sq
for op in c5 c7; do for n in 1 3; do
 rm -f lo.db* raw.db*
 BENCH_BACKEND=sqlite BENCH_SQLITE=$PWD/lo.db BENCH_MODE=extra BENCH_OPS_ONLY=$op BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=cg_lo_${op}_$n.out $T/zen/release/bench >/dev/null 2>cg_lo_${op}_$n.err
 BENCH_BACKEND=sqlite BENCH_SQLITE=$PWD/raw.db BENCH_RAW_TUNED=1 BENCH_MODE=extra BENCH_OPS_ONLY=$op BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=cg_raw_${op}_$n.out $T/sqlx-raw/release/bench_extra >/dev/null 2>cg_raw_${op}_$n.err
done; done; echo done > DONE

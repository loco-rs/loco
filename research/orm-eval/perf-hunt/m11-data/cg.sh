#!/bin/bash
T=/home/user/orm-bench-target; cd /home/user/orm-bench-work/m11
for n in 1 3; do
 rm -f lo.db* raw.db*
 BENCH_B4_EXIT=1 BENCH_BACKEND=sqlite BENCH_SQLITE=$PWD/lo.db BENCH_OPS_ONLY=b4 BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=cg_lo_b4_$n.out $T/zen/release/bench >/dev/null 2>cg_lo_b4_$n.err
 BENCH_B4_EXIT=1 BENCH_BACKEND=sqlite BENCH_SQLITE=$PWD/raw.db BENCH_RAW_TUNED=1 BENCH_OPS_ONLY=b4 BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=cg_raw_b4_$n.out $T/sqlx-raw/release/bench >/dev/null 2>cg_raw_b4_$n.err
done; echo done > DONE

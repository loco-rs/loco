#!/bin/bash
T=/home/user/orm-bench-target; PG=postgres://orm:orm@localhost; cd /home/user/orm-bench-work/m6
mk(){ su postgres -c "psql -qc 'drop database if exists m6_$1' -c 'create database m6_$1 owner orm'" >/dev/null 2>&1; }
for n in 1 3; do
 mk lo$n; BENCH_BACKEND=postgres BENCH_MODE=extra BENCH_PG_URL=$PG/m6_lo$n BENCH_OPS_ONLY=c1 BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=cg_lo_$n.out $T/zen/release/bench >/dev/null 2>cg_lo_$n.err
 mk h$n; BENCH_BACKEND=postgres BENCH_RAW_CONN=1 BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/m6_h$n BENCH_OPS_ONLY=c1 BENCH_OPS_RUNS=$n taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=cg_h_$n.out $T/sqlx-raw/release/bench_extra >/dev/null 2>cg_h_$n.err
done
echo done > CGDONE

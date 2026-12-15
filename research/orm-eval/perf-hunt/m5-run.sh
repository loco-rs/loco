#!/bin/bash
# M5: PG held-connection floor. c1-c11 pinned: loco, raw pooled ping-off, raw held. b1-b5 held raw pinned+unpinned. 3 passes.
T=/home/user/orm-bench-target
LO=$T/zen/release/bench; SQX=$T/sqlx-raw/release/bench_extra; SQP=$T/sqlx-raw/release/bench_pg
PG=postgres://orm:orm@localhost; cd /home/user/orm-bench-work/m5
mk(){ su postgres -c "psql -qc 'drop database if exists m5_$1' -c 'create database m5_$1 owner orm'" >/dev/null 2>&1; }
for pass in 1 2 3; do
 P="taskset -c 0"
 mk lo; BENCH_BACKEND=postgres BENCH_MODE=extra BENCH_PG_URL=$PG/m5_lo $P $LO > C_lo_$pass.json 2>/dev/null
 mk sq; BENCH_BACKEND=postgres BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/m5_sq $P $SQX > C_sqoff_$pass.json 2>/dev/null
 mk sh; BENCH_BACKEND=postgres BENCH_RAW_CONN=1 BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/m5_sh $P $SQX > C_held_$pass.json 2>/dev/null
 for pin in pinned unpinned; do
  Q=""; [ $pin = pinned ] && Q="taskset -c 0"
  mk bh; BENCH_RAW_CONN=1 BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/m5_bh $Q $SQP > B_held_${pin}_$pass.json 2>/dev/null
 done
 echo pass $pass >> PROGRESS
done
echo done > DONE

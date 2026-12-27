#!/bin/bash
# b3/b4 matrix: 3 passes each. one process at a time.
export BENCH_RAW_TUNED=1
T=/home/user/orm-bench-target
LO=$T/zen/release/bench; SQ=$T/sqlx-raw/release/bench; SQP=$T/sqlx-raw/release/bench_pg; SE=$T/sea-orm/release/bench
PG=postgres://orm:orm@localhost
for pass in 1 2 3; do
 for pin in pinned unpinned; do
  P=""; [ $pin = pinned ] && P="taskset -c 0"
  BENCH_BACKEND=sqlite BENCH_SQLITE=/home/user/orm-bench-work/m11b/lo.db $P $LO > lo_sqlite_${pin}_$pass.json 2> lo_sqlite_${pin}_$pass.err
  BENCH_SQLITE=/home/user/orm-bench-work/m11b/sq.db $P $SQ > sq_sqlite_${pin}_$pass.json 2>/dev/null
  BENCH_BACKEND=sqlite BENCH_SQLITE=/home/user/orm-bench-work/m11b/se.db $P $SE > se_sqlite_${pin}_$pass.json 2>/dev/null
 done
 for pin in pinned unpinned; do
  P=""; [ $pin = pinned ] && P="taskset -c 0"
  for d in lo sq se; do su postgres -c "psql -qc 'drop database if exists b34_$d' -c 'create database b34_$d owner orm'" >/dev/null 2>&1; done
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/b34_lo $P $LO > lo_pg_${pin}_$pass.json 2> lo_pg_${pin}_$pass.err
  BENCH_PG_URL=$PG/b34_sq $P $SQP > sq_pg_${pin}_$pass.json 2>/dev/null
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/b34_se $P $SE > se_pg_${pin}_$pass.json 2>/dev/null
 done
done
echo done > DONE

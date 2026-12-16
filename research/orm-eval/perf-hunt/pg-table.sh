#!/bin/bash
# PG-only b1-b5 + c1-c11, loco-orm vs raw sqlx vs SeaORM. Pinned to cpu 0, 3 passes, one process at a time.
# Build first (release, one crate at a time):
#   for p in loco-orm:zen sqlx-raw:sqlx-raw sea-orm:sea-orm; do
#     bash scripts/orm/cargo.sh build --release --bins --manifest-path research/orm-eval/${p%%:*}/Cargo.toml --target-dir $T/${p##*:}; done
# Run:  bash research/orm-eval/perf-hunt/pg-table.sh OUTDIR     (needs a local PG with role orm/orm that may create databases)
# Table: python3 research/orm-eval/perf-hunt/pg-table.py OUTDIR
T=${T:-/home/user/orm-bench-target}
LO=$T/zen/release/bench; SQP=$T/sqlx-raw/release/bench_pg; SQX=$T/sqlx-raw/release/bench_extra
SE=$T/sea-orm/release/bench; SEX=$T/sea-orm/release/bench_extra
PG=${PG:-postgres://orm:orm@localhost}
W=${1:?outdir}; mkdir -p $W; cd $W
P="taskset -c 0"
mkpg(){ for d in "$@"; do su postgres -c "psql -qc 'drop database if exists pt_$d' -c 'create database pt_$d owner orm'" >/dev/null 2>&1; done; }
for pass in 1 2 3; do
  mkpg blo bsq bse lo sq se
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/pt_blo $P $LO > b_lo_$pass.json 2> b_lo_$pass.err
  BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/pt_bsq $P $SQP > b_sq_$pass.json 2> b_sq_$pass.err
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/pt_bse $P $SE > b_se_$pass.json 2> b_se_$pass.err
  BENCH_BACKEND=postgres BENCH_MODE=extra BENCH_PG_URL=$PG/pt_lo $P $LO > c_lo_$pass.json 2> c_lo_$pass.err
  BENCH_BACKEND=postgres BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/pt_sq $P $SQX > c_sq_$pass.json 2> c_sq_$pass.err
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/pt_se $P $SEX > c_se_$pass.json 2> c_se_$pass.err
  echo "pass $pass done" >> PROGRESS
done
echo done > DONE

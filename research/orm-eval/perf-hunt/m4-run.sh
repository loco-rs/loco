#!/bin/bash
# Part A: SQLite unpinned c1 vs pool size. Part B: PG c8 x5 passes loco/raw, pinned+unpinned.
T=/home/user/orm-bench-target; W=/home/user/orm-bench-work/m4; cd $W
LO=$T/zen/release/bench; SQX=$T/sqlx-raw/release/bench_extra; SEX=$T/sea-orm/release/bench_extra
export BENCH_RAW_TUNED=1 BENCH_MODE=extra
for r in 1 2; do for n in 1 2 4 8 32; do for v in lo sq se; do
  case $v in lo) b=$LO;; sq) b=$SQX;; se) b=$SEX;; esac
  rm -f $W/a.db*
  BENCH_BACKEND=sqlite BENCH_SQLITE=$W/a.db BENCH_POOL_SIZE=$n BENCH_OPS_ONLY=c1 BENCH_OPS_RUNS=5 $b > $W/A_${v}_${n}_$r.json 2>$W/A_${v}_${n}_$r.err
done; done; done
su postgres -c "psql -qc 'drop database if exists m4_lo' -c 'create database m4_lo owner orm' -c 'drop database if exists m4_sq' -c 'create database m4_sq owner orm'" >/dev/null 2>&1
for r in 1 2 3 4 5; do for pin in pinned unpinned; do
  P=""; [ $pin = pinned ] && P="taskset -c 0"
  for v in lo sq; do
    case $v in lo) b=$LO;; sq) b=$SQX;; esac
    BENCH_BACKEND=postgres BENCH_PG_URL=postgres://orm:orm@localhost/m4_$v BENCH_OPS_ONLY=c8 BENCH_OPS_RUNS=5 $P $b > $W/B_${v}_${pin}_$r.json 2>$W/B_${v}_${pin}_$r.err
  done
done; done
touch $W/DONE

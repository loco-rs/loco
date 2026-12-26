#!/bin/bash
T=/home/user/orm-bench-target; W=/home/user/orm-bench-work/m4; cd $W
LO=$T/zen/release/bench; SQX=$T/sqlx-raw/release/bench_extra
export BENCH_RAW_TUNED=1 BENCH_MODE=extra BENCH_BACKEND=postgres
mk(){ su postgres -c "psql -qc 'drop database if exists m4_$1' -c 'create database m4_$1 owner orm'" >/dev/null 2>&1; }
for r in 1 2 3 4 5; do
  for mode in iso full; do
  for pin in pinned unpinned; do
    P=""; [ $pin = pinned ] && P="taskset -c 0"
    for v in lo sq; do
      case $v in lo) b=$LO;; sq) b=$SQX;; esac
      mk $v
      if [ $mode = iso ]; then O="BENCH_OPS_ONLY=c8 BENCH_OPS_RUNS=5"; else O="X=1"; fi
      env $O BENCH_PG_URL=postgres://orm:orm@localhost/m4_$v $P $b > $W/B_${mode}_${v}_${pin}_$r.json 2>$W/B_${mode}_${v}_${pin}_$r.err
    done
  done; done
done
touch $W/DONE

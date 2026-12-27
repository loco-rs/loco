#!/bin/bash
# c7 only, SQLite pinned, interleaved: loco / raw default / raw tuned, 3 rounds, 9 runs each
export BENCH_BACKEND=sqlite BENCH_OPS_ONLY=c7 BENCH_OPS_RUNS=9
for r in 1 2 3; do
 for v in lo rd rt; do
  case $v in
   lo) bin=/home/user/orm-bench-target/zen/release/bench; env=""; BENCH_MODE=extra;;
   rd) bin=/home/user/orm-bench-target/sqlx-raw/release/bench_extra; env="";;
   rt) bin=/home/user/orm-bench-target/sqlx-raw/release/bench_extra; env="BENCH_RAW_TUNED=1";;
  esac
  out=$(env $env BENCH_SQLITE=/home/user/orm-bench-work/c7/$v.db BENCH_MODE=extra taskset -c 0 $bin 2>&1 >/dev/null | grep "c7 samples")
  echo "r$r $v $out"
 done
done

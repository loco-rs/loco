#!/bin/bash
B=/home/user/orm-bench-target/sqlx-raw/release/bench
for pass in 1 2 3; do for pin in pinned unpinned; do
 P=""; [ $pin = pinned ] && P="taskset -c 0"
 BENCH_SQLITE=/home/user/orm-bench-work/b34/rs.db $P $B > rs_def_${pin}_$pass.json 2>/dev/null
 BENCH_RAW_ACQUIRE=1 BENCH_SQLITE=/home/user/orm-bench-work/b34/rs.db $P $B > rs_acq_${pin}_$pass.json 2>/dev/null
 BENCH_RAW_TUNED=1 BENCH_SQLITE=/home/user/orm-bench-work/b34/rs.db $P $B > rs_tun_${pin}_$pass.json 2>/dev/null
 BENCH_RAW_TUNED=1 BENCH_RAW_ACQUIRE=1 BENCH_SQLITE=/home/user/orm-bench-work/b34/rs.db $P $B > rs_tunacq_${pin}_$pass.json 2>/dev/null
done; done; echo done > RSDONE

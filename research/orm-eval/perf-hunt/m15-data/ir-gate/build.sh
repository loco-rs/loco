#!/bin/bash
A=/home/user/orm-bench-work/ab11
for w in old new; do
  cd $A/$w/research/orm-eval/loco-orm || exit 1
  CARGO_TARGET_DIR=/home/user/orm-bench-target/ab11$w RUSTC_WRAPPER= SCCACHE_DISABLE=1 cargo +1.98 build --release -j2 --bin bench > $A/build_$w.log 2>&1 || { echo FAIL $w > $A/BUILD; exit 1; }
  cp /home/user/orm-bench-target/ab11$w/release/bench $A/bench_$w
done
echo ok > $A/BUILD

#!/bin/bash
# usage: ir.sh <label>  -> Ir/op for find/create/update (callgrind, 2000 vs 200 iters)
cd "$(dirname "$0")"
export CARGO_TARGET_DIR=${IR_TARGET:-/home/user/loco/target/ir} CARGO_INCREMENTAL=0
cargo +1.98 build -j2 --release --bin ext_cg 2>&1 | tail -1
B=$CARGO_TARGET_DIR/release/ext_cg
for m in find create update; do
  for n in 200 2200; do
    BENCH_CG=$m BENCH_ITERS=$n valgrind --tool=callgrind --callgrind-out-file=/tmp/cg.$m.$n.out $B >/dev/null 2>/tmp/cg.$m.$n.err
    eval ir_$n=$(grep -h "Collected" /tmp/cg.$m.$n.err | awk '{print $4}')
  done
  echo "$1 $m $(( (ir_2200-ir_200)/2000 ))"
done

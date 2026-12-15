#!/bin/bash
W=/home/user/orm-bench-work/cerf-kpi; cd $W/b
unset CARGO_INCREMENTAL; export RUSTC_WRAPPER= SCCACHE_DISABLE=1
export CARGO_TARGET_DIR=/home/user/orm-bench-target/ctb
P=$W/pb; mkdir -p $P
cargo +1.98 build --release -j2 --bin blog-cli --timings > $P/clean.log 2>&1
cp $CARGO_TARGET_DIR/cargo-timings/cargo-timing.html $P/timing-clean.html
sleep 2; touch src/models/posts.rs 2>/dev/null || touch src/lib.rs
cargo +1.98 build --release -j2 --bin blog-cli --timings > $P/touch.log 2>&1
cp $CARGO_TARGET_DIR/cargo-timings/cargo-timing.html $P/timing-touch.html
touch src/lib.rs
RUSTC_BOOTSTRAP=1 cargo +1.98 rustc --release -j2 --lib -- --emit=llvm-ir -C no-prepopulate-passes -C passes=name-anon-globals > $P/ir.log 2>&1
echo DONE > $P/DONE

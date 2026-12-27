#!/bin/bash
# C2 release: per-crate timings (clean + touch), -Z time-passes and LLVM IR line counts of the app crate.
W=/home/user/orm-bench-work/cerf-kpi; cd $W/c2
unset CARGO_INCREMENTAL RUSTC_WRAPPER; export RUSTC_WRAPPER= SCCACHE_DISABLE=1
export CARGO_TARGET_DIR=/home/user/orm-bench-target/ct2
P=$W/p2; mkdir -p $P
cargo +1.98 build --release -j2 --bin blog-cli --timings > $P/clean.log 2>&1
cp $CARGO_TARGET_DIR/cargo-timings/cargo-timing.html $P/timing-clean.html
sleep 2; touch src/models/posts.rs
cargo +1.98 build --release -j2 --bin blog-cli --timings > $P/touch.log 2>&1
cp $CARGO_TARGET_DIR/cargo-timings/cargo-timing.html $P/timing-touch.html
# -Z time-passes on the lib only (scratch use of RUSTC_BOOTSTRAP; not the loco-orm suite)
touch src/models/posts.rs
RUSTC_BOOTSTRAP=1 cargo +1.98 rustc --release -j2 --lib -- -Z time-passes > $P/time-passes-lib.log 2>&1
touch src/models/posts.rs
RUSTC_BOOTSTRAP=1 cargo +1.98 rustc --release -j2 --lib -- --emit=llvm-ir -C no-prepopulate-passes -C passes=name-anon-globals > $P/ir.log 2>&1
echo DONE > $P/DONE

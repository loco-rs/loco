#!/bin/bash
# usage: cargo.sh <app c2|sea> <cargo args...>   (incremental ON, no sccache, per-app target, serialized on the ORM lock)
S=/tmp/claude-0/s/837519712543/scratchpad
app=$1; shift
cd $S/dl/$app
unset RUSTC_WRAPPER
export CARGO_TARGET_DIR=$S/dl/tgt_$app CARGO_INCREMENTAL=1 RUSTC_BOOTSTRAP=1 RUST_MIN_STACK=268435456
exec flock /home/user/loco/target/.orm.lock cargo +1.98 "$@"

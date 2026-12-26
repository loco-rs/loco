#!/bin/bash
# usage: cargo.sh <app c2|sea> <cargo args...>   (incremental ON, per-app target dir under $S)
S=${S:-$(cd "$(dirname "$0")" && pwd)}
app=$1; shift
cd "$S/$app" || exit 1
unset RUSTC_WRAPPER
export CARGO_TARGET_DIR=$S/tgt_$app CARGO_INCREMENTAL=1 RUSTC_BOOTSTRAP=1 RUST_MIN_STACK=268435456
exec cargo +${F7_TOOLCHAIN:-1.98} "$@"

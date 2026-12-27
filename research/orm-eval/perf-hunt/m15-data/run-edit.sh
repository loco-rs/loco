#!/usr/bin/env bash
# Dev edit rebuild of item15.rs (comment / addcol / rename), median of RUNS, for a harness dir. usage: run-edit.sh <harness-crate-dir> <package> <label>
set -u
D=$1; PKG=$2; LBL=$3; RUNS=${RUNS:-3}
cd "$D"; export RUSTC_WRAPPER= SCCACHE_DISABLE=1 CARGO_TARGET_DIR=${TGT:-/home/user/orm-bench-target/ct-loco}
F=src/item15.rs; cp $F /tmp/i15.$LBL.orig
b(){ cargo +1.98 build -j2 -p "$PKG" >/dev/null 2>&1; }
b
for kind in comment addcol rename; do for r in $(seq $RUNS); do
  case $kind in
   comment) sed -i '1i // edit' $F;;
   addcol) sed -i 's/    pub score: f64,/    pub score: f64,\n    pub extra_col: i64,/' $F;;
   rename) sed -i 's/\bslug\b/slug2/g' $F;;
  esac
  s=$(date +%s.%N); b; e=$(date +%s.%N)
  printf '%s\t%s\t%s\t%.2f\n' "$LBL" $kind $r $(echo "$e-$s"|bc)
  cp /tmp/i15.$LBL.orig $F; b
done; done

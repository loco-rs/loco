#!/usr/bin/env bash
# usage: run.sh [RUNS]; dev edit rebuilds of item15.rs
set -u; cd /var/tmp/m17h; RUNS=${1:-3}
export RUSTC_WRAPPER= SCCACHE_DISABLE=1 CARGO_TARGET_DIR=/var/tmp/m17h-targetP
b(){ cargo build -j2 >/tmp/m17h.err 2>&1; }
F=src/item15.rs; cp $F /tmp/i15.orig
b || { tail -20 /tmp/m17h.err; exit 1; }
for kind in comment addcol rename; do for r in $(seq $RUNS); do
  case $kind in
   comment) sed -i '1i // edit' $F;;
   addcol) sed -i '0,/    pub score: f64,/s//    pub score: f64,\n    pub extra_col: i32,/' $F;;
   rename) sed -i '0,/pub score:/s//pub score2:/' $F;;
  esac
  s=$(date +%s.%N); b; e=$(date +%s.%N)
  printf '%s\t%s\t%.2f\n' $kind $r $(echo "$e-$s"|bc)
  cp /tmp/i15.orig $F; b
done; done

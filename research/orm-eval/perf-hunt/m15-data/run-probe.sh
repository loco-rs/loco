#!/usr/bin/env bash
# M15 probe: which kinds of edit to one model file trigger the whole-crate recheck? Extras are appended to item15.rs; each edit is timed from a warm build that already contains them.
set -u
cd /home/user/orm-bench-work/ct/loco-pf
export RUSTC_WRAPPER= SCCACHE_DISABLE=1 CARGO_TARGET_DIR=/home/user/orm-bench-target/ct-loco
OUT=/home/user/loco/research/orm-eval/perf-hunt/m15-data/probe.tsv; : > $OUT
F=src/item15.rs; cp $F /tmp/item15.orig
cat >> $F <<'RS'
pub struct D0 { pub a: i32 }
#[derive(Clone, Copy, Debug)]
pub struct D3 { pub a: i32 }
pub trait Mark { const N: i32; }
impl Item15 { pub const A: i32 = 1; pub fn f() -> i32 { 1 } }
// probe-marker
RS
cp $F /tmp/item15.warm
b() { cargo +1.98 build -j2 -p ct-loco >/dev/null 2>&1; }
t() { s=$(date +%s.%N); b; e=$(date +%s.%N); echo "$e - $s" | bc; }
b
probe() { # name, python-replace old, new
  for r in 1 2 3; do
    python3 - "$2" "$3" <<'PY'
import sys
p="src/item15.rs"; s=open(p).read(); assert sys.argv[1] in s; open(p,"w").write(s.replace(sys.argv[1],sys.argv[2],1))
PY
    printf '%s\t%s\t%.2f\n' "$1" $r $(t) | tee -a $OUT
    cp /tmp/item15.warm $F; b
  done
}
probe comment            "// probe-marker" "// probe-marker changed"
probe const_in_impl      "pub const A: i32 = 1;" "pub const A: i32 = 1; pub const B: i32 = 2;"
probe fn_in_impl         "pub fn f() -> i32 { 1 }" "pub fn f() -> i32 { 1 } pub fn g() -> i32 { 2 }"
probe fn_body            "pub fn f() -> i32 { 1 }" "pub fn f() -> i32 { 2 }"
probe field_plain_struct "pub struct D0 { pub a: i32 }" "pub struct D0 { pub a: i32, pub b: i32 }"
probe field_derive_struct "pub struct D3 { pub a: i32 }" "pub struct D3 { pub a: i32, pub b: i32 }"
probe new_plain_struct   "// probe-marker" "pub struct D1;"
probe new_inherent_impl  "// probe-marker" "impl D0 { pub const Z: i32 = 1; }"
probe new_trait_impl     "// probe-marker" "impl Mark for D0 { const N: i32 = 1; }"
probe new_model_field    "pub score: f64," "pub score: f64, pub extra_col: i32,"
cp /tmp/item15.orig $F; b
echo DONE > /home/user/loco/research/orm-eval/perf-hunt/m15-data/probe.DONE

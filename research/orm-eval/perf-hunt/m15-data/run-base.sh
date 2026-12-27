#!/usr/bin/env bash
# M15 baseline: dev edit rebuilds of item15.rs (comment, addcol, rename), loco vs sea, plus -Ztime-passes of each edit (scratch RUSTC_BOOTSTRAP only for the -Z run).
set -u
cd /home/user/orm-bench-work/ct
export RUSTC_WRAPPER= SCCACHE_DISABLE=1
RUNS=${RUNS:-3}; OUT=${OUT:-/home/user/loco/research/orm-eval/perf-hunt/m15-data/base}
mkdir -p $OUT; : > $OUT/results.tsv
now() { date +%s.%N; }
edit() { python3 - "$1" "$2" "$3" <<'PY'
import sys
st,kind,on=sys.argv[1:]; p=f"{st}-pf/src/item15.rs"; s=open(p).read(); on=(on=="on")
if kind=="comment":
    c="// edit marker: a comment line added at the top of the file\n"
    s=c+s if on else s.replace(c,"",1)
elif kind=="addcol":
    a="    pub extra_col: i32,\n"; anchor="    pub score: f64,\n"
    s=s.replace(anchor,anchor+a,1) if on else s.replace(a,"",1)
else:
    a,b=("score","score2") if on else ("score2","score")
    s=s.replace(f"pub {a}:",f"pub {b}:",1)
open(p,"w").write(s)
PY
}
for stack in loco sea; do
  pkg=ct-$stack; export CARGO_TARGET_DIR=/home/user/orm-bench-target/ct-$stack
  ( cd $stack-pf && cargo +1.98 build -j2 -p $pkg >/dev/null 2>&1 ) || { echo "warm fail $stack" >&2; continue; }
  for kind in comment addcol rename; do
    for r in $(seq $RUNS); do
      edit $stack $kind on
      s=$(now); ( cd $stack-pf && cargo +1.98 build -j2 -p $pkg >/dev/null 2>&1 ); e=$(now)
      printf '%s\tdev\t%s\t%s\t%.2f\n' $stack $kind $r $(echo "$e - $s" | bc) | tee -a $OUT/results.tsv
      edit $stack $kind off
      ( cd $stack-pf && cargo +1.98 build -j2 -p $pkg >/dev/null 2>&1 )
    done
  done
done
# -Ztime-passes breakdown, one run per edit (warm with same flags)
for stack in loco sea; do
  pkg=ct-$stack; export CARGO_TARGET_DIR=/home/user/orm-bench-target/ct-$stack
  tp() { ( cd $stack-pf && RUSTC_BOOTSTRAP=1 cargo +1.98 rustc -j2 -p $pkg -- -Ztime-passes "$@" 2>&1 ); }
  tp >/dev/null
  for kind in comment addcol rename; do
    edit $stack $kind on
    tp > $OUT/tp-$stack-$kind.txt
    edit $stack $kind off
    tp >/dev/null
  done
done
echo DONE > $OUT/DONE

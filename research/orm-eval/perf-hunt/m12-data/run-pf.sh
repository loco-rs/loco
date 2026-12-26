#!/usr/bin/env bash
# One file per model, 30 models: loco-orm vs SeaORM. Dev/release edit rebuilds of item15.rs (comment, add-column, rename). Deps pre-built.
set -u
cd /home/user/orm-bench-work/ct
export RUSTC_WRAPPER= SCCACHE_DISABLE=1
RUNS=${RUNS:-3}
now() { date +%s.%N; }
edit() { # $1 stack, $2 kind (comment|addcol|rename), $3 state (on|off)
python3 - "$1" "$2" "$3" <<'PY'
import sys
st,kind,on=sys.argv[1:]; p=f"{st}-pf/src/item15.rs"; s=open(p).read()
on=(on=="on")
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
  for prof in dev release; do
    flag=""; [ $prof = release ] && flag="--release"
    ( cd $stack-pf && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 ) || { echo "warm fail $stack $prof" >&2; continue; }
    for kind in comment addcol rename; do
      for r in $(seq $RUNS); do
        edit $stack $kind on
        s=$(now); ( cd $stack-pf && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 ); e=$(now)
        printf '%s\t%s\t%s\t%s\t%.2f\n' $stack $prof $kind $r $(echo "$e - $s" | bc) | tee -a results-pf.tsv
        edit $stack $kind off
        ( cd $stack-pf && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 )
      done
    done
  done
done
echo DONE >> results-pf.tsv

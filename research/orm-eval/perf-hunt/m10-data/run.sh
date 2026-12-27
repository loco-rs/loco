#!/usr/bin/env bash
# 30-model compile-time: loco-orm vs SeaORM, dev/release, clean-crate and edit-one-model. Deps built once, only the model crate is rebuilt.
set -u
cd /home/user/orm-bench-work/ct
export RUSTC_WRAPPER= SCCACHE_DISABLE=1
RUNS=${RUNS:-3}
now() { date +%s.%N; }
edit() { # $1 stack dir, $2 flip (a|b): rename one field in model 15
  python3 - "$1" "$2" <<'PY'
import sys,re
d,flip=sys.argv[1:]; p=f"{d}/src/lib.rs"; s=open(p).read()
a,b=("score","score2") if flip=="a" else ("score2","score")
if d=="loco":
    i=s.index("pub struct Item15"); j=s.index("}",i); blk=s[i:j].replace(f"pub {a}:",f"pub {b}:"); s=s[:i]+blk+s[j:]
else:
    i=s.index("pub mod item15"); j=s.index("pub mod item16"); blk=s[i:j].replace(f"pub {a}:",f"pub {b}:"); s=s[:i]+blk+s[j:]
open(p,"w").write(s)
PY
}
for stack in loco sea; do
  pkg=ct-$stack; export CARGO_TARGET_DIR=/home/user/orm-bench-target/ct-$stack
  for prof in dev release; do
    flag=""; [ $prof = release ] && flag="--release"
    ( cd $stack && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 ) || { echo "warm fail $stack $prof" >&2; continue; }
    for r in $(seq $RUNS); do
      ( cd $stack && cargo +1.98 clean $flag -p $pkg >/dev/null 2>&1 )
      s=$(now); ( cd $stack && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 ); e=$(now)
      printf '%s\t%s\tclean\t%s\t%.2f\n' $stack $prof $r $(echo "$e - $s" | bc) | tee -a results.tsv
    done
    flip=a
    for r in $(seq $RUNS); do
      edit $stack $flip; [ $flip = a ] && flip=b || flip=a
      s=$(now); ( cd $stack && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 ); e=$(now)
      printf '%s\t%s\tedit\t%s\t%.2f\n' $stack $prof $r $(echo "$e - $s" | bc) | tee -a results.tsv
    done
    [ $flip = b ] && { edit $stack b; ( cd $stack && cargo +1.98 build -j2 $flag -p $pkg >/dev/null 2>&1 ); }
  done
done
echo DONE >> results.tsv

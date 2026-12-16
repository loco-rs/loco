#!/bin/bash
# F7 = rebuild time after adding one column (one migration) to the blog app, loco-orm vs SeaORM.
# usage: f7.sh  (env: S=scratch dir holding c2/ sea/ + cargo.sh + edit.sh; N=first free migration number c2, M= for sea)
# One run = edit the app (add a migration + field), then `cargo build --lib --bins -j4`
# (incremental on, CARGO_PROFILE_DEV_DEBUG=0), wall seconds. 5 interleaved pairs; prints the medians.
S=${S:-/tmp/claude-0/s/837519712543/scratchpad/dl}
export CARGO_PROFILE_DEV_DEBUG=0
n=${N:-120}; m=${M:-40}
build() { $S/cargo.sh $1 build --lib --bins -j4 >$S/f7_$1_$2.log 2>&1; }
echo "warm"; build c2 w; build sea w
c=(); s=()
for i in 1 2 3 4 5; do
  $S/edit.sh c2 addcol $n; a=$(date +%s.%N); build c2 $n; b=$(date +%s.%N); c+=($(printf '%.2f' $(echo "$b-$a"|bc))); n=$((n+1))
  $S/edit.sh sea addcol $m; a=$(date +%s.%N); build sea $m; b=$(date +%s.%N); s+=($(printf '%.2f' $(echo "$b-$a"|bc))); m=$((m+1))
  echo "pair $i loco ${c[-1]} sea ${s[-1]}"
done
med() { printf '%s\n' "$@" | sort -n | sed -n 3p; }
echo "loco runs: ${c[*]}  median $(med "${c[@]}")"
echo "sea  runs: ${s[*]}  median $(med "${s[@]}")"

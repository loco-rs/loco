#!/bin/bash
# usage: phase.sh <outdir> <app> <label> <cargo args...>   -> prints "label wall"; saves stderr + timing html
S=/tmp/claude-0/s/837519712543/scratchpad/dl
out=$1; app=$2; label=$3; shift 3
mkdir -p $out
T=$S/tgt_$app
before=$(ls $T/cargo-timings 2>/dev/null | wc -l)
t0=$(date +%s.%N)
$S/cargo.sh $app "$@" -Zprofile-rustflags --config 'profile.dev.package.blog.rustflags=["-Ztime-passes"]' --timings > $out/$label.log 2>&1
rc=$?
t1=$(date +%s.%N)
latest=$(ls -t $T/cargo-timings/cargo-timing-*.html 2>/dev/null | head -1)
[ -n "$latest" ] && cp $latest $out/$label.html
printf "%s rc=%s wall=%.2f\n" $label $rc $(echo "$t1 - $t0" | bc) | tee -a $out/walls.txt

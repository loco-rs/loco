#!/bin/bash
# usage: run.sh <worktree-with-bench-bin-built-in-TARGET> <label>   (BIN=path to built e9_overhead)
# For each backend x cell: callgrind Ir/op per mode ((Ir@25-Ir@5)/20), then interleaved wall + allocs/op.
BIN=${BIN:?}; LABEL=${2:-run}; OUT=/home/user/orm-bench-work/e9/$LABEL.txt; : > $OUT
pg() { PGPASSWORD=orm psql -h localhost -U orm -d postgres -qtAc "$1" >/dev/null 2>&1; }
fresh() { # backend tag -> sets E9_* env for a fresh db
  if [ $1 = postgres ]; then pg "drop database if exists e9_$2"; pg "create database e9_$2"; export E9_URL=postgres://orm:orm@localhost/e9_$2; else export E9_SQLITE=/tmp/e9_$2.sqlite; fi; }
for be in ${BACKENDS:-sqlite postgres}; do for cell in find list insert; do
  export E9_BACKEND=$be E9_CELL=$cell
  for mode in explicit scoped default; do
    ir=()
    for n in 5 25; do fresh $be cg; E9_MODE=$mode E9_ITERS=$n E9_ROUNDS=0 taskset -c 0 valgrind --tool=callgrind --callgrind-out-file=/tmp/e9.cg $BIN >/dev/null 2>&1; ir+=($(grep -h '^summary' /tmp/e9.cg | awk '{print $2}')); done
    echo "$be $cell $mode Ir/op $(( (${ir[1]}-${ir[0]})/20 ))" | tee -a $OUT
  done
  fresh $be w; E9_MODE=explicit,scoped,default E9_ITERS=${W_ITERS:-300} E9_ROUNDS=${W_ROUNDS:-9} taskset -c 0-1 $BIN | tee -a $OUT
done; done
[ $be = postgres ] && pg "drop database if exists e9_cg" ; pg "drop database if exists e9_w"

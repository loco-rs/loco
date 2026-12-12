#!/bin/bash
# Serial bench rerun on an idle machine; each binary from its own target dir.
set -u
B=/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/orm-bench
R=$B/rerun; mkdir -p $R
run() { # name dir cmd...
  local name=$1 dir=$2; shift 2
  echo "== $name start $(date +%T) load $(cut -d' ' -f1 /proc/loadavg)"
  (cd $dir && "$@") > $R/$name.stdout 2> $R/$name.stderr
  echo "   exit $? $(date +%T)"
  [ -f $dir/bench.json ] && cp $dir/bench.json $R/$name.json
}
for pass in 1 2; do
  run laravel-$pass $B/laravel $B/target-laravel/release/bench
  run sqlx-check-$pass $B/sqlx-raw $B/target-sqlx-raw/release/bench
  cp $R/sqlx-check-$pass.stdout $R/sqlx-check-$pass.json
  run sqlx-nocheck-$pass $B/sqlx-raw env BENCH_POOL_CHECK=off $B/target-sqlx-raw/release/bench
  cp $R/sqlx-nocheck-$pass.stdout $R/sqlx-nocheck-$pass.json
  run toasty-$pass $B/toasty $B/target-toasty/release/bench
  run seaorm-check-$pass $B/sea-orm $B/target-sea-orm/release/bench
  run seaorm-nocheck-$pass $B/sea-orm env BENCH_POOL_CHECK=off $B/target-sea-orm/release/bench
  run ar-$pass $B/activerecord bundle exec ruby bench.rb
  cp $R/ar-$pass.stdout $R/ar-$pass.json
done
echo ALL DONE

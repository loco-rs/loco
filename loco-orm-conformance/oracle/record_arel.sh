#!/usr/bin/env bash
# Regenerates oracle/traces/arel/ from the pinned Rails checkout (RAILS_PIN).
# Runs the whole Arel suite twice in one process each, as upstream's
# `rake test:arel` does, the second time under another date and time
# (bin/clock.sh), then merges the runs (bin/merge_runs.rb).
# ORACLE_TRACES=<dir> writes under <dir> instead of traces/.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AR="$RAILS_DIR/activerecord"
OUT="${ORACLE_TRACES:-$HERE/traces}/arel"
. "$HERE/bin/clock.sh"
oracle_faketime_lib > /dev/null
WORK="${ORACLE_WORK:-$HERE/scratch}/arel"
rm -rf "$OUT" "$WORK"; mkdir -p "$OUT" "$WORK/run1" "$WORK/run2"
OUT="$(cd "$OUT" && pwd)"; WORK="$(cd "$WORK" && pwd)"
cd "$WORK"
export LANG=C.UTF-8 LC_ALL=C.UTF-8
export BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_AR_ROOT="$AR"
for run in run1 run2; do
  clock=env; [ "$run" = run2 ] && clock=oracle_shifted
  ORACLE_OUT="$WORK/$run" $clock \
    bundle exec ruby -I"$AR/test" "$HERE/bin/run_arel.rb" > "$WORK/$run.log" 2>&1 || true
  echo "$run: $(tail -1 "$WORK/$run.log")"
done
(cd "$WORK/run1" && find . -name '*.json') | sort | while read -r f; do
  mkdir -p "$(dirname "$OUT/$f")"
  ruby "$HERE/bin/merge_runs.rb" "$WORK/run1/$f" "$WORK/run2/$f" "$OUT/$f"
done

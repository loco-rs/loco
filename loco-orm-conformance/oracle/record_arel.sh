#!/usr/bin/env bash
# Regenerates oracle/traces/arel/ from the pinned Rails checkout (RAILS_PIN).
# Runs the whole Arel suite twice in one process each, as upstream's
# `rake test:arel` does, then merges the runs (bin/merge_runs.rb).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AR="$RAILS_DIR/activerecord"
OUT="$HERE/traces/arel"
WORK="${ORACLE_WORK:-$HERE/scratch}/arel"
rm -rf "$OUT" "$WORK"; mkdir -p "$OUT" "$WORK/run1" "$WORK/run2"
cd "$WORK"
export LANG=C.UTF-8 LC_ALL=C.UTF-8
for run in run1 run2; do
  BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_OUT="$WORK/$run" ORACLE_AR_ROOT="$AR" \
    bundle exec ruby -I"$AR/test" "$HERE/bin/run_arel.rb" > "$WORK/$run.log" 2>&1 || true
  echo "$run: $(tail -1 "$WORK/$run.log")"
  sleep 2  # so wall-clock values recorded in run2 differ from run1 and are marked volatile
done
(cd "$WORK/run1" && find . -name '*.json') | sort | while read -r f; do
  mkdir -p "$(dirname "$OUT/$f")"
  ruby "$HERE/bin/merge_runs.rb" "$WORK/run1/$f" "$WORK/run2/$f" "$OUT/$f"
done

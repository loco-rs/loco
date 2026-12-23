#!/usr/bin/env bash
# Regenerates oracle/traces/am/ from the pinned Rails checkout (RAILS_PIN): every file of
# activemodel/test/cases, one process per file as upstream's `rake test:isolated` does, no database.
# Each file runs twice, the second time with another seed and under another date and time
# (bin/clock.sh); bin/merge_runs.rb merges the runs and marks what differs as volatile.
# ORACLE_TRACES=<dir> writes under <dir> instead of traces/. ORACLE_JOBS sets the parallel files (default 4).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
RAILS_DIR="${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
AM="$RAILS_DIR/activemodel"
OUT="${ORACLE_TRACES:-$HERE/traces}/am"
. "$HERE/bin/clock.sh"
oracle_faketime_lib > /dev/null
WORK="${ORACLE_WORK:-$HERE/scratch}/am"
rm -rf "$OUT" "$WORK"; mkdir -p "$OUT" "$WORK"
OUT="$(cd "$OUT" && pwd)"; WORK="$(cd "$WORK" && pwd)"
export LANG=C.UTF-8 LC_ALL=C.UTF-8
export HERE AM OUT WORK BUNDLE_GEMFILE="$HERE/Gemfile" ORACLE_AR_ROOT="$AM"

record_one() { # <file relative to activemodel/test/cases>
  . "$HERE/bin/clock.sh"
  local rel="${1%.rb}" dir="$WORK/${1%.rb}" run clock try code
  mkdir -p "$dir" "$(dirname "$OUT/$rel")"
  export ORACLE_FILE="test/cases/$1" ORACLE_WORKDIR="$dir"
  cd "$dir"
  for run in 1 2; do
    clock=env; [ "$run" = 2 ] && clock=oracle_shifted
    # Under libfaketime the Ruby process now and then is killed by a signal (bin/passes.sh): only that is repeated.
    for try in 1 2 3 4; do
      code=0
      ORACLE_OUT="$dir/run$run.json" $clock \
        bundle exec ruby -I"$AM/lib" -I"$AM/test" "$HERE/bin/run_am.rb" "$run" > "$dir/run$run.log" 2>&1 || code=$?
      [ "$code" -ge 128 ] || break
    done
    [ -f "$dir/run$run.json" ] || { echo "$1: NO TRACE (see $dir/run$run.log)"; return 1; }
    echo "$1 seed=$run exit=$code tries=$try :: $(grep -E '^[0-9]+ runs' "$dir/run$run.log" | tail -1)"
  done
  ruby "$HERE/bin/merge_runs.rb" "$dir/run1.json" "$dir/run2.json" "$OUT/$rel.json"
}
export -f record_one
(cd "$AM/test/cases" && find . -name '*_test.rb' | sed 's|^\./||' | LC_ALL=C sort) |
  xargs -P "${ORACLE_JOBS:-4}" -I{} bash -c 'record_one "$1"' _ {}

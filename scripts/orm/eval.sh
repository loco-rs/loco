#!/usr/bin/env bash
# KPI 9 (a newcomer can use it): compile and run the fresh-agent solutions against the hidden tests, and write
# research/orm-eval/state/eval.json {tasks, compile_first_try, pass_after_repair} for kpi.py.
#
# Layout (written by the EV step of PLAN.md §5: Opus authors the tasks, Sonnet solves them with the guide only):
#   research/orm-eval/state/eval/<task>/hidden.rs        an integration test of the solution (`use solution::*;`)
#   research/orm-eval/state/eval/<task>/attempt1.rs       the solver's first answer: the library source
#   research/orm-eval/state/eval/<task>/attempt2.rs       the answer after one repair round (optional)
#
# For each task the attempts are built as the `solution` library of a scratch package that depends on loco-orm by path,
# with the hidden test next to it:
#   compile first try  attempt1.rs and hidden.rs compile (`cargo test --no-run`)
#   pass after repair  attempt1.rs passes the hidden test, or attempt2.rs does
# With no tasks on disk there is nothing to measure: no eval.json is written (kpi.py shows KPI 9 as not yet measured)
# and the script exits 0. A harness error (no cargo, unwritable scratch dir) exits 1.
# UNVERIFIED (not run when written, D3792).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$(git -C "$HERE" rev-parse --show-toplevel)"
E="$L/research/orm-eval"
TASKS="$E/state/eval"
CARGO="$HERE/cargo.sh"
ROOT="${ORM_EVAL_DIR:-$L/target/orm-eval}"

if ! ls -d "$TASKS"/*/ >/dev/null 2>&1; then
  echo "eval.sh: no tasks under ${TASKS#"$L"/} (EV not run yet): KPI 9 stays unmeasured"
  exit 0
fi
mkdir -p "$ROOT" || exit 1

# One scratch package per task: the solution as the library, the hidden test as its integration test.
scratch() { # <task> <attempt-file>
  local t="$1" attempt="$2" d="$ROOT/$1"
  rm -rf "$d"; mkdir -p "$d/src" "$d/tests" || return 1
  cat >"$d/Cargo.toml" <<TOML
[package]
name = "solution"
version = "0.0.0"
edition = "2021"
publish = false

[lib]
path = "src/lib.rs"

[dependencies]
loco-orm = { path = "$L/loco-orm" }
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
chrono = "0.4"

[workspace]
TOML
  cp "$attempt" "$d/src/lib.rs" && cp "$TASKS/$t/hidden.rs" "$d/tests/hidden.rs"
}

compiles() { "$CARGO" test --manifest-path "$ROOT/$1/Cargo.toml" --no-run >"$ROOT/$1/compile.log" 2>&1; }
passes()   { "$CARGO" test --manifest-path "$ROOT/$1/Cargo.toml" >"$ROOT/$1/run.log" 2>&1; }

tasks=0 first=0 repaired=0
for dir in "$TASKS"/*/; do
  t="$(basename "$dir")"
  [ -f "$dir/hidden.rs" ] && [ -f "$dir/attempt1.rs" ] || { echo "eval.sh: $t has no hidden.rs / attempt1.rs, skipped"; continue; }
  tasks=$((tasks + 1))
  scratch "$t" "$dir/attempt1.rs" || exit 1
  ok=0
  if compiles "$t"; then
    first=$((first + 1))
    if passes "$t"; then ok=1; fi
  fi
  if [ "$ok" = 0 ] && [ -f "$dir/attempt2.rs" ]; then
    scratch "$t" "$dir/attempt2.rs" || exit 1
    if compiles "$t" && passes "$t"; then ok=1; fi
  fi
  repaired=$((repaired + ok))
  echo "eval.sh: $t pass=$ok"
done

python3 - "$E/state/eval.json" "$tasks" "$first" "$repaired" <<'PY'
import json, sys
dst, tasks, first, repaired = sys.argv[1], *map(int, sys.argv[2:5])
json.dump({"tasks": tasks, "compile_first_try": first, "pass_after_repair": repaired}, open(dst, "w"), indent=1)
print(f"eval: {tasks} tasks, {first} compile first try, {repaired} pass after one repair")
PY

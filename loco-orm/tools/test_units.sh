#!/usr/bin/env bash
# test_units.sh [--check] EXE...: the run units of built loco-orm test binaries, one per line, as
# `EXE<TAB>FILTER`. A binary whose tests/<name>/main.rs is a suite root (`mod x;` lines, no #[test]) gives
# one unit per module (a `#[path]` helper module is not a unit), FILTER `x::`; any other binary is one unit with an empty FILTER.
# Run a unit as `EXE FILTER [libtest args]`: each module then runs in its own process, as it did when
# it was its own test binary (its own Postgres database under pg_isolate.sh, its own process-global
# state). --check also confirms, through `EXE --list`, that the filters split each suite exactly:
# every test in one unit, none in two (exit 1 and a message otherwise).
set -u
here="$(cd "$(dirname "$0")/.." && pwd)"
check=0
[ "${1:-}" = --check ] && { check=1; shift; }
rc=0
for exe in "$@"; do
  base="$(basename "$exe")"; stem="${base%-*}"
  root="$here/tests/$stem/main.rs"
  mods=()
  if [ -f "$root" ] && ! grep -q '#\[test\]' "$root"; then
    # a `mod` under `#[path = ..]` is a shared helper (scratch, common), not a unit
    while IFS= read -r m; do mods+=("$m"); done < <(awk '/^#\[path/{p=1;next} /^mod [a-z_0-9]*;/{if(!p){sub(/^mod /,"");sub(/;.*/,"");print}} {p=0}' "$root")
  fi
  if [ ${#mods[@]} -eq 0 ]; then printf '%s\t\n' "$exe"; continue; fi
  for m in "${mods[@]}"; do printf '%s\t%s::\n' "$exe" "$m"; done
  if [ $check -eq 1 ]; then
    total="$("$exe" --list 2>/dev/null | grep -c ': test$')"
    sum=0
    for m in "${mods[@]}"; do
      n="$("$exe" "$m::" --list 2>/dev/null | grep -c ': test$')"
      sum=$((sum + n))
    done
    if [ "$sum" != "$total" ]; then
      echo "test_units.sh: $stem: the module filters list $sum tests, the binary $total" >&2
      rc=1
    fi
  fi
done
exit $rc

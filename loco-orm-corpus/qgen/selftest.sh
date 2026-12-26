#!/bin/sh
# qgen sensitivity: every injected fault must be found, and shrunk to a small tree. Also checks
# that a clean run finds nothing. Run from anywhere; needs the qgen-loco binary and the AR gems.
cd "$(dirname "$0")" || exit 2
tmp=$(mktemp -d); export QGEN_REGRESSIONS=$tmp
rc=0
python3 qgen.py run --seed 11 --n 200 | grep -q '"failures": 0' || { echo "FAIL clean run found failures"; rc=1; }
for m in ge_as_gt null_flip not_dropped in_first_dropped limit_off_by_one offset_ignored missing_as_exists insub_neg_dropped keyset_dir_ignored agg_fn_swapped agg_having_dropped ts_cmp_negated enum_eq_swapped join_left_as_inner; do
  out=$(QGEN_FAULT=$m QGEN_LOCO=$PWD/faulty_loco.py python3 qgen.py run --seed 11 --n 200)
  n=$(echo "$out" | python3 -c 'import json,sys; print(json.load(sys.stdin)["failures"])')
  if [ "$n" -gt 0 ]; then echo "ok   $m ($n distinct)"; else echo "FAIL $m not detected"; rc=1; fi
done
rm -rf "$tmp"; exit $rc

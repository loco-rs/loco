#!/usr/bin/env bash
# shard.sh TEST_BIN K N [-- extra libtest args]
#   Run shard K (1-based) of N of one conformance test binary. Shards partition the tests by module
#   (greedy, balanced by test count, deterministic from `--list`), using libtest's own substring
#   filters: shard 1 passes its modules as filters, shards 2..N pass every other shard's modules as
#   `--skip`. Every test lands in exactly one shard. Run from loco-orm-conformance/ with the usual
#   env (ORM_DIALECT, ORM_UI_SKIP=1, CARGO_MANIFEST_DIR); compose with tools/pg_isolate.sh for a
#   private PG database per shard.
set -euo pipefail
bin=$1; k=$2; n=$3; shift 3; [ "${1:-}" = -- ] && shift
mapfile -t plan < <("$bin" --list 2>/dev/null | python3 -c '
import sys,collections
k,n=int(sys.argv[1]),int(sys.argv[2])
names=[l[:-6] for l in sys.stdin if l.rstrip().endswith(": test")]
cnt=collections.Counter(x.split("::")[0] for x in names)
mods=list(cnt); grp={m:{m} for m in mods}
for m in mods:                       # a filter "m::" is a substring match: keep colliding modules together
    for o in mods:
        if m!=o and (m+"::") in (o+"::"):
            g=grp[m]|grp[o]
            for x in g: grp[x]=g
groups=sorted({frozenset(g) for g in grp.values()},key=lambda g:(-sum(cnt[m] for m in g),sorted(g)))
load=[0]*n; part=[[] for _ in range(n)]
for g in groups:
    i=load.index(min(load)); part[i]+=sorted(g); load[i]+=sum(cnt[m] for m in g)
mine=part[k-1]
if k==1: print("\n".join(m+"::" for m in mine))
else:
    print("\n".join("--skip\n"+m+"::" for j in range(n) if j!=k-1 for m in part[j]))
' "$k" "$n")
# The caller may pass --test-threads itself (verify.sh's pg_conf_isolated does): libtest refuses the
# option twice, which made every PG shard exit 101 before running a test (D1816 regression).
threads=(--test-threads=1)
for a in "$@"; do case "$a" in --test-threads|--test-threads=*) threads=() ;; esac; done
exec "$bin" "${threads[@]}" "${plan[@]}" "$@"

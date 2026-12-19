#!/usr/bin/env bash
# pg_parallel.sh [JOBS]: run every loco-orm test binary on PostgreSQL, JOBS at a time (default nproc),
# each binary in its own database via pg_isolate.sh (D1421). Reads the binaries from
# `cargo test -p loco-orm --all-targets --no-run --message-format=json`. Prints failing binaries; exit 1 if any.
set -u
here="$(cd "$(dirname "$0")" && pwd)"; pkg="$(dirname "$here")"
export ORM_UI_SKIP="${ORM_UI_SKIP:-1}"  # trybuild probes are compile-time, as in verify.sh
jobs="${1:-$(nproc)}"; log="${ORM_ISO_LOG:-/tmp/pg_parallel}"; mkdir -p "$log"
cargo test -p loco-orm --all-targets --no-run --message-format=json 2>/dev/null \
  | python3 -c '
import sys,json
for l in sys.stdin:
    try: m=json.loads(l)
    except Exception: continue
    if m.get("executable") and m.get("profile",{}).get("test"): print(m["executable"])' | sort -u >"$log/bins.txt"
run_one() { b="$1"; n="$(basename "$b")"; cd "$2" && CARGO_MANIFEST_DIR="$2" "$3/pg_isolate.sh" "$b" >"$4/$n.log" 2>&1 || echo "$n" >>"$4/failed.txt"; }
export -f run_one; rm -f "$log/failed.txt"
xargs -a "$log/bins.txt" -P "$jobs" -I{} bash -c 'run_one "$@"' _ {} "$pkg" "$here" "$log"
if [ -s "$log/failed.txt" ]; then echo "failed:"; sort "$log/failed.txt"; exit 1; fi; echo "all binaries passed"

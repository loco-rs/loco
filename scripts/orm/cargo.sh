#!/usr/bin/env bash
# The only way ORM work invokes cargo: one toolchain, one target dir, one build at a time.
set -euo pipefail
# The main checkout, also from a worktree of it.
here=$(cd "$(dirname "$0")/../.." && pwd)
L=$(git -C "$here" rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
L=$(dirname "${L:-$here/.git}")
# A git worktree gets its own target dir: worktrees sharing one target clobber each
# other's workspace-member builds (same package id, different sources), so a test
# can run against another worktree's manifest/traces. Builds still serialise on
# the main lock.
T="$L/target"
root=$(git rev-parse --show-toplevel 2>/dev/null || echo "$L")
[ "$root" != "$L" ] && T="$root/target"
export CARGO_INCREMENTAL=0 RUST_BACKTRACE=0 CARGO_TARGET_DIR="$T"
# D3793: share compiled crates across worktrees/targets when sccache is installed
# (ORM_NO_SCCACHE=1 opts out; an explicit RUSTC_WRAPPER wins).
if [ -z "${RUSTC_WRAPPER:-}" ] && [ "${ORM_NO_SCCACHE:-0}" != 1 ] && command -v sccache >/dev/null 2>&1; then
  export RUSTC_WRAPPER=sccache
fi
if [ -f "$L/target" ]; then echo "cargo.sh: target is PARKED (no-build stretch). Run scripts/orm/park.sh unpark first." >&2; exit 3; fi
mkdir -p "$L/target" "$T"
# D1812: the session disk allowance fills with stale test binaries and stalls every
# build. Below 20 GB free, drop test executables older than 2 h and incremental dirs.
free_kb=$(df -Pk "$T" | awk 'NR==2{print $4}')
if [ "${free_kb:-0}" -lt 20971520 ]; then
  find "$T"/debug/deps -maxdepth 1 -type f -perm -u+x ! -name '*.so' ! -name '*.d' -mmin +120 -delete 2>/dev/null || true
  rm -rf "$T"/debug/incremental 2>/dev/null || true
fi
# ORM_CARGO_NOLOCK=1 (verify.sh, D155) skips the lock for runs whose build is already done.
[ "${ORM_CARGO_NOLOCK:-0}" = 1 ] && exec cargo +1.100 "$@"
exec flock "$L/target/.orm.lock" cargo +1.100 "$@"

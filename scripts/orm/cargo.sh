#!/usr/bin/env bash
# The only way ORM work invokes cargo: one toolchain, one target dir, one build at a time.
set -euo pipefail
L=/home/user/loco
export CARGO_INCREMENTAL=0 RUST_BACKTRACE=0 CARGO_TARGET_DIR="$L/target"
if [ -f "$L/target" ]; then echo "cargo.sh: target is PARKED (no-build stretch). Run scripts/orm/park.sh unpark first." >&2; exit 3; fi
mkdir -p "$L/target"
exec flock "$L/target/.orm.lock" cargo +1.98 "$@"

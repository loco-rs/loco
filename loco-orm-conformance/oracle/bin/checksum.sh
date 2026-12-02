#!/usr/bin/env bash
# Writes oracle/TRACES.sha256 over every trace and dump (traces/, schema/, fixtures/).
# Verify with: (cd oracle && sha256sum -c TRACES.sha256)
set -euo pipefail
cd "$(dirname "$0")/.."
find traces schema fixtures -type f | LC_ALL=C sort | xargs sha256sum > TRACES.sha256
wc -l < TRACES.sha256

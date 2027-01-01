#!/usr/bin/env bash
# ActiveRecord leg of the random query tests: QGEN_TREES=600 QGEN_SEED=n ORM_PG_URL=... loco-orm/tests/qgen/run.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
d=$(mktemp -d)
QGEN_DUMP=$d/dump.json ../scripts/orm/cargo.sh test -p loco-orm --features sqlite,postgres --test suite_a dump_trees -- --ignored
BUNDLE_GEMFILE=../loco-orm-conformance/oracle/Gemfile bundle exec ruby tests/qgen/ar_check.rb "$d/dump.json" "$d/ar.json"
python3 tests/qgen/ar_diff.py "$d/dump.json" "$d/ar.json"

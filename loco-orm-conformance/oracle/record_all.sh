#!/usr/bin/env bash
# Records every in-scope activerecord test file (inscope.tsv) on one adapter.
# Usage: RAILS_DIR=<rails v8.1.4.1 checkout> ./record_all.sh <sqlite3|postgresql|trilogy> [jobs] [file-regexp]
# Postgres uses ORM_PG_URL, MySQL (trilogy adapter) uses ORM_MYSQL_URL.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
: "${RAILS_DIR:?set RAILS_DIR to the rails v8.1.4.1 checkout}"
mkdir -p "$HERE/scratch"
ruby "$HERE/bin/record_all.rb" "$@"

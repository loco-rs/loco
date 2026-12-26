#!/bin/sh
# Without arguments: prepare the database and run the whole app. With
# arguments, run that command of the app instead, e.g. `db status`.
set -e
cd "$(dirname "$0")/.."

if [ "$#" -gt 0 ]; then
  exec ./bin/{{settings.module_name}}-cli "$@"
fi
{%- if settings.db or (settings.background and settings.background.queue_kind in ["Postgres", "Sqlite"]) %}

# A write in production: `--write` allows it, `LOCO_ACTOR` says who runs it, and
# it is recorded in log/audit.jsonl. Mount a volume on log/ to keep that file.
LOCO_ACTOR="${LOCO_ACTOR:-docker-entrypoint}" ./bin/{{settings.module_name}}-cli db prepare --write
{%- endif %}
exec ./bin/{{settings.module_name}}-cli start --all

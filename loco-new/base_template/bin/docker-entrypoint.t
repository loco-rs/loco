#!/bin/sh
# Without arguments: prepare the database and run the whole app. With
# arguments, run that command of the app instead, e.g. `db status`.
set -e
cd "$(dirname "$0")/.."

if [ "$#" -gt 0 ]; then
  exec ./bin/{{settings.module_name}}-cli "$@"
fi
{%- if settings.db %}

# A write in production: `--write` allows it, `LOCO_ACTOR` names it in the log.
LOCO_ACTOR="${LOCO_ACTOR:-docker-entrypoint}" ./bin/{{settings.module_name}}-cli db prepare --write
{%- endif %}
exec ./bin/{{settings.module_name}}-cli start --all

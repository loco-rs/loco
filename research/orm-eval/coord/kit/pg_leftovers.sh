#!/usr/bin/env bash
# pg_leftovers.sh [URL]: read-only list of what earlier runs left in a shared PostgreSQL test database
# (default $ORM_PG_URL): user tables/views/sequences per schema, non-default schemas, extensions,
# user-defined types. Run it before and after a test to find a test that does not clean up.
set -u
URL="${1:-${ORM_PG_URL:?pass a URL or set ORM_PG_URL}}"
q() { psql "$URL" -qAt -F' ' -c "$1"; }
echo "== extensions (besides plpgsql)"; q "select extname, extversion from pg_extension where extname <> 'plpgsql' order by 1"
echo "== schemas (besides public)"; q "select nspname from pg_namespace where nspname not like 'pg\_%' and nspname not in ('public','information_schema') order by 1"
echo "== relations per schema/kind"; q "select n.nspname, c.relkind, count(*) from pg_class c join pg_namespace n on n.oid=c.relnamespace where n.nspname not like 'pg\_%' and n.nspname <> 'information_schema' and c.relkind in ('r','v','m','S','p','f') group by 1,2 order by 1,2"
echo "== user types (enum/composite/domain/range)"; q "select n.nspname, t.typname, t.typtype from pg_type t join pg_namespace n on n.oid=t.typnamespace where n.nspname not like 'pg\_%' and n.nspname <> 'information_schema' and t.typtype in ('e','c','d','r') and (t.typtype <> 'c' or exists (select 1 from pg_class c where c.oid=t.typrelid and c.relkind='c')) order by 1,2"

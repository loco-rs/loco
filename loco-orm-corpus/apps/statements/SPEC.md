# Corpus app: statements (XF, D1901)

Cov: prepared statement use and the statement cache. One connection of one session (`max_connections(1)`; Rails: its own pool of one) per step, so the registry and `pg_prepared_statements` are that session's. Steps compare the executed SQL (text from the first ` FROM `: Loco lists the columns where Rails writes `"t".*`, which is a documented difference of the select list), the statement registry (size, entries, least recently used first), `pg_prepared_statements` on PostgreSQL, and `to_sql` against the executed text.

| id | what |
|---|---|
| ST01 | prepared (default): one query shape reused, one registry entry |
| ST02 | `prepared_statements: false`: values written into the SQL, empty registry |
| ST03 | `statement_limit: 3`: five shapes, the least recently used are evicted |
| ST04 | `to_sql` (values inline) against the placeholders the query runs with |
| ST05 | writes: placeholders prepared, literals unprepared |
| ST06 | `clear_cache!` and reuse |
| ST07 | the table |

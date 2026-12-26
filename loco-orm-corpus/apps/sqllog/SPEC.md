# sqllog — the SQL log line and the statement event (D1889)

One `items` table whose columns cover the bind kinds the log renders (string, nil, binary, date,
timestamp, decimal, integer, boolean; PG adds a `text[]` table). Fixed NOW 2026-03-01 12:00Z. Loco
side: `Db::on_statement_with_cached` and `StatementEvent::{log_line, name, cached, is_async,
rows_returned, rows_affected, type_casted_binds}`. Rails side: a `Logger` on
`ActiveRecord::Base.logger` and the `sql.active_record` payload. The duration is masked
(`(Xms)`); transaction control is left out.

| step | covers |
|---|---|
| L01 | read lines: find, string bind, exists, count, pluck, IN list, a miss |
| L02 | write lines: create with every bind kind and with nils, update, destroy |
| L03 | payload `name`, `cached`, `async`, `row_count` of a read and an `update_all` |
| L04 | the query cache: `CACHE Item Load ..` and `cached` |
| L05 | PG: an array bind in the log (`{a,"b c"}`) |
| L06 | `binds` and `type_casted_binds` (dates/times as strings, decimal float on SQLite and text on PG) |

Compared in Rails form (precedent D75 and `star-vs-columns`): the select list is `"t".*`, a write's
whole-row `RETURNING` is Rails' (`RETURNING "id"` on an insert, none on an update), and
`CAST($1 AS text[])` of a bound array is the placeholder alone.

Not built: `verbose_query_logs` (the `↳ file:line` source line) and `payload[:statement_name]`;
reasons in `state/decisions/D1889.md`.

# querycache: query cache, schema cache, ignored_columns, attr_readonly, readonly records (queue 32, D1870)

Table `items(id, code unique, qty, secret)`: `code` is `attr_readonly` with a uniqueness validation, `secret` is an
ignored column. Three rows a/b/c. Statement counts are SELECT/INSERT/UPDATE/DELETE statements only (Rails
`sql.active_record` events that are not `SCHEMA`/transaction; Loco `on_statement_with_cached`), split into executed and
cached. A typed model cannot assign an ignored column or write a readonly one: those steps print what the database
and the loaded rows show instead of the refusal.

| step | covers |
|---|---|
| Q01 | hit counts inside `cache { }` |
| Q02 | any write empties the cache Cov: E.schema.changed_under_cache |
| Q03 | `uncached { }` inside `cache { }` |
| Q04 | a dumped and loaded schema cache avoids reflection statements |
| Q05 | `ignored_columns`: not listed, not selected |
| Q06 | `attr_readonly`: an update leaves the column |
| Q07 | readonly relation rows read fine and are flagged |
| Q08 | totals |

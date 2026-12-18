# explain: EXPLAIN output (D1899)

No clock. `authors` (3) and `posts` (5, indexed on `author_id`). Every step prints the shape of the text `explain` returns, not the text: for each query a header
(`EXPLAIN for:` on SQLite, `EXPLAIN` or `EXPLAIN (ANALYZE, BUFFERS)` on PostgreSQL), the SQL without its select list (`LEFT OUTER JOIN` read as `LEFT JOIN`), the bound
values (not their names: Rails names a bind by its column, loco-orm by position), and the plan's node lines without costs, timings, buffers or sort memory (a JSON plan as its node types).

| step | covers |
|---|---|
| X01 | `where(id:).explain` |
| X02 | join, where on the joined table, order, limit |
| X03 | `includes(:posts)` on one author: one `EXPLAIN` per statement the load sent Cov: S.rel.fanout |
| X04 | `includes(:posts)` on every author: the preload's `IN (..)` |
| X05 | `eager_load(:posts)`: one statement with a `LEFT JOIN` Cov: S.rel.fanout |
| X06 | `explain.count`, `.pluck`, `.first`, `.sum`, `.maximum` (Rails' `ExplainProxy`) |
| X07 | `explain(:analyze)`, `:verbose`, `:analyze, :buffers`, `"VERBOSE", "ANALYZE", "FORMAT JSON"`, `"FORMAT JSON"`, `"COSTS OFF"`; SQLite ignores them, as Rails' SQLite adapter does |
| X08 | options with includes: every query gets the clause |

Loco forms: `Query::explain(db)` and `Query::explain_with(db, &ExplainOptions)` for one statement; for a read that sends several (includes, `count`, `first`), attach an `ExplainRegistry`
(`db.collect_explainable`), run the read between `set_collect(true/false)` and call `explain_collected_with(&registry, db, &options)`.
Built for this app: `ExplainOptions` (`analyze`, `verbose`, `buffers`, `costs`, `settings`, `wal`, `timing`, `summary`, `json`, `word("FORMAT JSON")`), `Query::explain_with`,
`explain_collected_with`, `exec_explain_with`, and a `FORMAT JSON` plan (one `json` value) reads as text.
Result: 8 steps, 0 differences on SQLite and PostgreSQL.

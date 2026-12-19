# readsx — read-side extras (queue 99, D1933)

Fixed NOW 2026-03-01 12:00Z. Tables `authors` (name, country), `books` (author, title, genre, pages, `price_cents`).
Computed columns are read by position in Loco and by name in ActiveRecord (`select("pages * 2 AS double_pages")`); the aliases
only name what the SQL computes. `asyncq` owns the background executor; R06 only checks that an inline async read equals the
foreground one.

| step | covers |
|---|---|
| R01 | `select` with computed columns (`pages * 2`, `upper(title)`) read back |
| R02 | `pluck` over a join with qualified names (`authors.name`, `books.title`) |
| R03 | `pick`: one column, two columns, no row Cov: S.rows.empty |
| R04 | `ids` over a join: duplicated, then `distinct` Cov: S.dup.values, S.rel.fanout |
| R05 | `distinct` pluck of one column, of two Cov: S.dup.values |
| R06 | an async read inline equals the foreground read |
| R07 | `select` and `count`: `select(:genre).count`, `distinct.count`, `select(:genre).distinct.count` Cov: S.dup.values |

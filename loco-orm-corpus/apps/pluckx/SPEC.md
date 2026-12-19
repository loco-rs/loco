# pluckx — pluck, pick and ids (queue 144, D2308)

Fixed NOW 2026-03-01 12:00Z. Tables `categories` (name), `items` (category, name, kind, `level`, nullable `qty`, `active`,
`weight`, `price` decimal(8,2), `made_on`, nullable `stocked_at`). Decimals compare as numbers, dates and times as text.

| step | covers |
|---|---|
| K01 | pluck several columns, mixed types and a NULL (`name, qty, active`) Cov: S.null.heavy |
| K02 | typecast of pluck results: decimal, float, date, timestamp, boolean, NULL timestamp Cov: S.dec.precision, S.time.precision |
| K03 | pluck of an SQL fragment: `level * 2`, `upper(name)`, a grouped `count(*)` |
| K04 | pluck across a join: `categories.name`, `items.name`; unqualified `name` on the joined relation |
| K05 | pluck after `select`: pluck replaces the select list |
| K06 | `distinct` pluck with `order`, `limit`, `offset` Cov: S.dup.values, S.page.boundaries |
| K07 | `pick`: ordered, with NULL, no row; `ids` with `where` and `limit`; pluck and ids on an empty relation Cov: S.rows.empty, S.null.heavy |
| K08 | pluck through an association (`category.items`) |

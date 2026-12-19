# Insertallx2 corpus app (D2005)
Table `items(id, sku, code, qty, active)`: a unique `code`, a partial unique index on `sku` (`WHERE active`), column defaults; table `stamped(id, name, created_at, updated_at)` with a unique `name`. Rails: `insert_all!`, `insert_all`, `upsert_all` with `unique_by:`, `returning:`, `update_only:`, `on_duplicate:`, `record_timestamps:`. Steps X01..X12 follow CONVENTIONS.

| step | covers |
|---|---|
| X01, X02 | `insert_all!` with a duplicate raises `RecordNotUnique` and writes nothing; `insert_all` skips the duplicate and answers only inserted ids |
| X03 | `returning: %w[id sku qty]` |
| X04 | an empty list is refused (`ArgumentError`) Cov: S.rows.empty, S.bulk.sizes |
| X05 | `upsert_all(unique_by: <partial index>)`: only active rows conflict (`target_where_sql("active")`) Cov: S.bulk.dup_in_batch, S.soft.deleted_mix |
| X06, X07 | `unique_by: :code` updating the other columns, answering the rows; `on_duplicate:` a computed update |
| X08 | a row missing a NOT NULL column: `NotNullViolation` (typed rows do not compile without it, so the step sends the SQL) Cov: E.violation.not_null |
| X09, X10 | omitted columns take the column default; `returning: false` |
| X11, X12 | `record_timestamps: false` keeps the stamps given on insert and on a conflict (a given `created_at` is updated) |

# schemacache (D1906)

Rails' schema cache and column reflection: `columns_hash` / `column_names` kept until
`reset_column_information`, the cache after an in-process migration, a dump loaded into a fresh pool,
`ignored_columns`, and `attribute_names` of a new and a loaded record. Tables: `items` (name, qty),
`legacies` (name, secret ignored), `extras` (created by migration 2 in K04). Rails wins.

| Step | Does | Out |
|---|---|---|
| K01 | columns of `items`: name, sql type, null, default (not the key) | `{columns, names}` |
| K02 | `ALTER TABLE items ADD COLUMN rating`; read the names again Cov: E.schema.changed_under_cache, S.schema.drift | `{names}` (still the old list: the cache is not told) |
| K03 | `reset_column_information`; names again Cov: E.schema.changed_under_cache | `{names}` (rating now) |
| K04 | migration 2 creates `extras` (run as `db:migrate`, which clears the cache); names of `extras` and `items` Cov: E.schema.changed_under_cache, S.schema.drift | `{extras, items}` |
| K05 | prime the cache for three tables and dump it | `{tables, columns}` |
| K06 | load the dump into a fresh pool; read `items` columns | `{statements, names}` (no statement) |
| K07 | `ignored_columns = [secret]`: columns of the model, the read SQL, a write Cov: S.schema.drift | `{names, sql, insert_sql}` |
| K08 | `attribute_names` of a new record and of a loaded one, whole and with a narrowed select | `{new, loaded, narrowed}` |

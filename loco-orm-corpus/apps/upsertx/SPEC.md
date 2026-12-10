# upsertx (D1950)

`upsert` / `upsert_all` / `insert_all` options on one table. `items` has a unique `sku`, a second unique
index on `name`, and `qty`, `price`, `note`. Seed: a (qty 1), b (qty 2), c (qty 3). Rails wins.

| Step | Does | Out |
|---|---|---|
| U01 | `insert_all` skips duplicates; `insert_all!` raises on one | counts, label |
| U02 | `upsert_all`: on_duplicate update all (the default) | rows |
| U03 | `on_duplicate: :skip` | rows |
| U04 | `update_only: [:qty]` (named columns; Rails 8.1 takes no array in `on_duplicate`) | rows |
| U05 | `on_duplicate: Arel.sql("qty = items.qty + excluded.qty")` | rows |
| U06 | `unique_by:` the `sku` index and the `name` index | rows, error label |
| U07 | `returning:` false and a column list | returned values |
| U08 | a single `upsert` | row |

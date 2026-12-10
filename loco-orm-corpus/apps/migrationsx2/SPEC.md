# migrationsx2 — bulk and conditional schema changes, comments, reversible and revert (D2206)

Same baseline and method as `migrationsx` (D1934): each step applies a Loco `Schema` change through `Migrator`
and a Rails `ActiveRecord::Migration`, then prints the columns, indexes, constraints (and, on PG, comments) of the
tables it touched, read from the catalog with the same SQL on both sides.

| step | covers |
|---|---|
| N01 | `change_table :people, bulk: true` (add, remove, change default in one block) |
| N02 | `rename_index` |
| N03 | `add_index .., algorithm: :concurrently` (PG; SQLite has no algorithms and Rails raises) |
| N04 | `if_not_exists` / `if_exists` on `add_index`, `remove_index`, `add_column`, `remove_column`, `add_check_constraint`, `drop_table`, run twice |
| N05 | `add_column .., comment:`, `change_column_comment`, `change_table_comment`, an index `comment:` (PG; SQLite ignores comments) |
| N06 | `reversible { |dir| dir.up/dir.down }`, run up then down |
| N07 | `revert EarlierMigration` of a migration applied before |

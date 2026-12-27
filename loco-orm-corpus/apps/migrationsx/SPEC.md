# migrationsx — schema changes, compared by what the database holds afterwards (D1934)

The baseline is Loco's (`people`, `posts`, an index on `people.email`). Each step applies a change (the Loco
`Schema` DSL through `Migrator`; a Rails `ActiveRecord::Migration`) and prints the columns, indexes, foreign keys
and check constraints of the tables it touched, read from the catalog with the same SQL on both sides.

| step | covers |
|---|---|
| M01-M04 | `change_column` (limit, type), `change_column_null` with a backfill, `change_column_default` |
| M05, M16 | `rename_column` / `rename_table` with the indexes named after them |
| M06-M08 | `add_reference` with a foreign key, a polymorphic reference, `remove_reference` |
| M09 | `add_check_constraint` Cov: E.violation.check |
| M10 | `create_join_table` |
| M11 | `revert { .. }` Cov: S.schema.drift |
| M12-M15 | partial unique index, `remove_index`, `add_column` with default and NOT NULL, `remove_column`, `add_timestamps`, `if_not_exists` / `if_exists` |

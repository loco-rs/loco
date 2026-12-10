# Corpus app: readonlyx (XF, D2502)

Cov: Rails' read-only records and how Loco carries them in the types (the coordinator's ruling for state predicates: the type is the state). `readonly` scope / `Query::readonly()` rows are `Readonly<T>` with no write API, `readonly(false)` / `writable()` rows are plain, `joins` rows are plain, `readonly!` on a loaded record is `Readonly::new`, `attr_readonly` is a column with no changeset setter. Where Rails raises `ReadOnlyRecord` (save, destroy, touch, update_column(s), increment!) the Loco step prints the same label `read_only_record` as a compile-time refusal (a `Readonly<T>` has no such method); every step also reads the row back, so a write that got through shows.

| id | what |
|---|---|
| RO01 | a `readonly` row: every write refused, the row unchanged |
| RO02 | `readonly(false)` / writable: the write goes through |
| RO03 | `joins` rows are not readonly; `joins.readonly` are |
| RO04 | `readonly!` on a loaded record; a copy is writable |
| RO05 | `attr_readonly`: update leaves it, update_column(s) refuse it |
| RO06 | the table |

# Gaps of the plain ports read again

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| migrations | migration__test_add_table_with_decimals | `sqlite-real-decimal-readback` (SQLite, see GAPS-PP.md): a value with more digits than SQLite's REAL holds is refused (`Error::UnstorableValue`); Rails stores it cut and the created object keeps the assigned value | left: ours is the loud side. The write is refused, so no digits are lost; Rails stores a cut value while the object in memory keeps the full one | §10.1 |
| migrations | migration__test_migrator_one_up_with_exception_and_rollback, migration__test_migrator_one_up_with_exception_and_rollback_using_run, migration__test_migration_without_transaction | `failed-migration-message`: the caller gets the cause alone; Rails' message is `An error has occurred, this and all later migrations canceled:` (`all later migrations` without a transaction) and then the cause | none: the typed cause is kept (D5002) | §10.1 |
| migrations | migration__test_changing_columns, migration__test_changing_column_null_with_default | `bulk-schema-introspection-count` (PostgreSQL, see GAPS-PP.md): Rails counts its column lookups in the 3 and 5 statements; loco-orm reads the replayed catalog and sends fewer | left: only the number of lookups differs; the columns come from the replayed catalog | §10.1 |

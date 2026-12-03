# Gaps found while pilot-porting (PP)

Rows left unported (or ported around a workaround) because loco-orm lacks a capability. loco-orm/src was not changed.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| migrations | migration__command_recorder__test_invert_rename_table | an inverted op is described with the original target only (`rename_table old`); the inverse's arguments (new name, index columns, column types) are not observable | `Schema::recorded() -> Vec<RecordedOp { verb, args }>` with the inverse's arguments | §10.2 |
| migrations | migration__command_recorder__test_invert_add_index | same: `remove_index` inverse does not expose its columns | as above | §10.2 |
| migrations | migration__command_recorder__test_invert_change_table | same: L102 needs the inverted `remove_column`'s type (L107 portable alone) | as above | §10.2 |
| migrations | migration__change_table__test_change_changes_column | `change_table`'s TableBuilder has no `change` (nor `change_default` / `change_null`) | `TableBuilder::change(name, |c| ..)`, `change_default(name, from, to)`, `change_null(name, bool)` | §10.2 |
| migrations | migration__change_table__test_change_default_changes_column | as above | as above | §10.2 |
| migrations | migration__change_table__test_change_null_changes_column | as above | as above | §10.2 |
| migrations | migration__references_foreign_key__test_no_foreign_key_is_created_by_default | `references` always adds a foreign key; no opt-out (workaround: `big_integer(..).index()`) | `ReferenceBuilder::foreign_key(false)` | §10.3 |
| migrations | migration__index__test_add_index | index `length:` and `order:` options do not exist (ported without them) | `IndexBuilder::length(col, n)`, `IndexBuilder::desc(col)` | §10.3 |
| migrations | migrator__test_migrator_rollback | no `current_version`; ports derive it from `status()` | `Migrator::current_version() -> Result<i64>` | §10.4 |

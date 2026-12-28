# Gaps of the `querying` tests

Each row is a port that passes; the capability is the part of the Rails test it leaves out and says so in a comment.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | calculations__test_pluck_loaded_relation_multiple_columns, calculations__test_pick_loaded_relation_multiple_columns | `Loaded::pluck` / `pick` take one column | tuples of columns | |
| querying | calculations__test_ids_on_loaded_relation_with_includes_and_table_scope | `ids` and `pluck` of loaded rows are for plain rows, not for rows that carry loaded associations | both for the loaded form | |
| querying | calculations__test_select_avg_with_group_by_as_virtual_attribute_with_ar | `select_partial` takes a tuple of columns or one expression, and not after `group` | `ReadAs` in the tuple of `PartialColumns`, `Grouped::select_partial` | |
| querying | calculations__test_should_group_by_summed_association | `group_by_relation` counts only | `sum_by_relation(relation, column)` | |
| querying | relations__test_preloading_with_associations_default_scopes_and_merges | a relation loaded twice (by the default load and by `preload`) compiles, and its accessor is then ambiguous | one load per relation in `preload` and `merge` | |

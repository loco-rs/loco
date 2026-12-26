# Gaps, group associations

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | reflection__test_content_columns, reflection__test_content_columns_excludes_all_composite_primary_key_components | `content-columns`: `Model.content_columns`, the columns that are not a key, a foreign key, a counter or the inheritance column | `loco_orm::content_columns::<M>()` | - |
| associations | reflection__test_aggregation_reflection | `aggregation-list`: `reflect_on_all_aggregations`; `aggregate_of` describes one that the caller names | list the `Composed` types of a model | - |
| associations | reflection__test_foreign_key_is_inferred_from_model_name | `foreign-key-from-model-name`: the foreign key of a `has_many` comes from the struct's name, also when the model sets another `model_name` (Rails: `post_id` for `PostRecord` named `Post`); it does not compile without `foreign_key` | read `model_name` when the key is derived | - |
| associations | autosave_association__test_build_before_child_saved | `graph-has-one-replaces`: `Graph::has_one` on a stored owner leaves the old child linked, so the owner has two and reads the old one (Rails' `build_account` takes it out as `dependent` says; `build_replacing` does) | release the stored child in `Graph::has_one` when the child is new | - |
| associations | autosave_association__test_mark_for_destruction_is_ignored_without_autosave_true | `mark-without-autosave`: `Graph::mark_for_destruction` works on a relation without `autosave`: an invalid new child leaves the owner valid, and a valid one is not saved (Rails ignores the mark) | honour the mark only where the relation has `autosave` | - |

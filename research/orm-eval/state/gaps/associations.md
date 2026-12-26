# Gaps, group associations

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | reflection__test_aggregation_reflection | `aggregation-list`: `reflect_on_all_aggregations`; `aggregate_of` describes one that the caller names | left: a `Composed` impl is found by its type, and nothing registers it with the model; `aggregate_of` describes each one | - |
| associations | autosave_association__test_build_before_child_saved | `graph-has-one-replaces`: `Graph::has_one` on a stored owner leaves the old child linked, so the owner has two and reads the old one (Rails' `build_account` takes it out as `dependent` says; `build_replacing` does) | release the stored child in `Graph::has_one` when the child is new | - |
| associations | autosave_association__test_mark_for_destruction_is_ignored_without_autosave_true | `mark-without-autosave`: `Graph::mark_for_destruction` works on a relation without `autosave`: an invalid new child leaves the owner valid, and a valid one is not saved (Rails ignores the mark) | honour the mark only where the relation has `autosave` | - |
| associations | autosave_association__test_recognizes_inverse_polymorphic_association_changes_with_same_foreign_key | `graph-links-stored-child`: `Graph::has_one` and `has_many` on a stored owner, without `autosave`, answer `Ok` and leave an attached stored child unlinked (its foreign key is not written); a new owner, `autosave` and `assoc(rel).set(..)` link it | write the key when it is not the owner's, as `save_has_one_association` does | - |

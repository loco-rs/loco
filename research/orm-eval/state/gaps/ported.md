# Gaps, group ported

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | `graph-through-join-add-callbacks`: associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks | a target added through a `has_many :through` of an unsaved owner (`Graph::create(owner).through(rel, target)`) does not run the `before_add` / `after_add` of the join association; the rows are written without an error. `owner.assoc(rel).push(..)` on a stored owner runs them | run the join relation's add callbacks with the join row in `Graph::save` | n/a |
| associations | `record-not-found-names-missing-id`: associations__has_many_through_associations__test_collection_singular_ids_setter_raises_exception_when_invalid_ids_set, associations__has_many_through_associations__test_collection_singular_ids_through_setter_raises_exception_when_invalid_ids_set | the `RecordNotFound` message of `set_ids` / `set_ids_by` lacks Rails' last sentence, which names the missing key (`Couldn't find Developer with id -9999.`) | add the missing keys to the message | n/a |

# Gaps, group ported

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | `graph-through-join-add-callbacks`: associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks | a target added through a `has_many :through` of an unsaved owner (`Graph::create(owner).through(rel, target)`) does not run the `before_add` / `after_add` of the join association; the rows are written without an error. `owner.assoc(rel).push(..)` on a stored owner runs them | run the join relation's add callbacks with the join row in `Graph::save` | n/a |
| adapters | `range-empty-text-is-empty`: adapters__postgresql__range__test_empty_string_range_values | `"".parse::<PgRange<i32>>()` is `PgRange::Empty` and stores `empty`; Rails stores NULL for `""`, so `IS NULL` finds the row there and not here. No error | `""` is no range: a parse error, or a cast of the text that gives `None` | n/a |

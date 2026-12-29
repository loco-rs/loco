# Gaps, group querying_relation

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| relations | relations__test_scoped_first (`query-remembers-first`) | `relation.first` called twice on one relation is one statement in Rails, which keeps the row in the relation. A `Query` is a value taken by each read and keeps nothing, so the second `first` is a second statement; the row itself is what a program keeps | `Loaded` for the rows of a whole query | - |
| relations | relations__test_typecasting_where_with_array (`finder-casts-text`) | `where(id: ["1-as-a-slug"])` casts each text to a key (D3302) | a condition that takes an `AttributeInput` | - |
| relations | readonly__test_readonly_scoping (`readonly-scope`) | `Post.readonly(true).scoping { }`: a `ReadonlyQuery` has no `scoping` | `ReadonlyQuery::scoping` | - |
| relations | relation__order__test_order_with_association_alias (`include-joins-under-association-name`) | an order on an included association joins it under the association's name. The port asks for the join with `eager_load_as` (D6251) | `includes_as`, joined when the query refers to the name | - |
| relations | relation__load_async__test_async_query_executor_and_configuration (`pool-settings-readback`) | `min_threads` and `max_threads` of an open pool. A connected `Db` does not give its settings back | `Db::pool_settings()` | - |

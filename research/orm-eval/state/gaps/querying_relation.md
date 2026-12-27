# Gaps, group querying_relation

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | relations__test_scoped_first | `relation-keeps-first`, both databases: `first` twice on one query sends two statements. Rails' relation keeps the row it took (`@take`, `@offsets`) and answers the second call from it. A `Query` is a value: `first` takes it, and a clone knows nothing of the other | keep the row, or `load()` the query and read `records()` | n/a |

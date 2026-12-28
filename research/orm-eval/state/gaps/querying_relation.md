# Gaps, group querying_relation

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| relations | relations__test_scoped_first (`query-remembers-first`) | `relation.first` called twice on one relation is one statement in Rails, which keeps the row in the relation. A `Query` is a value taken by each read and keeps nothing, so the second `first` is a second statement; the row itself is what a program keeps | `Loaded` for the rows of a whole query | - |

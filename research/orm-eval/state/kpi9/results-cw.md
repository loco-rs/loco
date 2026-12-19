# KPI 9 results — CW, tasks 11-20

Solvers: 10 fresh Sonnet subagents, guide + api-index only, nothing compiled by the solver.
Files: `~/kpi9-cw/tests/tNN.rs` (scratch crate over `loco-orm` by path, in-memory SQLite). Compiled and run afterwards by CW.

| # | task | first try | error class | guide section it should have found |
|---|---|---|---|---|
| 11 | timestamps | pass | | |
| 12 | enum column | pass | | |
| 13 | upsert | repair-1 | macro error "field `key` collides with a model verb" (E: proc-macro) | basics §2.2 reserved-field list (omitted `key`) |
| 14 | JSON column | pass | | |
| 15 | counter cache | pass | | |
| 16 | soft delete | pass | | |
| 17 | pagination | pass | | |
| 18 | optimistic locking | pass | | |
| 19 | migration | FAIL (needs 2 edits) | E0061 `index_name_exists` takes 2 args; E0277 `String: FromRow` (+E0599 `first`) | migrations "Reading the schema back" (showed 1 arg); querying raw-SQL section (one column is `(T,)`) |
| 20 | raw SQL | repair-1 | E0283 `bind_null()` cannot infer `T` | querying raw-SQL section (`bind_null::<T>()`) |

First try: 7 of 10. Repairable with one edit: 9 of 10 (t19 needed two).

## Failure classes

1. **Guide shows a wrong signature**: `index_name_exists("by_slug")`; the method takes `(table, name)`. Fixed in migrations.md.
2. **Raw reads of one column**: a bare `String` is not a `FromRow`; the guide only showed tuples of two or more. Added a `(String,)` example in querying.md.
3. **`bind_null` needs a type**: example added with `bind_null::<String>()`.
4. **Reserved field names**: the macro error is clear, but the guide's list omitted `key`, the most natural column of a settings table. basics.md now names it.

All four are documentation gaps; no code changed. Decision: D1501.

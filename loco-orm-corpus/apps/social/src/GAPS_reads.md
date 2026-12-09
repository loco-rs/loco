# social reads 01-21: typed-API gaps

Steps 01-21 run through `src/steps_r.rs` (typed loco-orm). No `raw::query` remains in them.
A step below is counted `deferred(<feature>)`, not `agree`, because one fragment is hand-built.

| Step | Missing in loco-orm | Used instead |
|---|---|---|
| social.03 | `keyset(n)` pagination verb (docs: "planned (deferred: keyset-pagination)") | explicit `created_at < t OR (created_at = t AND post_id < id)` typed condition in `home_page` |
| social.04 | same (keyset walk is compared with an offset walk) | same hand-written cursor; the offset walk is typed (`limit/offset`) |
| social.17 | a day-bucket expression that runs on SQLite; `extract(DatePart::Date, ..)` is the only form and is broken there (bug below). Window functions over a grouped day bucket were therefore not exercised | typed fetch of `posts.created_at`, grouping by day plus LAG / running SUM in the application |

Not gaps, but worth knowing (typed, output identical):
- social.10: no `limit_per_parent` (docs: deferred eager-load-options); a CTE shape model with `row_number().over(..)` and `rn <= 3` is used.
- social.18: same CTE form for `dense_rank()`.
- social.19: the correlated per-user recount is done as a grouped typed query plus an application comparison (no correlated scalar in a select list on `Query`).
- social.07/08: alias-only terms of a `join_as` condition cannot be `&`-combined with a condition on another table (the alias type has no `ScopeKey`); they are moved into a separate `.filter(..)`.

## date-functions (step 17)

`extract(DatePart::Date, col)` renders `EXTRACT(DATE FROM col)` on every dialect, by design (Arel parity, pinned by
`loco-orm/tests/cw_extract.rs`); SQLite rejects it. There is no typed SQLite day-bucket function, so step 17 groups
by day in the application over a typed `created_at` fetch. Missing feature: a dialect-aware `date(x)` / `strftime`
expression. (A stale doc comment on `expr::extract` claiming a strftime fallback was corrected.)

# callbacksx3 — halting inside `around_*`, `after_touch` chains, `before_destroy` halts with dependents (D2207)

Fixed NOW 2026-03-01 12:00Z. Every callback logs its name; a task title `halt:<stage>` makes that stage halt.
`publishers` <- `authors` (`belongs_to :publisher, touch: true`) <- `books` (`belongs_to :author, touch: true`), each with an
`after_touch`; `owners` -> `parcels` and `authors` -> `books` are `dependent: :destroy`, `authors` with its `before_destroy`
declared before the `has_many` and `owners` with it declared after; `tasks` carry the around callbacks.

Not repeated here, because `callbackscope` (D1925) has them: `after_initialize` / `after_find` on load and `includes`, `if:` /
`unless:` arrays and procs, a halted destroy with a `dependent: :destroy` child.

| step | covers |
|---|---|
| X01-X02 | `around_save` that does not yield: the outer one, the inner one (the outer's after half still runs) |
| X03-X05 | the same in `around_create`, `around_update`, `around_destroy` |
| X06 | `touch` on a book: the `after_touch` chain up to the publisher, each `updated_at` |
| X07 | create, update (changed and unchanged) and destroy of a book touch the author and the publisher |
| X08 | `touch` of a named column and of an explicit time |
| X09 | `before_destroy` halt declared before the dependents: the books survive, none is destroyed |
| X10 | `before_destroy` halt declared after the dependents: the parcels were destroyed, the transaction rolls them back Cov: C.tx, C.tx.failed |

# callbackhalt — halting, return values, `prepend: true`, `update_columns` and around callbacks (D1917)

Fixed NOW 2026-03-01 12:00Z. `notes` (`title`, `hits`, managed timestamps), seeded `alpha`, `beta`, `gamma`
with `updated_at` 2026-02-01. Every callback logs its name; a title `halt:<stage>` makes that stage
`throw(:abort)`; `raise` raises in `after_save`.

Loco returns `Err` where Rails returns `false`; a step prints `failed`/`ok` for the boolean forms and
`{"kind","message"}` for the bang forms (`RecordNotSaved` `not_saved`, `RecordNotDestroyed`
`not_destroyed`), message included.

| step | covers |
|---|---|
| H01 | `create` halted by the second `before_save`: `false`, the third `before_save` does not run, nothing stored |
| H02 | `create!` halted by `before_create`: `RecordNotSaved` "Failed to save the record" |
| H03 | `update`/`update!` halted by `before_update`: the row keeps its title |
| H04 | `destroy!` halted by the second `before_destroy`: `RecordNotDestroyed`, no around, no `after_destroy` |
| H05 | `before_validation` halt: `save!` |
| H06 | halting order: a halt in the first `before_save`, one in `before_create` after every `before_save` |
| H07-H08 | `prepend: true` on `before_validation`, `before_save`, `around_save`, `before_destroy`; an `after_save` with `prepend: true` keeps its place |
| H09-H10 | `update_columns` / `update_column`: no callbacks, no validation, no `updated_at`; a halting title is written |
| H11 | an exception in `after_save` unwinds through the `around_save` callbacks |
| H12 | a halted create inside an outer transaction does not roll the outer one back Cov: C.tx |

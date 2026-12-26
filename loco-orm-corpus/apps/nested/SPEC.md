# nested — accepts_nested_attributes_for, autosave errors, dependent (D1859)

Captains have many birds (`allow_destroy`, `limit: 3`, `reject_if: :all_blank`, `index_errors`), many toys
(`reject_if` a proc, no `allow_destroy`) and one ship (`update_only`); a ship belongs to a captain (nested).
Yards have sheds (`dependent: :destroy`), bins (`:delete_all`), tags (`:nullify`), locks
(`:restrict_with_error`) and docks (`:restrict_with_exception`).

| step | covers |
|---|---|
| N01-N03 | create with nested records; update by `id`, `_destroy`, add; `:all_blank` skipped |
| N04-N05 | `limit` exceeded (`too_many_records`, nothing written); an `id` of another owner (`not_found`) |
| N06-N07 | validation errors bubble to the owner: `birds[1].name` with `index_errors`, `toys.name` without |
| N08 | `update_only` has_one: updated whatever the `id` says |
| N09-N10 | `reject_if` proc; `_destroy` without `allow_destroy` is ignored |
| N11 | destroy an owner: destroy / delete_all / nullify children Cov: S.rel.fanout |
| N12-N15 | restrict_with_error and restrict_with_exception refuse; an empty owner goes; after removing the restricting rows the owner goes |
| N16-N18 | `belongs_to` nested creates the owner; exactly `limit` records; `_destroy` as a form sends it (`"0"`, `"false"`, `"true"`) |

Result: 18 steps, 0 differences on SQLite and PostgreSQL. No Loco defect found.

Not covered (Rails has, Loco does not; listed in D1859.md): `dependent: :destroy_async`; nested attributes of nested
attributes; `limit` as a proc or method; `reject_if` reading the owner.

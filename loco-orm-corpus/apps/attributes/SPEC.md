# Attributes corpus app (D1851)
One table, `products`, exercises the attribute API and dirty tracking. Steps A01..A18 follow CONVENTIONS; one database per
side, steps in id order (A15 and A16 see what A14 and A15 wrote).

Columns: `name` (normalized: squish), `sku` (strip, upcase), `price` (custom `:cents` type: a string casts to cents), `tags`
(`serialize :tags, type: Array, coder: JSON` over text), `settings` (json, `store_accessor :settings, :color, :size`),
`status` (`enum`, string values, `prefix: true`, `validate: true`), `kind` (`enum`, integer values, `suffix: true`),
`code` (`attr_readonly`, with `raise_on_assign_to_attr_readonly = true`), `stock`.

| step | covers |
|---|---|
| A01, A02 | normalizers on assignment and on a lookup value |
| A03, A04 | the custom type: cast, dirty, stored value, default |
| A05, A06 | a serialized array: write, stored text, default, nil |
| A07, A08 | store accessors: read, write, changed, empty store |
| A09 to A11 | enums: prefix predicates and scopes, suffix bang setters, `validate: true` |
| A12, A13 | `attr_readonly`: assignment refused; other columns update |
| A14 to A18 | `changes`, `will_save_change_to_x?`, `x_in_database`, `saved_changes`, `previous_changes`, `attribute_before_last_save`, `restore_attributes`, a normalized no-op assignment, saved changes of an enum and a custom type |

Divergences by design: A11 (a Loco enum cannot hold an unknown value; `Status::from_name` returns `None`, reported as the validation
error) and A12 (a readonly column has no setter on a changeset: compile-fail, ui probe `xa_21_readonly_setter`; the step reports the
refusal Rails raises). Both are classified `deferred`, not agree.

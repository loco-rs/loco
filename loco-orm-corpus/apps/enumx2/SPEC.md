# enumx2: enum, second pass (D1935)

The posts table of `enumsx` (D1876), with the enum edges `enumsx` does not touch. Steps X01..X15, each on SQLite and PostgreSQL:

| step | covers |
|---|---|
| X01 | dirty tracking before the save: `changed`, `state_was`, `state_change`, `will_save_change_to_state?`, `state_changed?(from:, to:)`, `changes`, `restore_state!` (labels, not integers) |
| X02 | after the save: `saved_changes`, `saved_change_to_state`, `state_previously_was`, `saved_change_to_state?(to:/from:)`, a callback reading them |
| X03 | assigning what the column holds is not a change (string, symbol, integer) |
| X04 | `in_order_of` over an integer and a string enum Cov: S.enum.values, S.sort.ties |
| X05 | `find_or_create_by` and `create_with` with labels |
| X06 | `where.not`, `or`, `excluding`, `not_` scopes, `where(state: [:draft, nil])` Cov: S.enum.values, S.null.in_predicate |
| X07 | `insert_all` / `upsert_all` with labels and integers Cov: S.enum.values, S.bulk.sizes |
| X08 | the mapping (`Post.states`): keys, values, lookups both ways, a PG enum Cov: S.enum.values |
| X09 | `group` / `having` / `order` by an enum Cov: S.enum.values |
| X10 | an explicit nil beats the attribute default Cov: S.null.heavy |
| X11 | finders and counts by label |
| X12 | `before_save` / `after_save` reading labels and `state_changed?` of the save in progress, on a no-op save |
| X13 | `update_columns` (no callbacks), `update_attribute` (callbacks, no validation) |
| X14 | `distinct` and `pluck` of two enum columns, `maximum` / `minimum` Cov: S.enum.values |
| X15 | scopes that build with their label, `not_` scopes that do not |

Intentional differences (nothing to fix; the typed API cannot say them):
- `where(state: :bogus)` and `exists?(state: :bogus)`: Rails casts an unknown label to NULL and matches the NULL rows. Loco cannot name a label that is not a variant (`spec:type-guaranteed:no-generated-enum-methods`), so no step prints it.
- `insert_all([{..}])` stores only the hash's keys, Rails' attribute defaults (`review: :pending`) are not applied. `Post::new()` is a `Post.new`: it carries them, so the Ruby hashes of X07 name `review: "pending"`.
- `Post.group(:state).count` keys are labels; the NULL group has the key `nil`. Both sides print it as `""` and sort in application code (NULL placement differs between SQLite and PostgreSQL).

Result: 15 steps, 0 differences on SQLite and PostgreSQL.

# enumsx: enum edge cases (D1876)

No clock. One table, `posts`, with eight enum columns declared the Rails way (`ruby/run.rb`) and as typed
`#[db_enum]` columns on the Loco side. The seed has six posts (alpha .. zeta) spread over every value and a few NULLs.

| column | Rails | Loco |
|---|---|---|
| `state` | `enum :state, {draft: 0, published: 1, archived: 2}, default: :draft` | `#[db_enum(int)] State`, `#[column(initial = ..)]` |
| `kind` | string backing, nullable | `#[db_enum] Kind` |
| `level`, `tier`, `stage`, `grade` | `prefix: true`, `suffix: true`, `prefix: :phase`, `suffix: :medal` | no generated names: the typed form is `Post::level.eq(Level::High)` |
| `visibility` | `scopes: false, instance_methods: false` | the same typed form (nothing is ever generated) |
| `review` | `validate: true` | `Review::from_db` is the parse; `None` is the validation error |
| `mood` | PostgreSQL enum type (text with a check on SQLite) | `#[db_enum(native = "mood_type")]` |

Generated-method presence (`respond_to?`) is type-guaranteed in Rust (`spec:type-guaranteed:no-generated-enum-methods`), so no step prints it.

| step | covers |
|---|---|
| S01 | attribute default, create with and without a value |
| S02 | integer backing: assign by label, string, integer |
| S03 | string backing, nil Cov: S.enum.values, S.null.heavy |
| S04 | scopes and `not_` scopes, chained |
| S05 | predicates and bang setters |
| S06 | `prefix: true` |
| S07 | `suffix: true`, custom prefix, custom suffix |
| S08 | `scopes: false`, `instance_methods: false` |
| S09 | `validate: true`: a validation error; without it an invalid assignment raises (`validation:invalid_enum`) Cov: S.enum.values |
| S10 | `where` with symbol / string / array / nil / `not` Cov: S.enum.values, S.in.empty, S.null.in_predicate |
| S11 | enum keys in group, pluck, order, distinct, min/max Cov: S.enum.values |
| S12 | enum on a PostgreSQL enum type Cov: S.enum.values |
| S13 | `update_all`, `update_columns`, build through a scope |
| S14 | an integer in the table that no label names Cov: S.enum.values |

Result: 14 steps, 0 differences on SQLite and PostgreSQL. S14: an `Option<E>` field reads a stored value that names no label as `None`
(Rails: `nil`); a required `E` field keeps `Error::Decode` (Rust has no nil). Built: `EnumLabels` (`label`, `from_label`, `LABELS`) on every
`#[db_enum]`, `validate::enum_label` (`validate: true`), and the `Option` read (D1876, superseding D191 for `Option` fields).

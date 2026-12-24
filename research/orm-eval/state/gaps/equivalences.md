# Gaps, group equivalences

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | associations__inverse_associations__test_has_many_inverse_of_derived_automatically_despite_of_composite_foreign_key, associations__inverse_associations__test_belongs_to_inverse_of_derived_automatically_despite_of_composite_foreign_key | `automatic-inverse-of-a-composite-key`: Rails finds the inverse of an association with a composite foreign key by itself; loco-orm needs `inverse_of`. The models of the port (`src/ar/cr.rs`) declare it by hand, so its checks do not show that it is found | none: the macro finds it, as it does for a key of one column. Then remove `inverse_of` from `cr.rs` and the two `gap` calls | - |
| adapters | adapters__postgresql__enum__test_schema_dump_added_enum_value | `add-enum-value`: a migration has no `add_enum_value`; the port writes the `ALTER TYPE .. ADD VALUE` statements by hand (PostgreSQL) | `s.add_enum_value("mood", "angry")`, with `before` / `after` / `if_not_exists` | - |

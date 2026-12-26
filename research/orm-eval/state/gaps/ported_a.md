# Gaps, rows whose port asserted less than Rails

The ports below check what Rails checks; they stop at the gap until loco-orm has the behaviour.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| migrations | migration__check_constraint__test_check_constraints | `check-constraint-pretty`, PostgreSQL: Rails reads `pg_get_constraintdef(oid, true)`, so the expression reads `WHEN price IS NOT NULL`; loco-orm reads it without `true` and answers `WHEN (price IS NOT NULL)` | none: pass `true` in `render/reflect.rs` | - |
| associations | associations__has_many_associations__test_build_from_association_sets_inverse_instance | `built-record-inverse`: a record built through an association cannot give its owner back; Rails answers the owner object from `bulb.car` | `built.related(R)` or an inverse on `Built` | - |
| associations | associations__has_many_associations__test_build_from_polymorphic_association_sets_inverse_instance | `built-record-inverse`: a record built through an association cannot give its owner back; Rails answers the owner object from `bulb.car` | `built.related(R)` or an inverse on `Built` | - |

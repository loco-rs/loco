# TRIAGE-AT-D (D254): attributes area, three files moved to scope "in"

| status | attributes_test (39) | multiparameter_attributes_test (37) | aggregations_test (25) |
|---|---|---|---|
| port | 4 | 0 | 10 |
| compile-fail | 0 | 0 | 0 |
| na(R04) | 2 | 0 | 1 |
| na(R09) | 5 | 0 | 1 |
| na(R15) | 1 | 0 | 0 |
| na(R17) (D205) | 3 | 0 | 2 |
| deferred(attribute-api) | 19 | 0 | 0 |
| deferred(virtual-attributes) | 4 | 0 | 0 |
| deferred(time-zone-aware) | 1 | 0 | 0 |
| deferred(multiparameter-attributes) | 0 | 37 | 0 |
| deferred(composed-assign) | 0 | 0 | 11 |

Slugs: `attribute-api` = model-level `attribute :x, type, default:, limit:` (type override over a column, default override, defaults as procs, `type_for_attribute`, `attribute_names` / `column_defaults`, before_type_cast); `virtual-attributes` and `time-zone-aware` are existing slugs; `composed-assign` = assigning a `composed_of` value (or nil, converter, constructor option) writes its mapped columns (the `Composed` trait has only `matches`, `blank`, `compose`, `aggregate`); `multiparameter-attributes` = `attributes=` taking `"col(1i)"` / `"agg(1)"` keyed maps.

R17 rows (D205, all `spec:type-guaranteed:`): `static-attributes` (attributes_test `caches_are_cleared`, `attributes_added_after_subclasses_load_are_inherited`), `attribute-type` (`unknown_type_error_is_raised`), `composed-non-nil` (aggregations `nil_raises_error_when_allow_nil_is_false`, `nil_return_from_converter_results_in_failure_when_allow_nil_is_false`).

Dialects: array/range type rows carry `dialects = ["postgres"]`. `overloading_boolean_types` is MySQL-only (in neither trace), na(R15). No Rails skips in any trace (all outcomes pass).

Decision is D254 on every row except R17 (D205). Script: scratchpad triage.py (idempotent regex over status/decision/dialects/tags; scope flipped to "in").

## Unsure rows
- All 37 `multiparameter_attributes__*`: SPEC-CAPS.md:325 and SPEC §12 say `attributes=` from a string-keyed hash is NOT provided (na(R03), string column names are excluded by D61). Triaged deferred(multiparameter-attributes) per the coordinator's hint; if the owner holds the exclusion, all 37 become na(R03). The four tz-aware rows (`..._time_zone_aware_attributes`, `..._and_invalid_time_params`, `..._skip_time_zone_conversion_for_attributes`, `..._time_only_column_...`) carry tag `also:time-zone-aware`. `test_multiparameter_assigned_attributes_did_not_come_from_user` (`came_from_user?`) could be na(R11).
- `attributes__test_nonexistent_attribute`: port (virtual Decimal via `#[transient]`); its `UnknownAttributeError` half is a compile error (tag `also:compile-fail-unknown-attribute`); no trybuild probe exists.
- `attributes__test_.type_for_attribute_supports_attribute_aliases`: port (alias const has the column's type); could be deferred(attribute-api).
- `attributes__test_user_provided_defaults_are_persisted_even_if_unchanged`: port via `#[column(generate = f)]`; Rails reads the default at `new`, Loco fills at create (so `test_changing_defaults` is deferred).
- `attributes__test_attributes_not_backed_by_database_columns_properly_interact_with_mutation_and_dirty`: in-place `<<` mutation detection is Ruby-specific; could be na(R09).
- `attributes__test_attributes_do_not_require_a_type` (untyped attribute, na(R04)) and `..._serialize_boolean_for_both_string_types` (na(R04)).
- The two R17 `composed-non-nil` rows and the two `static-attributes` rows: type-guaranteed argument depends on a future composed setter / on D205 accepting runtime class mutation as type-guaranteed; fallback is deferred(composed-assign) / na(R10).
- `aggregations__test_assigning_hash_without_custom_converter`: na(R04) (hash coerced by `to_s`).

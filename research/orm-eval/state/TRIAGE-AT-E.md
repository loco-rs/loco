# TRIAGE-AT-E (unit AT, D254): precision / date-time / boolean / binary / numeric / type files

95 rows in 17 files, all moved to scope "in". Script: scratchpad triage.py (idempotent, keyed by file and ruby name).
Totals: port 19, na(R04) 52, na(R11) 3, na(R10) 1, na(R15) 3, na(R17) 8, deferred(column-precision-cast) 7, deferred(precision-range-check) 2, compile-fail 0.

| file | port | compile-fail | na | deferred |
|---|---|---|---|---|
| date_time_precision_test | 6 | 0 | R04 4, R17 3 (12.20) | column-precision-cast 4, precision-range-check 1 |
| time_precision_test | 4 | 0 | | column-precision-cast 3, precision-range-check 1 |
| date_time_test | 2 | 0 | R04 6, R17 2 (12.20) | |
| date_test | 0 | 0 | R04 2, R11 1 | |
| boolean_test | 1 | 0 | R04 3, R11 1 | |
| binary_test | 2 | 0 | R04 1 | |
| numeric_data_test | 2 | 0 | R04 1, R17 1 (type-guaranteed:decimal-no-nan) | |
| type_test | 0 | 0 | R04 3 | |
| types_test | 1 | 0 | | |
| type/type_map_test | 0 | 0 | R04 18 | |
| type/adapter_specific_registry_test | 0 | 0 | R04 11 | |
| type/date_time_test | 1 | 0 | R04 1 | |
| type/integer_test | 0 | 0 | R04 1, R17 1 (type-guaranteed:typed-field-range) | |
| type/string_test | 0 | 0 | R17 1 (12.8) | |
| type/time_test | 0 | 0 | R04 1, R11 1 | |
| type/unsigned_integer_test | 0 | 0 | R15 3 | |
| type_caster/connection_test | 0 | 0 | R10 1 | |

Dialects: postgres-only (Rails `current_adapter?(:PostgreSQLAdapter)`, absent from the sqlite trace) set on 9 rows: the timestamptz variants, the two `*_with_zero_should_be_dumped`, `test_numeric_fields_with_nan`.

Rules applied: string/blank/Date-for-Time/multiparameter casting into a typed attribute is na(R04)/R11 (Loco setters are typed; SPEC 9.2 never rounds a decimal on write); Time.zone / default_timezone rows are R17 spec:12.20; Type/TypeMap/AdapterSpecificRegistry are runtime registries with no column-codec counterpart (R04); UnsignedInteger is the MySQL-only type and SPEC 3.1 has no u32 (R15). Schema-dump rows are port (dump shipped, SPEC 10.9). Missing per-column precision cast and builder precision range check are deferred.

## Unsure rows
- date_time_precision_test__test_datetime_precision_is_truncated_on_assignment and the other column-precision-cast rows: the model field is a microsecond Timestamp with no per-column precision, so in-memory truncation to the declared precision does not exist. Could instead be an intentional divergence (R17) if the coordinator declares one.
- date_time_precision_test__test_invalid_datetime_precision_raises_error, time_precision_test__test_invalid_time_precision_raises_error: `precision(7)` is not validated in the builder; PostgreSQL rejects it, SQLite accepts. deferred(precision-range-check) assumes a builder check is wanted.
- numeric_data_test__test_numeric_fields_with_nan: R17 type-guaranteed (rust_decimal has no NaN), but "feature missing" reading would be deferred.
- numeric_data_test__test_numeric_fields_with_scale: R04 because SPEC 9.2 refuses to round on write; could be deferred(decimal-scale-round) instead. The Rails NumericData model also has decimal(55,0) and unbounded columns, so the port needs its own table.
- type/integer_test__test_values_which_are_out_of_range_can_be_re-assigned: R17 type-guaranteed:typed-field-range; compile-fail (out-of-range literal) is the alternative.
- date_time_test__test_high_precision_current_timestamp: port assumes a typed SQL `now()` expression in a projection exists (not verified in src).
- types_test row: port assumes a custom SqlType on a transient field reassigns without serializing.
- date_time_test__test_saves_both_date_and_time: port (instant round trip, year 1807); the env TZ and default_timezone parts are irrelevant to UTC-only Loco.
- boolean_test__test_boolean_without_questionmark: R11 (read_attribute on `Class.new(Boolean)`); R05 is the alternative.

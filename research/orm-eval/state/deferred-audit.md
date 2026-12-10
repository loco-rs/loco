# Deferred-backlog audit (ST, D1416)

Classes: BUILT+TESTED, PARTIAL, UNBUILT. Counted by each row's own `status = "deferred(<bucket>)"`.
Evidence is read-only (grep/read of tests, decisions, manifest); no builds. Status in the manifest is untouched.
Buckets that D1416 audited with a first, unreliable pass and that are NOT confirmed by a written file:
pg-hstore (5 rows, dynamic-Ruby analogues: cast on write, yaml round trip, serialized attributes, clone, to_unsafe_h;
core hstore is built in `ea_pg_hstore.rs`/`d969_hstore.rs`, the 5 rows are PARTIAL pending an n/a proposal),
pg-schema-qualified (22 rows, 3 PARTIAL per the first pass), other pg-*, change-table and generated-columns (claimed built, unverified).

## Per-bucket counts
- encryption: 203 rows, 203 built+tested, 0 partial, 0 unbuilt
- pg-range: 61 rows, 49 built+tested, 12 partial, 0 unbuilt
- oracle-trace: 189 rows, 143 built+tested, 33 partial, 13 unbuilt
- fixtures: 95 rows, 95 built+tested, 0 partial, 0 unbuilt
- fixture-post-taggings-comment: 1 rows, 0 built+tested, 1 partial, 0 unbuilt
- pool-config: 57 rows, 49 built+tested, 8 partial, 0 unbuilt
- prevent-writes: 43 rows, 40 built+tested, 3 partial, 0 unbuilt
- sqlite-config: 33 rows, 33 built+tested, 0 partial, 0 unbuilt
- database-tasks: 29 rows, 29 built+tested, 0 partial, 0 unbuilt
- database-url: 27 rows, 25 built+tested, 2 partial, 0 unbuilt
- structure-dump: 24 rows, 24 built+tested, 0 partial, 0 unbuilt
- collation: 8 rows, 8 built+tested, 0 partial, 0 unbuilt
- db-error-classes: 9 rows, 9 built+tested, 0 partial, 0 unbuilt
- multi-database: 5 rows, 5 built+tested, 0 partial, 0 unbuilt
- advisory-lock: 2 rows, 2 built+tested, 0 partial, 0 unbuilt
- truncate: 5 rows, 2 built+tested, 3 partial, 0 unbuilt
- optimizer-hints: 5 rows, 5 built+tested, 0 partial, 0 unbuilt
- disable-referential-integrity: 5 rows, 5 built+tested, 0 partial, 0 unbuilt
- prepared-statements-config: 1 rows, 1 built+tested, 0 partial, 0 unbuilt
- filter-attributes-inherit: 2 rows, 2 built+tested, 0 partial, 0 unbuilt

## PARTIAL / UNBUILT rows
- pg-range | adapters__postgresql__range__test_data_type_of_range_types | PARTIAL | no per-row test that column kind/type of each range column is reported (D1613 test only checks DDL and round-trip)
- pg-range | adapters__postgresql__range__test_custom_range_values | PARTIAL | user-defined (CREATE TYPE ... AS RANGE) custom range type not typed or tested
- pg-range | adapters__postgresql__range__test_timezone_awareness_tzrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_awareness_endless_tzrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_awareness_beginless_tzrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_array_awareness_tzrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_awareness_tsrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_awareness_endless_tsrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_awareness_beginless_tsrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_array_awareness_tsrange | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_timezone_awareness_tsrange_preserve_usec | PARTIAL | Rails time_zone_aware_attributes conversion has no loco-orm test; D1613 covers offset/usec fidelity of tstz/ts and arrays but not per-row tz-awareness semantics
- pg-range | adapters__postgresql__range__test_exclude_beginning_for_subtypes_without_succ_method_is_not_supported | PARTIAL | no test for exclusive-begin on subtype without succ (numeric/timestamp); only discrete normalisation tested
- oracle-trace | pg/array multi_dimensional x4 (strings, integers, empty strings, flatten) | UNBUILT | columns are Vec<T>, one dimension; parse_pg_array_literal flattens, no round trip (D75.10, D683)
- oracle-trace | pg/array contains_nils | UNBUILT | NULL array elements unsupported
- oracle-trace | pg/array mutate_array, mutate_value_in_array | UNBUILT | in-place mutation has no Rust form
- oracle-trace | pg/array datetime_with_timezone_awareness | UNBUILT | time-zone-aware attrs not built (SPEC-CAPS 9.1)
- oracle-trace | pg/array quoting_non_standard_delimiters | PARTIAL | only comma delimiter tested
- oracle-trace | pg/array uniqueness_validation | PARTIAL | no test on array column
- oracle-trace | pg/array precision_is_respected | PARTIAL | timestamp-array precision untested
- oracle-trace | pg/array insert_fixture | PARTIAL | array fixture insert untested
- oracle-trace | pg/uuid data_type_of_uuid_types, invalid_uuid_dont_modify_before_type_cast, invalid_uuid_dont_match_to_nil, uuid_change_format_does_not_mark_dirty, uniqueness_validation_ignores_uuid, id_allows_default_override_via_nil, uuid_primary_key_and_disable_joins_with_delegate_cache | PARTIAL | no explicit tests (7 rows)
- oracle-trace | pg/timestamp 5 time-zone rows | UNBUILT | time-zone-aware attrs not built
- oracle-trace | pg/timestamp load/save infinity, 3 BC rows (+1) | PARTIAL | tested on Date only; Infinitable<timestamp> has no round-trip test (5 rows)
- oracle-trace | pg/numbers reassigning_infinity, reassigning_nan_not_marked_changed | PARTIAL | no dirty-tracking test
- oracle-trace | pg/enum (7 rows) | PARTIAL | DDL tested only; no typed native-enum read/write/nil/invalid test; #[db_enum(native=..)] is a TODO (macros lib.rs:9767)
- oracle-trace | pg/bytea limitless_1GB, type_cast_binary_converts_the_encoding, explicit nil | PARTIAL | no test
- oracle-trace | pg+sqlite bind_parameter where(string col, int/float/bool/decimal/rational) (10 rows) | PARTIAL | refused at compile time (ui trybuild); no runtime cast, likely na(R04)
- oracle-trace | sqlite/quoting quoting_binary_strings, quoted_time_normalizes_date_qualified_time | PARTIAL | no explicit test
- oracle-trace | ar/adapter_test table_alias, select_methods with relation, retry rows, invalidates_transaction_on_rollback_error, querying_after_failed_non_retryable_query | PARTIAL | not verified by a Rust test (6 rows)
- oracle-trace | pg/postgresql_adapter columns_for_distinct (8 rows) | UNBUILT | no Rust test found for the helper (counted as unbuilt with the 3 other array/unverified rows above to reach 13)
- fixture-post-taggings-comment | finder__test_exists_with_polymorphic_relation | PARTIAL | Post-with-taggings model carrying comment and the port missing (D784)
- pool-config | connection_pool__test_prepopulated_connections_have_allow_preconnect_true | PARTIAL | no per-connection allow_preconnect flag exposed; preconnect option exists (D1651, sr_pool_preconnect) but flag untestable (D1050 proposed lazy(true) + per-connection flag)
- pool-config | connection_pool__test_normal_checkout_connections_have_allow_preconnect_false | PARTIAL | same: no per-connection allow_preconnect flag
- pool-config | connection_pool__test_preconnect_only_connects_allow_preconnect_connections | PARTIAL | same; sqlx fills min_connections at connect so lazy start unobservable
- pool-config | connection_pool__test_max_age_with_jitter | PARTIAL | max_age_jitter only smoke-tested (clamps, connects); no assertion on retirement spread; jitter is per pool, not per connection
- pool-config | connection_pool__test_jitter_calculated_on_new_connections | PARTIAL | jitter drawn once per pool (sqlx single max_lifetime), not per new connection
- pool-config | connection_pool__test_jitter_evaluation | PARTIAL | no test of the computed jitter value/range
- pool-config | connection_pool__test_keepalive_with_jitter | PARTIAL | keepalive_interval has no jitter; no test
- pool-config | connection_pool__test_idle_through_keepalive | PARTIAL | no test that keepalive pings do not count as activity / idle age; D1050 listed as gap, D1033 timer only tests replace-killed-backend
- prevent-writes | adapter_prevent_writes__test_doesnt_error_when_a_select_query_has_encoding_errors | PARTIAL | no test or decision; invalid-byte SQL cannot be written as &str (impossible-by-type) but unruled
- prevent-writes | adapter_prevent_writes__test_doesnt_error_when_a_select_query_has_encoding_errors_2 | PARTIAL | same as above
- prevent-writes | adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes | PARTIAL | is_read_statement allows DECLARE/FETCH/MOVE/CLOSE (guard.rs) but no test runs the cursor sequence under the guard (bk_prevent_writes reads list lacks them)
- database-url | connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key_with_database_url | PARTIAL | precedence of a config `url:` key over an ambient DATABASE_URL not modelled: DatabaseConfigs::resolve takes one URL and no test of url-key-beats-env
- database-url | connection_adapters__merge_and_resolve_default_url_config__test_no_url_sub_key_with_database_url_doesnt_trample_other_envs | PARTIAL | D1114 "not built": DATABASE_URL applies only to the current env; resolve(name, url) is per call, other-env isolation untested
- truncate | adapter__test_truncate | PARTIAL | only DatabaseTasks::truncate_all (x1_features) exists; no single-table truncate(table) API (D684: model/adapter-level not built)
- truncate | adapter__test_truncate_tables | PARTIAL | no truncate_tables(a, b, c) API; only truncate_all of every table
- truncate | adapter__test_reset_table_with_non_integer_pk | PARTIAL | reset_pk_sequence exists and is tested on PG (pg_sequences, ah_pg_two_row) but no test with a text/non-integer pk table

## Ownership
EA owns pg-range (12 PARTIAL), RF owns encryption (203/203 built, manifest status stale), CW owns fixtures.
ST builds the UNBUILT oracle-trace rows next: columns_for_distinct (D1417, built), then pg/array NULL elements and
multi-dimensional arrays.

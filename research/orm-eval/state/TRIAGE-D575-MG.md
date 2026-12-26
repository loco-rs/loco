# D575 triage, unit MG

Proposals only; the coordinator rules. No manifest row was changed.

## R08 (implicit transaction): 5 rows, all stay `na(R08)`

`scoping/default_scoping_test.toml`: `doesnt_run_on_update` (L143), `doesnt_run_on_destroy` (L189), and the nilable all_queries `runs_on_create` (L114), `runs_on_update` (L159), `runs_on_destroy` (L205).

Why they stay. The Rails oracle value at each assertion is the string `SAVEPOINT active_record_1`: Rails wraps every write in an implicit savepoint and the test's `refute_match` runs against that statement. loco-orm sends no implicit transaction around a write (D75, D109 ruling 5) and names no savepoint `active_record_N`, so `check("L148", ..)` cannot be given an honest value. The behaviour each test is about (the default scope adds no `mentor_id`, or no trailing `AND`, to the UPDATE/DELETE) is already ported on the same code path: `..._runs_on_update_columns` (L171, L186) and `..._runs_on_destroy` (L202). No flip is possible without faking the savepoint name.

## R09 (Ruby object protocol): sample of 40 of the 575 non-association rows

Seed 575, stratified by area: querying 8, attributes 8, misc 6, persistence 5, serialization 5, migrations 4, transactions 3, callbacks 1. Judged by reading the Ruby test against the current API; nothing was built.

Typed form exists, 7 (flip to port): `select_with_block` (relations_test:540, a filter over a loaded Vec), `dup_objects_should_not_copy_dirty_flag_from_creator` (dirty_test:417, `Clone` of a record), `primary_key_values_present_for_a_composite_pk_model` (primary_keys_test:504), `delete` (persistence_test:916) and `destroy!` (:942, the moved record is the frozen one; `find` then fails), `psych_roundtrip` (yaml_serialization_test:33, serde round trip), `transaction_state_is_cleared_when_record_is_persisted` (transactions_test:647).

Probable, 5 (needs a look at the API): `result#to_a` and `each with block returns row hashes` (result_test:24, :66), `loaded relations cannot be mutated` (relations_test:2123, ownership; a compile-fail form, D212), `before_commit exception should pop transaction stack` (transaction_callbacks_test:100), `rand should select a random object from proxy` (named_scoping_test:420).

No typed form, 28: `respond_to`/`not_respond_to`, `alias_attribute` override, the `Type::AdapterSpecificRegistry` and `TypeMap` tests, overridden-attribute reads, `inspect` and `pretty_print`, Marshal and YAML coders, `stub`-based tests (`cache_version`, rollback raising), encoding, `table_name=` cache clearing, `CommandRecorder` delegation, `ChangeTable#name`, `DatabaseTasks`, `current_transaction.isolation` (no ambient connection, D-banned), freezing a clone.

Estimate: 7 firm (17%), up to 12 (30%) with the probable ones. Applied to the 575 non-association R09 rows: about 100 firm, up to 170. Associations (117) not sampled. Most flips are the persistence, serialization and querying areas; attributes, misc and migrations are almost all protocol-only.

## R09 firm rows ported (D575)

persistence delete/destroy/destroy_2, relations select_with_block, dirty dup-flag, transactions state_cleared: all pass on sqlite, sqlite-rev and Postgres (verify unit --through V4 --only persistence,querying,transactions; KPI 4 0 of 1871). The only V4 failures are 13 Postgres rows outside this diff (calculations distinct/order/limit/offset x11, inheritance eager_load pk quoting, relations size_with_distinct); the tree is base + tests/manifest only.

## R09 rows with no typed form (left n/a, listed)

- primary_keys primary_key_values_present (x2): a new record has no key value to ask; the builder has no `id` until insert.
- yaml_serialization psych_roundtrip (x2): models are `Serialize` only, never `Deserialize` (a loaded row comes from the database, not the wire).
- result_test (~10): `ActiveRecord::Result` is a raw, string-keyed result set; string column names are banned.
- transaction_callbacks before_commit exception pops the transaction stack: no transaction stack to compare (transactions are scoped values).
- named_scoping rand/sample: nondeterministic, no oracle value.
- dup_test (19): no `dup`/copy-to-new API exists; adding one is a design decision, not a port. relation_ds already ported the one row whose point (values carry) holds without it.

## Not classified

a-m files not yet read row by row: attribute_methods (27), core (24), autosave (24), batches (10), dirty (7 more), json_serialization (7), attributes (7), message_pack/marshal (12), calculations (6), cache_key (5), finder (4+3), clone (4), asynchronous_queries (4), and 20 more singles. Projected by the 40-row sample at ~18% firm, ~35 flips.

## a–f pass, remaining R09 rows (MG) — left `na(R09)`, no typed form

- batches_test (5): enumerator-without-block query counts and the "modified array" row; Rust has no lazy enumerator. (2 sized rows ported.)
- dirty_test (7): in-place mutation detection, attribute-reader overrides, getters with side effects, subclass `changes`; a Rust value cannot be mutated behind the record, so there is nothing to detect.
- calculations_test (6): `count`/`sum` with a Ruby block, enumerable-sum overshadowing, attribute-type precedence (`ArgumentError`/`TypeError` raised by Ruby arguments the typed API cannot express).
- cache_key_test (5): count/skip calls to `updated_at`; a Ruby method-call property.
- asynchronous_queries_test (4): async select failure/foreground fallback/query cache; every Rust query is already async.
- clone_test (4): `FrozenError` and shallow `clone` identity; ownership replaces freezing, and the predicates hold by construction.
- aggregations_test (3): `composed_of` value objects and `FrozenError`; no typed composed_of.
- dup_test (11): see above; missing features (`changes()` on drafts, readonly, after_initialize, lock_version) are open gaps, not n/a.

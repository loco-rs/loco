# R09 audit (XM, first pass)

`na(R09)` = Ruby object protocol. First pass by test name (keyword heuristic, not yet read test by test): rows whose name suggests something a Rust user can see (`rust`), rows that are plainly Ruby-only (`ruby`), the rest (`unsure`).

Totals: rust 109, ruby 129, unsure 271.

| file | rust | ruby | unsure |
|---|---|---|---|
| tasks/database_tasks_test | 1 | 0 | 38 |
| attribute_methods_test | 6 | 25 | 1 |
| base_test | 5 | 12 | 10 |
| relations_test | 13 | 5 | 8 |
| autosave_association_test | 0 | 0 | 24 |
| core_test | 20 | 3 | 1 |
| nested_attributes_test | 3 | 3 | 15 |
| transactions_test | 6 | 3 | 10 |
| type/type_map_test | 0 | 1 | 17 |
| yaml_serialization_test | 0 | 10 | 7 |
| relation/mutation_test | 14 | 0 | 1 |
| type/adapter_specific_registry_test | 0 | 1 | 10 |
| associations_test | 2 | 6 | 2 |
| enum_test | 8 | 1 | 1 |
| scoping/named_scoping_test | 1 | 4 | 3 |
| associations/has_many_associations_test | 0 | 3 | 4 |
| coders/yaml_column_test | 0 | 5 | 2 |
| dirty_test | 1 | 1 | 5 |
| finder_respond_to_test | 0 | 7 | 0 |
| persistence_test | 0 | 0 | 7 |
| adapters/postgresql/postgresql_rake_test | 0 | 0 | 6 |
| attributes_test | 1 | 0 | 5 |
| calculations_test | 2 | 0 | 4 |
| marshal_serialization_test | 0 | 4 | 2 |
| message_pack_test | 0 | 0 | 6 |
| primary_keys_test | 0 | 0 | 6 |
| quoting_test | 2 | 0 | 4 |
| batches_test | 4 | 0 | 1 |
| cache_key_test | 1 | 0 | 4 |
| dup_test | 1 | 0 | 4 |
| finder_test | 2 | 0 | 3 |
| migration/command_recorder_test | 0 | 1 | 4 |
| store_test | 0 | 4 | 1 |
| associations/has_and_belongs_to_many_associations_test | 0 | 2 | 2 |
| associations/has_one_associations_test | 0 | 4 | 0 |
| clone_test | 1 | 0 | 3 |
| json_shared_test_cases | 1 | 1 | 2 |
| migration_test | 0 | 2 | 2 |
| relation/delegation_test | 0 | 2 | 2 |
| serialized_attribute_test | 2 | 0 | 2 |
| transaction_callbacks_test | 0 | 2 | 2 |
| adapters/postgresql/hstore_test | 0 | 1 | 2 |
| aggregations_test | 2 | 0 | 1 |
| associations/belongs_to_associations_test | 0 | 3 | 0 |
| associations/extension_test | 0 | 2 | 1 |
| asynchronous_queries_test | 0 | 0 | 3 |
| relation_test | 0 | 1 | 2 |
| adapter_test | 1 | 1 | 0 |
| adapters/postgresql/array_test | 2 | 0 | 0 |
| adapters/postgresql/bytea_test | 0 | 0 | 2 |
| adapters/sqlite3/sqlite3_adapter_test | 0 | 2 | 0 |
| associations/eager_test | 0 | 0 | 2 |
| associations/has_many_through_associations_test | 0 | 2 | 0 |
| associations/has_one_through_associations_test | 0 | 2 | 0 |
| encryption/encryptable_record_test | 2 | 0 | 0 |
| query_cache_test | 0 | 0 | 2 |
| reflection_test | 0 | 0 | 2 |
| scoping/relation_scoping_test | 0 | 0 | 2 |
| transaction_isolation_test | 0 | 0 | 2 |
| adapters/postgresql/transaction_test | 0 | 0 | 1 |
| adapters/sqlite3/sqlite_rake_test | 0 | 0 | 1 |
| associations/bidirectional_destroy_dependencies_test | 0 | 0 | 1 |
| associations/inner_join_association_test | 0 | 0 | 1 |
| associations/inverse_associations_test | 0 | 0 | 1 |
| associations/join_model_test | 0 | 1 | 0 |
| attribute_methods/time_zone_converter_test | 1 | 0 | 0 |
| connection_adapters/connection_swapping_nested_test | 0 | 0 | 1 |
| encryption/cipher/aes256_gcm_test | 1 | 0 | 0 |
| errors_test | 0 | 0 | 1 |
| filter_attributes_test | 0 | 1 | 0 |
| inheritance_test | 0 | 0 | 1 |
| insert_all_test | 0 | 0 | 1 |
| invalid_connection_test | 1 | 0 | 0 |
| json_serialization_test | 0 | 0 | 1 |
| locking_test | 0 | 1 | 0 |
| migration/change_table_test | 1 | 0 | 0 |
| modules_test | 0 | 0 | 1 |
| multi_db_migrator_test | 0 | 0 | 1 |
| relation/where_test | 0 | 0 | 1 |
| relation/with_test | 0 | 0 | 1 |
| reload_models_test | 0 | 0 | 1 |
| scoping/default_scoping_test | 1 | 0 | 0 |
| secure_password_test | 0 | 0 | 1 |
| validations/absence_validation_test | 0 | 0 | 1 |
| validations/presence_validation_test | 0 | 0 | 1 |
| validations/uniqueness_validation_test | 0 | 0 | 1 |

## What a first build needs (found while sampling core_test / attribute_methods_test)

- **Rails-shaped `inspect`** (core_test 12 rows, attribute_methods_test 5, associations_test 2, relations_test 8): a `Model::inspect()` writing `#<Topic id: 1, title: "The First Topic", .., written_on: "2003-07-16 14:28:11.223300000 +0000", last_read: "2004-04-15", important: nil, ..>` in column order, Ruby literals (String#inspect escapes, `nil`, `true`, floats, BigDecimal `0.1e1`), `[FILTERED]` for filtered columns, plus `attribute_for_inspect` (strings cut at 50 chars with `...`, arrays cut at 10). `loco_orm::filter::attribute_for_inspect` today is the Rust `Debug` text, not Rails'. The traces hold the exact strings (`oracle/traces/sqlite/core_test.json`). Rows whose expected text holds a `created_at` of the recording run need `check_match`-style handling or a clock-fixed fixture.
- **Equality / hashing**: `==` exists (D403); Ruby `hash` integers (`test_records_without_an_id_have_unique_hashes`, `..different_classes..`, composite-pk `hash` rows) are Ruby object protocol and stay R09.
- **Stay R09** (Ruby-only): `respond_to?`, `method_missing`, `Marshal`/YAML/Psych round trips, `object_id`, generated-module names, `proxy_association`/stubbing, `*_respects_access_control`, `connection_removed_from_pool_*` thread cases, MessagePack/type-map registries.

## Claimed / done (XM)

- DONE D3213: `core_test` inspect_instance, with_attributes_for_inspect_all, full_inspect, inspect_new_instance (4). Next in XM's queue: the other `core_test` inspect / pretty_print rows, `attribute_methods_test` attribute_for_inspect (5), `relations_test` inspect rows, `associations_test` inspect rows.

## Claimed / done (XQ)

Split with XE confirmed by message: XE takes the "unsure" files nested_attributes, type_map, adapter_specific_registry, yaml_serialization,
persistence, primary_keys, message_pack, postgresql_rake; XQ the rest of the 109 "rust" rows, inspect family first.

- DONE D3601: core_test 13 inspect / pretty_print rows ported, `pretty_print_uninitialized` + attribute_methods
  `allocated_objects_can_be_inspected` compile-fail, `inspect_singleton_instance` stays R09.
- DONE D3602: relations_test 9 inspect / pretty_print rows ported.
- DONE D3603: attribute_methods attribute_for_inspect 5, PG array 2, attributes_test virtual attribute 1 (coded columns inspect
  their decoded value; `Yaml<T>` codec; `#[transient]` attributes listed).
- DONE D3604: core composite equality / hash / set 3, base hashing 3 (`Unsaved: Eq + Hash`, `ByKey`, `PartialRow::new_record`).
- Remaining in the inspect family: core_test `inspect_relation_with_virtual_field` (an aliased expression read into a partial row
  needs a typed alias name); associations_test 2 (`CollectionProxy#inspect` of a new owner's built children: a new owner has no
  `Collection` yet; also wants `#[model(attributes_for_inspect = [..])]` for `AuditLog`).
- DONE D3605: aggregations gps equality 2 and dup `is_readonly` ported; 9 Ruby `freeze` rows stay R09 with D3605.
- Left for the encryption owner (XM): encryptable_record `frozen_encryption` 2 (an encryption-context feature, not Ruby `freeze`).
- DONE D3606: batches enumerators 4 ported; enum frozen mapping compile-fail; enum 9, calculations 6, batches 1 stay R09.
- Coordinator (2026-12-11): frozen_encryption 2 go to XB; XE keeps persistence, nested_attributes, type_map,
  adapter_specific_registry, yaml_serialization, message_pack; XQ takes everything else (primary_keys, postgresql_rake included).
- DONE D3607: adapter + AES inspect-secrets ported; finder 2 -> na(R02); dirty 7, named_scoping 8, cache_key 5, mutation 15,
  quoting 4, finder 3 stay R09.
- invalid_connection_test `inspect_on_model_class_does_not_raise`: Rails defines the class only under MySQL (empty traces on
  SQLite and PostgreSQL); left for the coordinator (needs an `adapter:other-only` tag or a reason, not R09).
- DONE D3608: `Transaction::uuid` built (2 ported), transaction-state 3 compile-fail, transactions 11 + clone 2 + serialized 2 R09.
- DONE D3609: json pretty_print ported; base 3 compile-fail; base 21, attribute_methods 25, json_shared 3 R09.
- Next: the "unsure" files outside XE's share (tasks done by XE; autosave, transactions done; primary_keys, postgresql_rake,
  scoping, associations, migrations, adapters ...), then core inspect_relation_with_virtual_field and associations inspect 2.
- DONE D3610: primary_keys 3, default_scoping 1, transaction_isolation 2, bytea via_to_sql 2 ported; 8 adapter/aggregation rows R09.
- Left untouched: autosave_association 24 and tasks/database_tasks 11 (classified by XE in R09-XE.md).
- DONE D3611: change_table table_name_set + inverse reciprocal load ported; loaded-relation 4 compile-fail; relations 2 -> R02,
  2 -> R03; 119 rows stay R09. Open (see D3611 "Left out"): migrator advisory lock id (runner divergence), recorder inverse_of,
  habtm deprecated associations 2, core virtual_field, associations inspect 2, dup 4, hstore serialized, serialized blob frozen.
- DONE D3612: dup 2 ported, 1 R09; open: dup_without_primary_key.
- D3613 withdrawn (XL did the lock id first), DONE D3614 (habtm deprecated readers 2 ported). Coordinator: primary_keys/postgresql_rake are XE's (XQ had already ported 3 primary_keys rows under D3610; XE told). command_recorder inverse_of -> XL.
- DONE D3615: `read_as` built; core virtual_field + reload_models has_one_with_reload ported. Open: dup_without_primary_key, hstore_with_serialized_attributes, serialized blob frozen payload; associations inspect 2 (XA area).
- DONE D3616: dup_without_primary_key + hstore_with_serialized_attributes ported; blob frozen payload R09. XQ share complete except associations inspect 2 (XA: in-memory collections of an unsaved owner).
- DONE D3620-D3623 (XQ restart): dup_validity_is_independent + 4 observables; transactions 3, base 6, autosave 8 ported/compile-fail; failed COMMIT now followed by a seen ROLLBACK; XE's R09 files, relations/core R09 and the R17 groups rechecked and kept (D3623).

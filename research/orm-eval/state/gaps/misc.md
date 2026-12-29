# Gaps of the rows checked again (D4052)

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| transactions | `keyless-callbacks`: transactions__test_transaction_rollback_with_primarykeyless_tables | commit callbacks on a model without a key (`Callbacks` needs a key). The port runs on a model without the `after_commit` of Rails' and checks the rollback | callbacks that get the row and no key | §6.9 |
| associations | - | `polymorphic-undeclared-type`: a row whose type column names a model the field does not declare is `Error::Decode` for every read; Rails loads it and raises `NameError` when the association is read | the field is an enum with one variant per target, so it needs a variant that holds any other type and key, which every exhaustive `match` would have to name: a change of the field's design. Declare the type | - |
| quoting | `integral-decimal-literal`: quoting__test_quote_bigdecimal | an integral decimal in inlined SQL is `1`, Rails writes `1.0` (`BigDecimal#to_s("F")`). The literal does not know whether the column has a scale (D6320) | a literal that knows the scale of its column | - |

`ported_rows_b.tsv` has the verdict of every row read again. A note says what was found before the fix, so a
`weaker` or `reachable` row is mended.

Not marked in a test: a reading role renamed with `with_default_roles` ignores a database added with `connect_named`
and reads from the writing one
(`connection_adapters__connection_handlers_multi_db__test_establish_connection_using_3_levels_config_with_non_default_handlers`
uses the `replica_url` form, which is right).

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| base | base__test_table_name_with_2_abstract_subclasses, base__test_readonly_attributes_in_abstract_class_descendant, base__test_sequence_name_with_abstract_class (`model-inheritance`) | a model has what it declares itself; it takes nothing from a parent model (D6343) | none | - |
| base | base__test_attribute_names_on_table_not_exists (`attribute-names-of-missing-table`) | `attribute_names` is `[]` when the table is missing. A model lists its attributes itself, and reading the columns of a missing table is an error | none | - |
| base | base__test_when_assigning_new_ignored_columns_it_invalidates_cache_for_column_names (`ignored-columns-at-run-time`) | `ignored_columns = [..]` after the column names were read. The list is part of the declaration here | none | - |
| base | base__test_readonly_attributes_when_configured_to_not_raise (`readonly-write-ignored`) | with `raise_on_assign_to_attr_readonly = false` a write to a readonly column is dropped. Here it does not compile | none | - |
| base | base__test_limit_without_comma, base__test_find_by_slug, base__test_out_of_range_slugs, base__test_find_by_slug_with_array, base__test_find_by_slug_with_range (`finder-casts-text`) | `find("1-meowmeow")`, `where(id: "..")` and `limit("1")` cast text to the type of the column. A finder takes the typed value (D3302) | a finder and a condition that take an `AttributeInput`, as `assign` does | - |
| modules | modules__test_module_table_name_prefix_with_global_prefix, modules__test_module_table_name_suffix_with_global_suffix (`global-table-name-prefix`) | `ActiveRecord::Base.table_name_prefix` and `_suffix` for every model. A table name is fixed when the model is compiled | a setting of the connection | - |
| logging | structured_event_subscriber__test_binary_data_hash, log_subscriber__test_binary_data_hash (`hash-in-binary-column`) | a Hash assigned to a binary column is stored as its text. A binary field takes bytes | none | - |
| tasks | tasks__database_tasks__test_establishes_connection_for_the_given_environments, tasks__database_tasks__test_establishes_connection_for_the_given_environments_config, adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database, adapters__postgresql__postgresql_rake__test_establishes_connection_to_new_database, adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database_3, adapters__postgresql__postgresql_rake__test_establishes_connection (`task-connects-process`) | the task that creates or purges a database then connects the process to it. A task here answers and leaves no connection | the created `Db` as the answer of the task | - |
| connections | connection_adapters__connection_handlers_sharding_db__test_establishing_a_connection_in_connected_to_block_uses_current_role_and_shard (`establish-connection-in-scope`) | `establish_connection` inside `connected_to(role:, shard:)` takes the role and shard of the block. `Registry::connect` is told both | `Registry::connect_in(&Scope, ..)` | - |

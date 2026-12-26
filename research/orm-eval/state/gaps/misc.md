# Gaps of the rows checked again (D4052)

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| base | `readonly-foreign-key`: base__test_readonly_attributes_on_belongs_to_association | `readonly` on the foreign key of a `belongs_to`, set through the association, is not refused | the changeset checks the key column as it does the others | n/a |
| base | `unsaved-instant-default`: base__test_default_in_local_time, base__test_default_in_utc, base__test_default_in_utc_with_time_zone, base__test_switching_default_time_zone, base__test_mutating_time_objects, base__test_connection_in_local_time, base__test_connection_in_utc_time | a new record shows NULL for a date or time column that has a default in the table | `unsaved` reads date and time defaults | n/a |
| persistence | `unsaved-binary-default` (SQLite): defaults__test_default_varbinary_string, defaults__test_default_varbinary_string_that_looks_like_hex | a new record shows NULL for a binary column that has a default in the table | `unsaved` reads binary defaults | n/a |
| validations | `authenticate-by-no-condition`: secure_password__test_authenticate_by_requires_at_least_one_attribute | `authenticate_by` with no condition (`()`) signs in the first record; Rails raises `ArgumentError` | refuse an empty condition | n/a |
| base | `scope-on-root`: base__test_connected_to_many_cannot_be_called_with_classes_that_include_activerecord_base | `Scope::on` takes a root base in its list; Rails raises `NotImplementedError` | refuse the root in the list | n/a |
| querying | `batches-size`: batches__test_each_should_return_a_sized_enumerator, batches__test_find_in_batches_should_return_a_sized_enumerator | the number of batches is not known before they are read | `Batches::size()` | n/a |
| adapters | `cached-plan-error`: hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_a_transaction, hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_nested_transactions | a prepared statement that fails in a transaction after a column was added has no error of its own | `Error::PreparedStatementCacheExpired`, and the statement forgotten | n/a |
| adapters | `sqlite-disconnect-keeps-connection` (SQLite): disconnected__test_reconnects_to_execute_statements_when_disconnected | a statement after `Connection::disconnect()` runs on the old connection | open a new connection, as on PostgreSQL | n/a |
| encryption | `header-float-null`: encryption__properties__test_validate_allowed_types_on_creation, encryption__properties__test_validate_allowed_types_setting_headers | a header value cannot be a float or nil | `Header::Float`, `Header::Null` | n/a |
| transactions | `keyless-callbacks`: transactions__test_transaction_rollback_with_primarykeyless_tables | commit callbacks on a model without a key (`Callbacks` needs a key) | callbacks that get the row and no key | §6.9 |
| transactions | `raw-connection-lazy-again`: transactions__test_checking_in_connection_reenables_lazy_transactions | `Db::raw_connection()` turns lazy transactions off for the pool, and nothing turns them on again | on again when the connection is given back | n/a |

`ported_rows_b.tsv` has the verdict of every row read again. A note says what was found before the fix, so a
`weaker` or `reachable` row is mended unless it is in this list:

- `base__test_attribute_names_on_abstract_class`: test through a real abstract model, or say so in the reason.
- `base__test_column_types_typecast`: `ResultSet::cast_values_with` may give a port.
- `base__test_scoped_can_take_a_values_hash`: the merge is not exercised.
- `test_fixtures__test_use_transactional_tests_defaults_to_true`: tests the harness, not `boot_test`.
- `transactions__test_connection_removed_from_pool_when_thread_killed_in_begin_after_successfully_beginning_a_transaction`:
  a task aborted during `BEGIN` may be the counterpart (D3608 keeps it exempt).
- `relation__test_multi_values_deduplication_with_merge`: not checked whether `includes` merged with itself loads twice.

Not marked in a test: a reading role renamed with `with_default_roles` ignores a database added with `connect_named`
and reads from the writing one
(`connection_adapters__connection_handlers_multi_db__test_establish_connection_using_3_levels_config_with_non_default_handlers`
uses the `replica_url` form, which is right).

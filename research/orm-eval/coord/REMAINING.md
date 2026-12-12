# Remaining Rails tests (204), per unit, 2026-12-12

Updated 14:15 (D3750): 142 "compile-fail probe not written" rows were already written and passing; the scorer did not credit them. They are removed from this list.

Technique (RULINGS.md "Write all, compile only, test once"): write ALL your rows, compile once, fix every compile error in one pass, push. Do not run the tests; the coordinator runs one keep-going verify over everything and sends back the failures as one list per unit.

A row is done when it passes on every database it applies to, with a real oracle check. A run that shows only skips does not count. A missing feature is built, never excused (D205).

## XA (29)

- `adapters__postgresql__geometric__test_alternative_format` (adapters/postgresql/geometric_test.rb:211): not written
- `adapters__postgresql__geometric__test_alternative_format_line_type` (adapters/postgresql/geometric_test.rb:282): not written
- `adapters__postgresql__geometric__test_array_assignment` (adapters/postgresql/geometric_test.rb:85): not written
- `adapters__postgresql__geometric__test_array_of_points_round_trip` (adapters/postgresql/geometric_test.rb:109): not written
- `adapters__postgresql__geometric__test_column` (adapters/postgresql/geometric_test.rb:38): not written
- `adapters__postgresql__geometric__test_creating_column_with_box_type` (adapters/postgresql/geometric_test.rb:334): not written
- `adapters__postgresql__geometric__test_creating_column_with_circle_type` (adapters/postgresql/geometric_test.rb:361): not written
- `adapters__postgresql__geometric__test_creating_column_with_line_type` (adapters/postgresql/geometric_test.rb:316): not written
- `adapters__postgresql__geometric__test_creating_column_with_lseg_type` (adapters/postgresql/geometric_test.rb:325): not written
- `adapters__postgresql__geometric__test_creating_column_with_path_type` (adapters/postgresql/geometric_test.rb:343): not written
- `adapters__postgresql__geometric__test_creating_column_with_point_type` (adapters/postgresql/geometric_test.rb:307): not written
- `adapters__postgresql__geometric__test_creating_column_with_polygon_type` (adapters/postgresql/geometric_test.rb:352): not written
- `adapters__postgresql__geometric__test_default` (adapters/postgresql/geometric_test.rb:48): not written
- `adapters__postgresql__geometric__test_empty_string_assignment` (adapters/postgresql/geometric_test.rb:104): not written
- `adapters__postgresql__geometric__test_geometric_function` (adapters/postgresql/geometric_test.rb:230): not written
- `adapters__postgresql__geometric__test_geometric_line_type` (adapters/postgresql/geometric_test.rb:272): not written
- `adapters__postgresql__geometric__test_geometric_types` (adapters/postgresql/geometric_test.rb:191): not written
- `adapters__postgresql__geometric__test_hash_assignment` (adapters/postgresql/geometric_test.rb:91): not written
- `adapters__postgresql__geometric__test_legacy_column` (adapters/postgresql/geometric_test.rb:123): not written
- `adapters__postgresql__geometric__test_legacy_default` (adapters/postgresql/geometric_test.rb:133): not written
- `adapters__postgresql__geometric__test_legacy_mutation` (adapters/postgresql/geometric_test.rb:159): not written
- `adapters__postgresql__geometric__test_legacy_roundtrip` (adapters/postgresql/geometric_test.rb:148): not written
- `adapters__postgresql__geometric__test_legacy_schema_dumping` (adapters/postgresql/geometric_test.rb:141): not written
- `adapters__postgresql__geometric__test_mutation` (adapters/postgresql/geometric_test.rb:74): not written
- `adapters__postgresql__geometric__test_roundtrip` (adapters/postgresql/geometric_test.rb:63): not written
- `adapters__postgresql__geometric__test_schema_dumping` (adapters/postgresql/geometric_test.rb:56): not written
- `adapters__postgresql__geometric__test_schema_dumping_2` (adapters/postgresql/geometric_test.rb:241): not written
- `adapters__postgresql__geometric__test_schema_dumping_for_line_type` (adapters/postgresql/geometric_test.rb:292): not written
- `adapters__postgresql__geometric__test_string_assignment` (adapters/postgresql/geometric_test.rb:98): not written

## XB (4)

- `base__test_column_types_on_queries_on_sqlite` (base_test.rb:1692): runs but checks nothing
- `base__test_column_types_typecast` (base_test.rb:1665): compile-fail probe exists but its .stderr mismatched in verify 144: fix it
- `base__test_sequence_name_with_abstract_class` (base_test.rb:1365): runs but checks nothing
- `base__test_table_name_for_base_class` (base_test.rb:522): compile-fail probe exists but its .stderr mismatched in verify 144: fix it

## XC (0)


## XD (22)

- `adapters__postgresql__optimizer_hints__test_optimizer_hints` (adapters/postgresql/optimizer_hints_test.rb:14): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_is_sanitized` (adapters/postgresql/optimizer_hints_test.rb:30): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_count_subquery` (adapters/postgresql/optimizer_hints_test.rb:22): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_or` (adapters/postgresql/optimizer_hints_test.rb:52): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_unscope` (adapters/postgresql/optimizer_hints_test.rb:44): deferred: build it
- `adapters__postgresql__virtual_column__test_change_table_as_stored_false` (adapters/postgresql/virtual_column_test.rb:71): deferred: build it
- `adapters__postgresql__virtual_column__test_change_table_without_stored_option` (adapters/postgresql/virtual_column_test.rb:82): deferred: build it
- `connection_pool__test_anonymous_class_exception` (connection_pool_test.rb:1108): compile-fail probe exists but its .stderr mismatched in verify 144: fix it
- `connection_pool__test_checkout_fairness` (connection_pool_test.rb:831): runs but checks nothing
- `connection_pool__test_checkout_fairness_by_group` (connection_pool_test.rb:879): runs but checks nothing
- `connection_pool__test_checkout_queues_behind_maintenance_connections` (connection_pool_test.rb:1214): runs but checks nothing
- `connection_pool__test_clear_reloadable_connections_creates_new_connections_for_waiting_threads_if_necessary` (connection_pool_test.rb:1387): runs but checks nothing
- `connection_pool__test_concurrent_connection_establishment` (connection_pool_test.rb:1177): runs but checks nothing
- `connection_pool__test_disconnect_and_clear_reloadable_connections_are_able_to_preempt_other_waiting_threads` (connection_pool_test.rb:1334): runs but checks nothing
- `connection_pool__test_disconnect_and_clear_reloadable_connections_attempt_to_wait_for_threads_to_return_their_conns` (connection_pool_test.rb:1289): runs but checks nothing
- `connection_pool__test_full_pool_blocks` (connection_pool_test.rb:140): runs but checks nothing
- `connection_pool__test_keepalive_notices_problems` (connection_pool_test.rb:670): runs but checks nothing
- `connection_pool__test_removing_releases_latch` (connection_pool_test.rb:194): runs but checks nothing
- `transaction_callbacks__test_before_commit_exception_should_pop_transaction_stack` (transaction_callbacks_test.rb:100): runs but checks nothing
- `transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction` (transaction_isolation_test.rb:18): runs but checks nothing
- `transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction_2` (transaction_isolation_test.rb:271): runs but checks nothing
- `transactions__test_transaction_per_thread` (transactions_test.rb:1675): runs but checks nothing

## XE (0)


## XG (1)

- `serialized_attribute__test_serialized_attribute_on_alias_attribute` (serialized_attribute_test.rb:53): runs but checks nothing

## XH (40)

- `adapters__postgresql__hstore__test_array_cycle` (adapters/postgresql/hstore_test.rb:247): not written
- `adapters__postgresql__hstore__test_array_strings_with_array_delimiters` (adapters/postgresql/hstore_test.rb:259): not written
- `adapters__postgresql__hstore__test_array_strings_with_commas` (adapters/postgresql/hstore_test.rb:255): not written
- `adapters__postgresql__hstore__test_array_strings_with_null_strings` (adapters/postgresql/hstore_test.rb:263): not written
- `adapters__postgresql__hstore__test_array_strings_with_quotes` (adapters/postgresql/hstore_test.rb:251): not written
- `adapters__postgresql__hstore__test_arrow` (adapters/postgresql/hstore_test.rb:303): not written
- `adapters__postgresql__hstore__test_backslash` (adapters/postgresql/hstore_test.rb:293): not written
- `adapters__postgresql__hstore__test_change_table_supports_hstore` (adapters/postgresql/hstore_test.rb:71): not written
- `adapters__postgresql__hstore__test_changes_in_place` (adapters/postgresql/hstore_test.rb:173): not written
- `adapters__postgresql__hstore__test_changes_with_store_accessors` (adapters/postgresql/hstore_test.rb:157): not written
- `adapters__postgresql__hstore__test_column` (adapters/postgresql/hstore_test.rb:53): not written
- `adapters__postgresql__hstore__test_comma` (adapters/postgresql/hstore_test.rb:299): not written
- `adapters__postgresql__hstore__test_commas` (adapters/postgresql/hstore_test.rb:206): not written
- `adapters__postgresql__hstore__test_contains_nils` (adapters/postgresql/hstore_test.rb:267): not written
- `adapters__postgresql__hstore__test_create` (adapters/postgresql/hstore_test.rb:277): not written
- `adapters__postgresql__hstore__test_default` (adapters/postgresql/hstore_test.rb:61): not written
- `adapters__postgresql__hstore__test_dirty_from_user_equal` (adapters/postgresql/hstore_test.rb:183): not written
- `adapters__postgresql__hstore__test_disable_enable_hstore` (adapters/postgresql/hstore_test.rb:42): not written
- `adapters__postgresql__hstore__test_duplication_with_store_accessors` (adapters/postgresql/hstore_test.rb:136): not written
- `adapters__postgresql__hstore__test_equal_signs` (adapters/postgresql/hstore_test.rb:218): not written
- `adapters__postgresql__hstore__test_hstore_dirty_from_database_equal` (adapters/postgresql/hstore_test.rb:192): not written
- `adapters__postgresql__hstore__test_hstore_included_in_extensions` (adapters/postgresql/hstore_test.rb:37): not written
- `adapters__postgresql__hstore__test_hstore_migration` (adapters/postgresql/hstore_test.rb:86): not written
- `adapters__postgresql__hstore__test_multiline` (adapters/postgresql/hstore_test.rb:311): not written
- `adapters__postgresql__hstore__test_nil` (adapters/postgresql/hstore_test.rb:281): not written
- `adapters__postgresql__hstore__test_parse5` (adapters/postgresql/hstore_test.rb:222): not written
- `adapters__postgresql__hstore__test_parse6` (adapters/postgresql/hstore_test.rb:226): not written
- `adapters__postgresql__hstore__test_parse7` (adapters/postgresql/hstore_test.rb:230): not written
- `adapters__postgresql__hstore__test_quotes` (adapters/postgresql/hstore_test.rb:285): not written
- `adapters__postgresql__hstore__test_quoting_special_characters` (adapters/postgresql/hstore_test.rb:307): not written
- `adapters__postgresql__hstore__test_rewrite` (adapters/postgresql/hstore_test.rb:234): not written
- `adapters__postgresql__hstore__test_schema_dump_with_shorthand` (adapters/postgresql/hstore_test.rb:343): not written
- `adapters__postgresql__hstore__test_select` (adapters/postgresql/hstore_test.rb:241): not written
- `adapters__postgresql__hstore__test_select_multikey` (adapters/postgresql/hstore_test.rb:271): not written
- `adapters__postgresql__hstore__test_signs` (adapters/postgresql/hstore_test.rb:210): not written
- `adapters__postgresql__hstore__test_spaces` (adapters/postgresql/hstore_test.rb:202): not written
- `adapters__postgresql__hstore__test_type_cast_hstore` (adapters/postgresql/hstore_test.rb:111): not written
- `adapters__postgresql__hstore__test_various_null` (adapters/postgresql/hstore_test.rb:214): not written
- `adapters__postgresql__hstore__test_whitespace` (adapters/postgresql/hstore_test.rb:289): not written
- `adapters__postgresql__hstore__test_with_store_accessors` (adapters/postgresql/hstore_test.rb:118): not written

## XI (1)

- `associations__eager__test_eager_load_has_many_through_with_string_keys` (associations/eager_test.rb:585): runs but checks nothing

## XJ (18)

- `adapters__postgresql__connection__test_set_session_variable_default` (adapters/postgresql/connection_test.rb:187): runs but checks nothing
- `adapters__postgresql__connection__test_set_session_variable_nil` (adapters/postgresql/connection_test.rb:178): runs but checks nothing
- `base_prevent_writes__test_preventing_writes_applies_to_all_connections_in_block` (base_prevent_writes_test.rb:68): runs but checks nothing
- `connection_adapters__connection_handler__test_connection_pools` (connection_adapters/connection_handler_test.rb:278): runs but checks nothing
- `connection_adapters__connection_handler__test_fixtures_dont_raise_if_theres_no_writing_pool_config` (connection_adapters/connection_handler_test.rb:92): runs but checks nothing
- `connection_adapters__connection_handler__test_retrieve_connection` (connection_adapters/connection_handler_test.rb:258): runs but checks nothing
- `connection_adapters__connection_handler__test_retrieve_connection_pool` (connection_adapters/connection_handler_test.rb:270): runs but checks nothing
- `connection_adapters__connection_handlers_multi_db__test_connection_pool_list` (connection_adapters/connection_handlers_multi_db_test.rb:322): runs but checks nothing
- `connection_adapters__connection_handlers_multi_db__test_connects_to_returns_array_of_established_connections` (connection_adapters/connection_handlers_multi_db_test.rb:300): runs but checks nothing
- `connection_adapters__connection_handlers_multi_db__test_retrieve_connection` (connection_adapters/connection_handlers_multi_db_test.rb:329): runs but checks nothing
- `connection_adapters__connection_handlers_multi_db__test_retrieve_connection_pool` (connection_adapters/connection_handlers_multi_db_test.rb:351): runs but checks nothing
- `connection_adapters__standalone_connection__test_database_version_with_null_pool` (connection_adapters/standalone_connection_test.rb:21): runs but checks nothing
- `connection_handling__test_with_connection_is_reentrant` (connection_handling_test.rb:93): runs but checks nothing
- `connection_handling__test_with_connection_use_the_already_leased_connection_if_available` (connection_handling_test.rb:80): runs but checks nothing
- `database_selector__test_writing_session_time_changes` (database_selector_test.rb:29): runs but checks nothing
- `database_selector__test_writing_the_session_timestamps` (database_selector_test.rb:22): runs but checks nothing
- `hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_a_transaction` (hot_compatibility_test.rb:60): runs but checks nothing
- `hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_nested_transactions` (hot_compatibility_test.rb:86): runs but checks nothing

## XK (16)

- `adapters__postgresql__postgresql_adapter__test_exec_insert_default_values_quoted_schema_with_returning_disabled_and_no_sequence_name_given` (adapters/postgresql/postgresql_adapter_test.rb:235): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_exec_insert_default_values_with_returning_disabled_and_no_sequence_name_given` (adapters/postgresql/postgresql_adapter_test.rb:227): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_exec_insert_with_returning_disabled` (adapters/postgresql/postgresql_adapter_test.rb:211): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_exec_insert_with_returning_disabled_and_no_sequence_name_given` (adapters/postgresql/postgresql_adapter_test.rb:219): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_with_collision_pg_class_oid` (adapters/postgresql/postgresql_adapter_test.rb:302): runs but checks nothing
- `cache_key__test_cache_version_does_not_truncate_zeros_when_timestamp_ends_in_zeros` (cache_key_test.rb:65): runs but checks nothing
- `cache_key__test_cache_version_is_the_same_when_it_comes_from_the_db_or_from_the_user` (cache_key_test.rb:53): runs but checks nothing
- `type__adapter_specific_registry__test_construct_args_are_passed_to_the_type` (type/adapter_specific_registry_test.rb:78): runs but checks nothing
- `type__adapter_specific_registry__test_registering_adapter_specific_modifiers` (type/adapter_specific_registry_test.rb:117): runs but checks nothing
- `type__test_looking_up_a_type_for_a_specific_adapter` (type_test.rb:22): runs but checks nothing
- `type__test_lookup_defaults_to_the_current_adapter` (type_test.rb:32): runs but checks nothing
- `type__test_registering_a_new_type` (type_test.rb:15): runs but checks nothing
- `type__type_map__test_changing_type_changes_aliases` (type/type_map_test.rb:88): runs but checks nothing
- `type__type_map__test_overriding_registered_types` (type/type_map_test.rb:67): runs but checks nothing
- `type__type_map__test_parent_fallback` (type/type_map_test.rb:136): runs but checks nothing
- `type__type_map__test_registering_types` (type/type_map_test.rb:58): runs but checks nothing

## XL (29)

- `adapter__test_active_detects_remote_disconnection` (adapter_test.rb:634): runs but checks nothing
- `adapter__test_active_transaction_is_restored_after_remote_disconnection` (adapter_test.rb:820): runs but checks nothing
- `adapter__test_dirty_transaction_cannot_be_restored_after_remote_disconnection` (adapter_test.rb:843): runs but checks nothing
- `adapter__test_disable_referential_integrity` (adapter_test.rb:421): runs but checks nothing
- `adapter__test_execute_is_retryable` (adapter_test.rb:901): runs but checks nothing
- `adapter__test_invalidates_transaction_on_rollback_error` (adapter_test.rb:1030): deferred: build it
- `adapter__test_querying_a_clean_long_failed_connection_restores_and_succeeds` (adapter_test.rb:651): runs but checks nothing
- `adapter__test_querying_a_clean_recently_used_but_now_failed_connection_skips_verification` (adapter_test.rb:670): runs but checks nothing
- `adapter__test_quoting_a_string_on_a_clean_failed_connection_will_not_prevent_reconnecting` (adapter_test.rb:703): runs but checks nothing
- `adapter__test_reconnect_restores_after_remote_disconnection` (adapter_test.rb:645): runs but checks nothing
- `adapter__test_reset_empty_table_with_custom_pk` (adapter_test.rb:525): runs but checks nothing
- `adapter__test_reset_table_with_non_integer_pk` (adapter_test.rb:531): runs but checks nothing
- `adapter__test_transaction_restores_after_remote_disconnection` (adapter_test.rb:812): runs but checks nothing
- `adapter__test_update_prepared_statement` (adapter_test.rb:32): runs but checks nothing
- `adapter__test_verify_restores_after_remote_disconnection` (adapter_test.rb:639): runs but checks nothing
- `adapters__postgresql__create_unlogged_tables__test_gracefully_handles_temporary_tables` (adapters/postgresql/create_unlogged_tables_test.rb:65): not written
- `adapters__postgresql__create_unlogged_tables__test_logged_by_default` (adapters/postgresql/create_unlogged_tables_test.rb:31): not written
- `adapters__postgresql__create_unlogged_tables__test_not_changed_in_change_table` (adapters/postgresql/create_unlogged_tables_test.rb:53): not written
- `adapters__postgresql__create_unlogged_tables__test_unlogged_in_test_environment_when_unlogged_setting_enabled` (adapters/postgresql/create_unlogged_tables_test.rb:37): not written
- `adapters__postgresql__rename_table__test_renaming_a_table_also_renames_the_primary_key_index` (adapters/postgresql/rename_table_test.rb:24): not written
- `adapters__postgresql__rename_table__test_renaming_a_table_also_renames_the_primary_key_sequence` (adapters/postgresql/rename_table_test.rb:15): not written
- `adapters__postgresql__rename_table__test_renaming_a_table_with_uuid_primary_key_and_gen_random_uuid_default_also_renames_the_primary_key_index` (adapters/postgresql/rename_table_test.rb:40): not written
- `adapters__postgresql__rename_table__test_renaming_a_table_with_uuid_primary_key_and_uuid_generate_v4_default_also_renames_the_primary_key_index` (adapters/postgresql/rename_table_test.rb:32): not written
- `adapters__sqlite3__quoting__test_type_cast_binary_encoding_without_logger` (adapters/sqlite3/quoting_test.rb:32): runs but checks nothing
- `adapters__sqlite3__sqlite3_adapter__test_connect` (adapters/sqlite3/sqlite3_adapter_test.rb:157): runs but checks nothing
- `adapters__sqlite3__sqlite3_adapter__test_connect_memory_with_url` (adapters/sqlite3/sqlite3_adapter_test.rb:66): runs but checks nothing
- `adapters__sqlite3__sqlite3_adapter__test_connect_with_url` (adapters/sqlite3/sqlite3_adapter_test.rb:54): runs but checks nothing
- `adapters__sqlite3__sqlite3_adapter__test_nil_timeout` (adapters/sqlite3/sqlite3_adapter_test.rb:147): runs but checks nothing
- `adapters__sqlite3__sqlite3_adapter__test_type_cast_should_not_mutate_encoding` (adapters/sqlite3/sqlite3_adapter_test.rb:488): runs but checks nothing

## XN (21)

- `adapters__postgresql__bytea__test_type_cast_binary_converts_the_encoding` (adapters/postgresql/bytea_test.rb:41): deferred: build it
- `adapters__postgresql__timestamp__test_group_by_date` (adapters/postgresql/timestamp_test.rb:123): not written
- `adapters__postgresql__xml__test_column` (adapters/postgresql/xml_test.rb:24): not written
- `adapters__postgresql__xml__test_null_xml` (adapters/postgresql/xml_test.rb:28): not written
- `adapters__postgresql__xml__test_round_trip` (adapters/postgresql/xml_test.rb:33): not written
- `adapters__postgresql__xml__test_update_all` (adapters/postgresql/xml_test.rb:40): not written
- `fixtures__test_empty_yaml_fixture` (fixtures_test.rb:522): runs but checks nothing
- `fixtures__test_empty_yaml_fixture_with_a_comment_in_it` (fixtures_test.rb:526): runs but checks nothing
- `fixtures__test_omap_fixtures` (fixtures_test.rb:571): runs but checks nothing
- `fixtures__test_only_existing_connections_are_replaced` (fixtures_test.rb:1739): runs but checks nothing
- `fixtures__test_only_existing_connections_are_restored` (fixtures_test.rb:1754): runs but checks nothing
- `fixtures__test_uses_writing_connection_for_fixtures` (fixtures_test.rb:1694): runs but checks nothing
- `fixtures__test_writing_and_reading_connections_are_the_same` (fixtures_test.rb:1704): runs but checks nothing
- `fixtures__test_writing_and_reading_connections_are_the_same_for_non_default_shards` (fixtures_test.rb:1719): runs but checks nothing
- `migration__pending_migrations__test_with_multiple_database` (migration/pending_migrations_test.rb:68): runs but checks nothing
- `migration__pending_migrations__test_with_stdlib_logger` (migration/pending_migrations_test.rb:82): runs but checks nothing
- `migration__schema_definitions__test_build_change_column_default_definition` (migration/schema_definitions_test.rb:93): runs but checks nothing
- `migration__schema_definitions__test_build_change_column_definition` (migration/schema_definitions_test.rb:81): runs but checks nothing
- `migration__test_with_advisory_lock_closes_connection` (migration_test.rb:1103): runs but checks nothing
- `migrator__test_relative_migrations` (migrator_test.rb:130): runs but checks nothing
- `tasks__database_tasks__test_with_multiple_databases` (tasks/database_tasks_test.rb:193): runs but checks nothing

## XP (20)

- `arel__update_manager__test_set_chains` (arel/update_manager_test.rb:103): runs but checks nothing
- `arel__visitors__postgres__test_encloses_lateral_queries_in_parens` (arel/visitors/postgres_test.rb:55): runs but checks nothing
- `arel__visitors__postgres__test_nodes_cube_should_know_how_to_generate_parenthesis_when_supplied_with_many_dimensions` (arel/visitors/postgres_test.rb:218): runs but checks nothing
- `arel__visitors__postgres__test_nodes_cube_should_know_how_to_visit_with_array_arguments` (arel/visitors/postgres_test.rb:203): runs but checks nothing
- `arel__visitors__postgres__test_nodes_cube_should_know_how_to_visit_with_cubedimension_argument` (arel/visitors/postgres_test.rb:210): runs but checks nothing
- `arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_generate_parenthesis_when_supplied_with_many_dimensions` (arel/visitors/postgres_test.rb:244): runs but checks nothing
- `arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_visit_with_array_arguments` (arel/visitors/postgres_test.rb:229): runs but checks nothing
- `arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_visit_with_cubedimension_argument` (arel/visitors/postgres_test.rb:236): runs but checks nothing
- `arel__visitors__postgres__test_nodes_notregexp_can_handle_case_insensitive` (arel/visitors/postgres_test.rb:175): runs but checks nothing
- `arel__visitors__postgres__test_nodes_notregexp_can_handle_subqueries` (arel/visitors/postgres_test.rb:183): runs but checks nothing
- `arel__visitors__postgres__test_nodes_notregexp_should_know_how_to_visit` (arel/visitors/postgres_test.rb:166): runs but checks nothing
- `arel__visitors__postgres__test_nodes_regexp_can_handle_case_insensitive` (arel/visitors/postgres_test.rb:147): runs but checks nothing
- `arel__visitors__postgres__test_nodes_regexp_can_handle_subqueries` (arel/visitors/postgres_test.rb:156): runs but checks nothing
- `arel__visitors__postgres__test_nodes_regexp_should_know_how_to_visit` (arel/visitors/postgres_test.rb:138): runs but checks nothing
- `arel__visitors__postgres__test_nodes_rollup_should_know_how_to_generate_parenthesis_when_supplied_with_many_dimensions` (arel/visitors/postgres_test.rb:270): runs but checks nothing
- `arel__visitors__postgres__test_nodes_rollup_should_know_how_to_visit_with_array_arguments` (arel/visitors/postgres_test.rb:255): runs but checks nothing
- `arel__visitors__postgres__test_nodes_rollup_should_know_how_to_visit_with_cubedimension_argument` (arel/visitors/postgres_test.rb:262): runs but checks nothing
- `arel__visitors__postgres__test_produces_lateral_queries_with_alias` (arel/visitors/postgres_test.rb:62): runs but checks nothing
- `calculations__test_should_group_by_summed_field_having_condition_from_select` (calculations_test.rb:480): runs but checks nothing
- `finder__test_include_on_unloaded_relation_with_having_referencing_aliased_select` (finder_test.rb:519): runs but checks nothing

## XQ (3)

- `multiparameter_attributes__test_multiparameter_assignment_of_aggregation` (multiparameter_attributes_test.rb:341): runs but checks nothing
- `multiparameter_attributes__test_multiparameter_assignment_of_aggregation_out_of_order` (multiparameter_attributes_test.rb:349): runs but checks nothing
- `multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_blank_values` (multiparameter_attributes_test.rb:367): runs but checks nothing

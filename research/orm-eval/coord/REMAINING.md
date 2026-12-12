# Remaining Rails tests (346), per unit, 2026-12-12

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

## XB (23)

- `base__test_abstract_class_table_name` (base_test.rb:1443): compile-fail probe not written
- `base__test_clear_cache_when_setting_table_name` (base_test.rb:1300): compile-fail probe not written
- `base__test_column_types_on_queries_on_sqlite` (base_test.rb:1692): runs but checks nothing
- `base__test_column_types_typecast` (base_test.rb:1665): compile-fail probe not written
- `base__test_comparison_with_different_objects_in_array` (base_test.rb:699): compile-fail probe not written
- `base__test_custom_mutator` (base_test.rb:347): compile-fail probe not written
- `base__test_dont_clear_inheritance_column_when_setting_explicitly` (base_test.rb:1329): compile-fail probe not written
- `base__test_failed_comparison_of_unlike_class_records` (base_test.rb:670): compile-fail probe not written
- `base__test_generated_association_methods_module_name` (base_test.rb:109): compile-fail probe not written
- `base__test_generated_relation_methods_module_name` (base_test.rb:114): compile-fail probe not written
- `base__test_no_anonymous_modules` (base_test.rb:119): compile-fail probe not written
- `base__test_present_and_blank_on_activerecord_base_classes` (base_test.rb:1933): compile-fail probe not written
- `base__test_readonly_attributes` (base_test.rb:706): compile-fail probe not written
- `base__test_readonly_attributes_on_belongs_to_association` (base_test.rb:842): compile-fail probe not written
- `base__test_readonly_attributes_when_configured_to_not_raise` (base_test.rb:798): compile-fail probe not written
- `base__test_respect_internal_encoding` (base_test.rb:876): compile-fail probe not written
- `base__test_sequence_name_with_abstract_class` (base_test.rb:1365): runs but checks nothing
- `base__test_set_table_name_with_inheritance` (base_test.rb:1358): compile-fail probe not written
- `base__test_sql_injection_via_find` (base_test.rb:1238): compile-fail probe not written
- `base__test_switching_between_table_name` (base_test.rb:1288): compile-fail probe not written
- `base__test_table_name_for_base_class` (base_test.rb:522): compile-fail probe not written
- `base__test_touch_should_raise_error_on_a_new_object` (base_test.rb:1650): compile-fail probe not written
- `core__test_pretty_print_uninitialized` (core_test.rb:199): compile-fail probe not written

## XC (16)

- `attribute_methods__test_attribute_writers_respect_access_control` (attribute_methods_test.rb:1043): compile-fail probe not written
- `attribute_methods__test_bulk_update_raises_activerecord_unknownattributeerror` (attribute_methods_test.rb:1070): compile-fail probe not written
- `attribute_methods__test_bulk_updates_respect_access_control` (attribute_methods_test.rb:1063): compile-fail probe not written
- `attribute_methods__test_caching_a_nil_primary_key` (attribute_methods_test.rb:189): compile-fail probe not written
- `attribute_methods__test_calling_super_when_the_parent_does_not_define_method_raises_nomethoderror` (attribute_methods_test.rb:1317): compile-fail probe not written
- `attribute_methods__test_define_attribute_method_works_with_both_symbol_and_string` (attribute_methods_test.rb:1198): compile-fail probe not written
- `attribute_methods__test_define_attribute_methods_brings_back_undefined_aliases` (attribute_methods_test.rb:1154): compile-fail probe not written
- `attribute_methods__test_generated_attribute_methods_ancestors_have_correct_module` (attribute_methods_test.rb:1378): compile-fail probe not written
- `attribute_methods__test_global_methods_are_overwritten_when_subclassing` (attribute_methods_test.rb:1102): compile-fail probe not written
- `attribute_methods__test_inherited_custom_accessors` (attribute_methods_test.rb:1261): compile-fail probe not written
- `attribute_methods__test_inherited_custom_accessors_with_reserved_names` (attribute_methods_test.rb:1277): compile-fail probe not written
- `attribute_methods__test_instance_methods_should_be_defined_on_the_base_class` (attribute_methods_test.rb:1117): compile-fail probe not written
- `attribute_methods__test_method_missing_define_methods_on_the_fly_in_a_thread_safe_way` (attribute_methods_test.rb:1206): compile-fail probe not written
- `attribute_methods__test_method_missing_define_methods_on_the_fly_in_a_thread_safe_way_even_when_decorated` (attribute_methods_test.rb:1228): compile-fail probe not written
- `attribute_methods__test_method_overrides_in_multi_level_subclasses` (attribute_methods_test.rb:1079): compile-fail probe not written
- `attribute_methods__test_non_attribute_read_and_write` (attribute_methods_test.rb:676): compile-fail probe not written

## XD (23)

- `adapters__postgresql__optimizer_hints__test_optimizer_hints` (adapters/postgresql/optimizer_hints_test.rb:14): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_is_sanitized` (adapters/postgresql/optimizer_hints_test.rb:30): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_count_subquery` (adapters/postgresql/optimizer_hints_test.rb:22): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_or` (adapters/postgresql/optimizer_hints_test.rb:52): deferred: build it
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_unscope` (adapters/postgresql/optimizer_hints_test.rb:44): deferred: build it
- `adapters__postgresql__virtual_column__test_change_table_as_stored_false` (adapters/postgresql/virtual_column_test.rb:71): deferred: build it
- `adapters__postgresql__virtual_column__test_change_table_without_stored_option` (adapters/postgresql/virtual_column_test.rb:82): deferred: build it
- `connection_pool__test_anonymous_class_exception` (connection_pool_test.rb:1108): compile-fail probe not written
- `connection_pool__test_checkout_fairness` (connection_pool_test.rb:831): runs but checks nothing
- `connection_pool__test_checkout_fairness_by_group` (connection_pool_test.rb:879): runs but checks nothing
- `connection_pool__test_checkout_queues_behind_maintenance_connections` (connection_pool_test.rb:1214): runs but checks nothing
- `connection_pool__test_clear_reloadable_connections_creates_new_connections_for_waiting_threads_if_necessary` (connection_pool_test.rb:1387): runs but checks nothing
- `connection_pool__test_concurrent_connection_establishment` (connection_pool_test.rb:1177): runs but checks nothing
- `connection_pool__test_disconnect_and_clear_reloadable_connections_are_able_to_preempt_other_waiting_threads` (connection_pool_test.rb:1334): runs but checks nothing
- `connection_pool__test_disconnect_and_clear_reloadable_connections_attempt_to_wait_for_threads_to_return_their_conns` (connection_pool_test.rb:1289): runs but checks nothing
- `connection_pool__test_full_pool_blocks` (connection_pool_test.rb:140): runs but checks nothing
- `connection_pool__test_keepalive_notices_problems` (connection_pool_test.rb:670): runs but checks nothing
- `connection_pool__test_pool_sets_connection_visitor` (connection_pool_test.rb:1020): compile-fail probe not written
- `connection_pool__test_removing_releases_latch` (connection_pool_test.rb:194): runs but checks nothing
- `transaction_callbacks__test_before_commit_exception_should_pop_transaction_stack` (transaction_callbacks_test.rb:100): runs but checks nothing
- `transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction` (transaction_isolation_test.rb:18): runs but checks nothing
- `transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction_2` (transaction_isolation_test.rb:271): runs but checks nothing
- `transactions__test_transaction_per_thread` (transactions_test.rb:1675): runs but checks nothing

## XE (16)

- `attribute_methods__test_accessed_fields` (attribute_methods_test.rb:1368): compile-fail probe not written
- `attribute_methods__test_alias_attribute_override_methods_defined_in_parent_models` (attribute_methods_test.rb:1398): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_a_manually_defined_method_raises_an_error` (attribute_methods_test.rb:1614): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_an_association_method_raises_an_error` (attribute_methods_test.rb:1575): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_an_in_database_method_issues_raises_an_error` (attribute_methods_test.rb:1524): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_an_overridden_original_method_along_with_an_overridden_alias_method_in_a_parent_class_uses_the_overridden_alias_method` (attribute_methods_test.rb:1481): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_an_overridden_original_method_along_with_an_overridden_alias_method_uses_the_overridden_alias_method` (attribute_methods_test.rb:1474): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_an_overridden_original_method_does_not_use_the_overridden_original_method` (attribute_methods_test.rb:1426): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_an_overridden_original_method_from_a_module_does_not_use_the_overridden_original_method` (attribute_methods_test.rb:1442): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_enum_method_raises_an_error` (attribute_methods_test.rb:1548): compile-fail probe not written
- `attribute_methods__test_alias_attribute_with_the_same_alias_as_parent_doesn_t_issue_a_deprecation` (attribute_methods_test.rb:1503): compile-fail probe not written
- `attribute_methods__test_allocated_objects_can_be_inspected` (attribute_methods_test.rb:270): compile-fail probe not written
- `attribute_methods__test_attribute_keys_on_a_new_instance` (attribute_methods_test.rb:198): compile-fail probe not written
- `attribute_methods__test_attribute_method_returns_false_if_the_table_does_not_exist` (attribute_methods_test.rb:1335): compile-fail probe not written
- `attribute_methods__test_attribute_predicates_respect_access_control` (attribute_methods_test.rb:1053): compile-fail probe not written
- `attribute_methods__test_attribute_readers_respect_access_control` (attribute_methods_test.rb:1033): compile-fail probe not written

## XG (26)

- `attribute_methods__read__test_attribute_methods_generated` (attribute_methods/read_test.rb:59): compile-fail probe not written
- `attribute_methods__read__test_define_attribute_methods` (attribute_methods/read_test.rb:45): compile-fail probe not written
- `attributes__test_unknown_type_error_is_raised` (attributes_test.rb:383): compile-fail probe not written
- `coders__json__test_coder_with_symbolize_names` (coders/json_test.rb:18): compile-fail probe not written
- `coders__yaml_column__test_initialize_takes_class` (coders/yaml_column_test.rb:17): compile-fail probe not written
- `coders__yaml_column__test_load_raises_on_other_classes` (coders/yaml_column_test.rb:53): compile-fail probe not written
- `coders__yaml_column__test_returns_new_with_different_class` (coders/yaml_column_test.rb:43): compile-fail probe not written
- `coders__yaml_column__test_type_mismatch_on_different_classes_on_dump` (coders/yaml_column_test.rb:22): compile-fail probe not written
- `coders__yaml_column__test_yaml_column_permitted_classes_are_consumed_by_safe_dump` (coders/yaml_column_test.rb:102): compile-fail probe not written
- `encryption__configurable__test_installing_autofiltered_parameters_will_work_with_unnamed_classes` (encryption/configurable_test.rb:57): compile-fail probe not written
- `message_pack__test_roundtrips_new_record_status` (message_pack_test.rb:52): compile-fail probe not written
- `secure_password__test_authenticate_by_requires_at_least_one_attribute` (secure_password_test.rb:79): compile-fail probe not written
- `secure_password__test_authenticate_by_requires_at_least_one_password` (secure_password_test.rb:73): compile-fail probe not written
- `serialization__test_include_root_in_json_allows_inheritance` (serialization_test.rb:60): compile-fail probe not written
- `serialized_attribute__test_json_symbolize_names_returns_symbolized_names` (serialized_attribute_test.rb:158): compile-fail probe not written
- `serialized_attribute__test_serialized_attribute_on_alias_attribute` (serialized_attribute_test.rb:53): runs but checks nothing
- `serialized_attribute__test_serialized_attribute_should_raise_exception_on_assignment_with_wrong_type` (serialized_attribute_test.rb:224): compile-fail probe not written
- `serialized_attribute__test_supports_permitted_classes_for_default_column_serializer` (serialized_attribute_test.rb:712): compile-fail probe not written
- `store__test_convert_store_attributes_from_any_format_other_than_hash_or_hashwithindifferentaccess_losing_the_data` (store_test.rb:269): compile-fail probe not written
- `store__test_convert_store_attributes_from_hash_to_hashwithindifferentaccess_saving_the_data_and_access_attributes_indifferently` (store_test.rb:253): compile-fail probe not written
- `store__test_preserve_store_attributes_data_in_hashwithindifferentaccess_format_without_any_conversion` (store_test.rb:226): compile-fail probe not written
- `store__test_reading_store_attributes_with_indifferent_access` (store_test.rb:34): compile-fail probe not written
- `store__test_store_accessor_raises_an_exception_if_the_column_is_not_either_serializable_or_a_structured_type` (store_test.rb:393): compile-fail probe not written
- `yaml_serialization__test_new_records_remain_new_after_round_trip` (yaml_serialization_test.rb:65): compile-fail probe not written
- `yaml_serialization__test_raw_types_are_not_changed_on_round_trip` (yaml_serialization_test.rb:53): compile-fail probe not written
- `yaml_serialization__test_yaml_encoding_keeps_mutations` (yaml_serialization_test.rb:134): compile-fail probe not written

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

## XI (23)

- `associations__eager__test_eager_load_has_many_through_with_string_keys` (associations/eager_test.rb:585): runs but checks nothing
- `scoping__default_scoping__test_unscope_errors_with_invalid_value` (scoping/default_scoping_test.rb:444): compile-fail probe not written
- `scoping__default_scoping__test_unscope_errors_with_non_symbol_or_hash_arguments` (scoping/default_scoping_test.rb:472): compile-fail probe not written
- `scoping__default_scoping__test_unscope_errors_with_non_where_hash_keys` (scoping/default_scoping_test.rb:462): compile-fail probe not written
- `scoping__named_scoping__test_reserved_scope_names` (scoping/named_scoping_test.rb:337): compile-fail probe not written
- `scoping__named_scoping__test_scopes_body_is_a_callable` (scoping/named_scoping_test.rb:178): compile-fail probe not written
- `scoping__named_scoping__test_scopes_name_is_relation_method` (scoping/named_scoping_test.rb:185): compile-fail probe not written
- `scoping__named_scoping__test_spaces_in_scope_names` (scoping/named_scoping_test.rb:406): compile-fail probe not written
- `attribute_methods__test_on_the_fly_super_invokable_generated_attribute_methods_via_method_missing` (attribute_methods_test.rb:1295): compile-fail probe not written
- `attribute_methods__test_on_the_fly_super_invokable_generated_attribute_predicates_via_method_missing` (attribute_methods_test.rb:1306): compile-fail probe not written
- `attribute_methods__test_overridden_read_attribute` (attribute_methods_test.rb:531): compile-fail probe not written
- `attribute_methods__test_overridden_write_attribute` (attribute_methods_test.rb:512): compile-fail probe not written
- `attribute_methods__test_raises_activerecord_dangerousattributeerror_when_defining_an_ar_method_or_dangerous_object_method_in_a_model` (attribute_methods_test.rb:752): compile-fail probe not written
- `attribute_methods__test_read_attribute_raises_activemodel_missingattributeerror_when_the_attribute_isn_t_selected` (attribute_methods_test.rb:472): compile-fail probe not written
- `attribute_methods__test_read_attribute_with_nil_should_not_asplode` (attribute_methods_test.rb:1254): compile-fail probe not written
- `attribute_methods__test_read_attributes_before_type_cast_on_a_boolean` (attribute_methods_test.rb:291): compile-fail probe not written
- `attribute_methods__test_read_overridden_attribute` (attribute_methods_test.rb:545): compile-fail probe not written
- `attribute_methods__test_read_overridden_attribute_with_predicate_respects_override` (attribute_methods_test.rb:551): compile-fail probe not written
- `attribute_methods__test_set_attributes_without_a_hash` (attribute_methods_test.rb:218): compile-fail probe not written
- `attribute_methods__test_setting_a_time_zone_conversion_for_attributes_should_write_the_value_on_a_class_variable` (attribute_methods_test.rb:1025): compile-fail probe not written
- `attribute_methods__test_time_zone_aware_attributes_do_not_recurse_infinitely_on_invalid_values` (attribute_methods_test.rb:960): compile-fail probe not written
- `attribute_methods__test_undefine_attribute_methods_undefines_alias_attribute_methods` (attribute_methods_test.rb:1133): compile-fail probe not written
- `attribute_methods__test_write_attribute_raises_activemodel_missingattributeerror_when_the_attribute_does_not_exist` (attribute_methods_test.rb:434): compile-fail probe not written

## XJ (23)

- `adapters__postgresql__connection__test_set_session_variable_default` (adapters/postgresql/connection_test.rb:187): runs but checks nothing
- `adapters__postgresql__connection__test_set_session_variable_nil` (adapters/postgresql/connection_test.rb:178): runs but checks nothing
- `base_prevent_writes__test_preventing_writes_applies_to_all_connections_in_block` (base_prevent_writes_test.rb:68): runs but checks nothing
- `connection_adapters__connection_handler__test_a_class_using_custom_pool_and_switching_back_to_primary` (connection_adapters/connection_handler_test.rb:282): compile-fail probe not written
- `connection_adapters__connection_handler__test_connection_pools` (connection_adapters/connection_handler_test.rb:278): runs but checks nothing
- `connection_adapters__connection_handler__test_connection_specification_name_should_fallback_to_parent` (connection_adapters/connection_handler_test.rb:303): compile-fail probe not written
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
- `connection_management__test_body_responds_to_each` (connection_management_test.rb:40): compile-fail probe not written
- `connection_management__test_doesn_t_mutate_the_original_response` (connection_management_test.rb:127): compile-fail probe not written
- `connection_management__test_proxy_is_polite_to_its_body_and_responds_to_it` (connection_management_test.rb:119): compile-fail probe not written
- `database_selector__test_writing_session_time_changes` (database_selector_test.rb:29): runs but checks nothing
- `database_selector__test_writing_the_session_timestamps` (database_selector_test.rb:22): runs but checks nothing
- `hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_a_transaction` (hot_compatibility_test.rb:60): runs but checks nothing
- `hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_nested_transactions` (hot_compatibility_test.rb:86): runs but checks nothing

## XK (28)

- `adapters__postgresql__postgresql_adapter__test_exec_insert_default_values_quoted_schema_with_returning_disabled_and_no_sequence_name_given` (adapters/postgresql/postgresql_adapter_test.rb:235): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_exec_insert_default_values_with_returning_disabled_and_no_sequence_name_given` (adapters/postgresql/postgresql_adapter_test.rb:227): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_exec_insert_with_returning_disabled` (adapters/postgresql/postgresql_adapter_test.rb:211): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_exec_insert_with_returning_disabled_and_no_sequence_name_given` (adapters/postgresql/postgresql_adapter_test.rb:219): runs but checks nothing
- `adapters__postgresql__postgresql_adapter__test_pk_and_sequence_for_with_collision_pg_class_oid` (adapters/postgresql/postgresql_adapter_test.rb:302): runs but checks nothing
- `boolean__test_boolean_without_questionmark` (boolean_test.rb:17): compile-fail probe not written
- `cache_key__test_cache_version_does_not_truncate_zeros_when_timestamp_ends_in_zeros` (cache_key_test.rb:65): runs but checks nothing
- `cache_key__test_cache_version_is_the_same_when_it_comes_from_the_db_or_from_the_user` (cache_key_test.rb:53): runs but checks nothing
- `cache_key__test_updated_at_on_class_but_not_on_instance_raises_an_error` (cache_key_test.rb:123): compile-fail probe not written
- `collection_cache_key__test_cache_key_with_unknown_timestamp_column` (collection_cache_key_test.rb:213): compile-fail probe not written
- `date_time__test_default_timezone_validation` (date_time_test.rb:10): compile-fail probe not written
- `query_cache__test_cache_notifications_can_be_overridden` (query_cache_test.rb:472): compile-fail probe not written
- `query_cache__test_query_cache_does_not_allow_sql_key_mutation` (query_cache_test.rb:505): compile-fail probe not written
- `quoting__test_quote_duration` (quoting_test.rb:199): compile-fail probe not written
- `quoting__test_quote_object_instance` (quoting_test.rb:180): compile-fail probe not written
- `quoting__test_quoting_classes` (quoting_test.rb:176): compile-fail probe not written
- `quoting__test_type_cast_duration_should_raise_error` (quoting_test.rb:248): compile-fail probe not written
- `quoting__test_type_cast_unknown_should_raise_error` (quoting_test.rb:243): compile-fail probe not written
- `type__adapter_specific_registry__test_construct_args_are_passed_to_the_type` (type/adapter_specific_registry_test.rb:78): runs but checks nothing
- `type__adapter_specific_registry__test_registering_adapter_specific_modifiers` (type/adapter_specific_registry_test.rb:117): runs but checks nothing
- `type__test_looking_up_a_type_for_a_specific_adapter` (type_test.rb:22): runs but checks nothing
- `type__test_lookup_defaults_to_the_current_adapter` (type_test.rb:32): runs but checks nothing
- `type__test_registering_a_new_type` (type_test.rb:15): runs but checks nothing
- `type__type_map__test_changing_type_changes_aliases` (type/type_map_test.rb:88): runs but checks nothing
- `type__type_map__test_overriding_registered_types` (type/type_map_test.rb:67): runs but checks nothing
- `type__type_map__test_parent_fallback` (type/type_map_test.rb:136): runs but checks nothing
- `type__type_map__test_registering_types` (type/type_map_test.rb:58): runs but checks nothing
- `type__type_map__test_requires_value_or_block` (type/type_map_test.rb:14): compile-fail probe not written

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

## XP (26)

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
- `finder__test_exists_returns_false_with_false_arg` (finder_test.rb:288): compile-fail probe not written
- `finder__test_include_on_unloaded_relation_with_having_referencing_aliased_select` (finder_test.rb:519): runs but checks nothing
- `relation__mutation__test_merge` (relation/mutation_test.rb:113): compile-fail probe not written
- `relation__select__test_select_with_non_field_hash_values` (relation/select_test.rb:21): compile-fail probe not written
- `relation__select__test_select_with_non_field_values` (relation/select_test.rb:16): compile-fail probe not written
- `relation__where__test_where_error` (relation/where_test.rb:373): compile-fail probe not written
- `relations__test_unscope_with_unknown_column` (relations_test.rb:2323): compile-fail probe not written

## XQ (23)

- `aggregations__test_assigning_hash_without_custom_converter` (aggregations_test.rb:151): compile-fail probe not written
- `aggregations__test_immutable_value_objects` (aggregations_test.rb:28): compile-fail probe not written
- `enum__test_assign_non_existing_value_raises_an_error` (enum_test.rb:309): compile-fail probe not written
- `enum__test_attempting_to_modify_enum_raises_error` (enum_test.rb:698): compile-fail probe not written
- `enum__test_conflict_message_grammar` (enum_test.rb:600): compile-fail probe not written
- `enum__test_default_is_invalid_in_the_new_api` (enum_test.rb:851): compile-fail probe not written
- `enum__test_default_methods_can_be_disabled_by_instance_methods` (enum_test.rb:1157): compile-fail probe not written
- `enum__test_find_via_where_with_large_number` (enum_test.rb:139): compile-fail probe not written
- `enum__test_instance_methods_is_invalid_in_the_new_api` (enum_test.rb:895): compile-fail probe not written
- `enum__test_invalid_definition_values_raise_an_argumenterror` (enum_test.rb:441): compile-fail probe not written
- `enum__test_overriding_enum_method_should_not_raise` (enum_test.rb:616): compile-fail probe not written
- `enum__test_prefix_is_invalid_in_the_new_api` (enum_test.rb:862): compile-fail probe not written
- `enum__test_raises_for_attributes_with_undeclared_type` (enum_test.rb:1136): compile-fail probe not written
- `enum__test_reserved_enum_names` (enum_test.rb:528): compile-fail probe not written
- `enum__test_reserved_enum_values` (enum_test.rb:548): compile-fail probe not written
- `enum__test_reserved_enum_values_for_relation` (enum_test.rb:582): compile-fail probe not written
- `enum__test_scopes_can_be_disabled_by_scopes` (enum_test.rb:906): compile-fail probe not written
- `enum__test_scopes_is_invalid_in_the_new_api` (enum_test.rb:884): compile-fail probe not written
- `enum__test_serializable_with_large_number_label` (enum_test.rb:1026): compile-fail probe not written
- `enum__test_suffix_is_invalid_in_the_new_api` (enum_test.rb:873): compile-fail probe not written
- `multiparameter_attributes__test_multiparameter_assignment_of_aggregation` (multiparameter_attributes_test.rb:341): runs but checks nothing
- `multiparameter_attributes__test_multiparameter_assignment_of_aggregation_out_of_order` (multiparameter_attributes_test.rb:349): runs but checks nothing
- `multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_blank_values` (multiparameter_attributes_test.rb:367): runs but checks nothing

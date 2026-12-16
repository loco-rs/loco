# F1 open rows

Source: the cold unit verify of `claude/orm-unit-verify` (split conformance layout) on rustc 1.98.1,
scored by kpi.py 130d79fd9 (KPI 2: in-scope `port` and `compile-fail` rows, arel excluded).
Each row has exactly one group, and the rules below assign it mechanically.

| Dialect | KPI 2 | Non-passes |
|---|---|---|
| sqlite | 7765/7883 (98.5%) | 118 |
| postgres | pending: the verify stops at V0 `layers` (query.rs:2778, from 29834b52) | pending |

F1 is the lower of the two, so it is open until the postgres run completes.

## sqlite: 118 non-passes by root cause

| Group | Rule | Rows | Suggested owner |
|---|---|---|---|
| A. ui diagnostics drift | the row's ui probe (`tests/ui/<id>.rs` or `<area>_<id>.rs`) is one of the 121 trybuild mismatches | 101 | GEN (already fixing) |
| B. Rails skips the test on sqlite | both sqlite runs report `skipped`, and the oracle line has `rails_skipped: true` | 16 | VERIFY/kpi.py: a named `rails-skipped` cause, which needs a coordinator decision |
| C. order-dependent value | fails only in one ordering run (oracle value mismatch) | 1 | CORE (finder) |

### A. ui diagnostics drift (GEN)

All 121 ui probes mismatch against their `.stderr` for one cause: CORE 0ce2fb49 renders columns as
`loco_orm::col::Col<Model, __names::x, ..>`, writes "cannot create the record" and `NewX::<__State>`, while the
snapshots follow SPEC §15. Of the probes, 108 differ only in wording. In the other 13, a cascade E0425 also
disappears. None compiled. Of the 121 probes, 102 map to the rows below (one row has two probes); the other 19
are on rows KPI 2 does not score: 15 arel `it`, 3 postgres adapter `def`, 1 persistence `def`.

<details><summary>querying: 35</summary>

- `finder__test_exists_passing_active_record_object_is_not_permitted` (compile-fail) — probe `relation_finder__test_exists_passing_active_record_object_is_not_permitted.rs`
- `finder__test_find_on_hash_conditions_with_numeric_range_for_string` (compile-fail) — probe `relation_finder__test_find_on_hash_conditions_with_numeric_range_for_string.rs`
- `finder__test_include_on_unloaded_relation_with_mismatched_class` (compile-fail) — probe `relation_finder__test_include_on_unloaded_relation_with_mismatched_class.rs`
- `finder__test_include_when_non_ar_object_passed_on_unloaded_relation` (compile-fail) — probe `relation_finder__test_include_when_non_ar_object_passed_on_unloaded_relation.rs`
- `finder__test_member_on_unloaded_relation_with_mismatched_class` (compile-fail) — probe `relation_finder__test_member_on_unloaded_relation_with_mismatched_class.rs`
- `finder__test_member_when_non_ar_object_passed_on_unloaded_relation` (compile-fail) — probe `relation_finder__test_member_when_non_ar_object_passed_on_unloaded_relation.rs`
- `relation__select__test_select_with_invalid_nested_field` (compile-fail) — probe `relation_relation__select__test_select_with_invalid_nested_field.rs`
- `relation__select__test_select_with_nil_argument` (compile-fail) — probe `relation__select__test_select_with_nil_argument.rs`
- `relation__update_all__test_update_on_relation_passing_active_record_object_is_not_permitted` (compile-fail) — probe `relation__update_all__test_update_on_relation_passing_active_record_object_is_not_permitted.rs`
- `relation__where__test_where_error` (compile-fail) — probe `querying_relation__where__test_where_error.rs`
- `relation__where__test_where_with_boolean_for_string_column` (compile-fail) — probe `relation_relation__where__test_where_with_boolean_for_string_column.rs`
- `relation__where__test_where_with_decimal_for_string_column` (compile-fail) — probe `relation_relation__where__test_where_with_decimal_for_string_column.rs`
- `relation__where__test_where_with_duration_for_string_column` (compile-fail) — probe `relation_relation__where__test_where_with_duration_for_string_column.rs`
- `relation__where__test_where_with_emoji_for_binary_column` (compile-fail) — probe `relation_relation__where__test_where_with_emoji_for_binary_column.rs`
- `relation__where__test_where_with_float_for_string_column` (compile-fail) — probe `relation_relation__where__test_where_with_float_for_string_column.rs`
- `relation__where__test_where_with_integer_for_binary_column` (compile-fail) — probe `relation_relation__where__test_where_with_integer_for_binary_column.rs`
- `relation__where__test_where_with_integer_for_string_column` (compile-fail) — probe `relation_relation__where__test_where_with_integer_for_string_column.rs`
- `relation__where__test_where_with_rational_for_string_column` (compile-fail) — probe `relation_relation__where__test_where_with_rational_for_string_column.rs`
- `relations__test_method_with_blank_value` (compile-fail) — probe `relations__test_method_with_blank_value.rs`
- `relations__test_raising_exception_on_invalid_hash_params` (compile-fail) — probe `relation_relations__test_raising_exception_on_invalid_hash_params.rs`
- `sanitize__test_disallow_raw_sql_with_unknown_attribute_string` (compile-fail) — probe `relation_sanitize__test_disallow_raw_sql_with_unknown_attribute_string.rs`
- `scoping__default_scoping__test_unscope_errors_with_invalid_value` (compile-fail) — probe `querying_scoping__default_scoping__test_unscope_errors_with_invalid_value.rs`
- `scoping__default_scoping__test_unscope_errors_with_non_symbol_or_hash_arguments` (compile-fail) — probe `querying_scoping__default_scoping__test_unscope_errors_with_non_symbol_or_hash_arguments.rs`
- `scoping__default_scoping__test_unscope_errors_with_non_where_hash_keys` (compile-fail) — probe `querying_scoping__default_scoping__test_unscope_errors_with_non_where_hash_keys.rs`
- `unsafe_raw_sql__test_order_allows_string_direction` (compile-fail) — probe `unsafe_raw_sql__test_order_allows_string_direction.rs`
- `unsafe_raw_sql__test_order_allows_upcase_symbol_direction` (compile-fail) — probe `unsafe_raw_sql__test_order_allows_upcase_symbol_direction.rs`
- `unsafe_raw_sql__test_order_disallows_dangerous_query_method` (compile-fail) — probe `relation_unsafe_raw_sql__test_order_disallows_dangerous_query_method.rs`
- `unsafe_raw_sql__test_order_disallows_invalid_array_arguments` (compile-fail) — probe `relation_unsafe_raw_sql__test_order_disallows_invalid_array_arguments.rs`
- `unsafe_raw_sql__test_order_disallows_invalid_bind_statement` (compile-fail) — probe `relation_unsafe_raw_sql__test_order_disallows_invalid_bind_statement.rs`
- `unsafe_raw_sql__test_order_disallows_invalid_column_name` (compile-fail) — probe `relation_unsafe_raw_sql__test_order_disallows_invalid_column_name.rs`
- `unsafe_raw_sql__test_order_disallows_invalid_direction` (compile-fail) — probe `relation_unsafe_raw_sql__test_order_disallows_invalid_direction.rs`
- `unsafe_raw_sql__test_pluck_disallows_dangerous_query_method` (compile-fail) — probe `relation_unsafe_raw_sql__test_pluck_disallows_dangerous_query_method.rs`
- `unsafe_raw_sql__test_pluck_disallows_invalid_column_name` (compile-fail) — probe `relation_unsafe_raw_sql__test_pluck_disallows_invalid_column_name.rs`
- `unsafe_raw_sql__test_pluck_disallows_invalid_column_name_amongst_valid_names` (compile-fail) — probe `relation_unsafe_raw_sql__test_pluck_disallows_invalid_column_name_amongst_valid_names.rs`
- `unsafe_raw_sql__test_pluck_disallows_invalid_column_names_with_includes` (compile-fail) — probe `relation_unsafe_raw_sql__test_pluck_disallows_invalid_column_names_with_includes.rs`

</details>

<details><summary>associations: 26</summary>

- `associations__belongs_to_associations__test_building_the_belonging_object_with_an_unrelated_type` (compile-fail) — probe `associations__belongs_to_associations__test_building_the_belonging_object_with_an_unrelated_type.rs`
- `associations__belongs_to_associations__test_id_assignment` (compile-fail) — probe `associations__belongs_to_associations__test_id_assignment.rs`
- `associations__belongs_to_associations__test_not_optional_relation` (compile-fail) — probe `associations__belongs_to_associations__test_not_optional_relation.rs`
- `associations__belongs_to_associations__test_optional_relation_can_be_set_per_model` (compile-fail) — probe `associations__belongs_to_associations__test_optional_relation_can_be_set_per_model.rs`
- `associations__belongs_to_associations__test_raises_type_mismatch_with_namespaced_class` (compile-fail) — probe `associations__belongs_to_associations__test_raises_type_mismatch_with_namespaced_class.rs`
- `associations__belongs_to_associations__test_required_belongs_to_config` (compile-fail) — probe `associations__belongs_to_associations__test_required_belongs_to_config.rs`
- `associations__belongs_to_associations__test_stale_tracking_doesn_t_care_about_the_type` (compile-fail) — probe `associations__belongs_to_associations__test_stale_tracking_doesn_t_care_about_the_type.rs`
- `associations__belongs_to_associations__test_type_mismatch` (compile-fail) — probe `associations__belongs_to_associations__test_type_mismatch.rs`
- `associations__has_many_associations__test_building_the_associated_object_with_an_unrelated_type` (compile-fail) — probe `associations__has_many_associations__test_building_the_associated_object_with_an_unrelated_type.rs`
- `associations__has_many_associations__test_calling_first_nth_or_last_on_new_record_should_not_run_queries` (port) — probe `associations__has_many_associations__test_calling_first_nth_or_last_on_new_record_should_not_run_queries.rs`
- `associations__has_many_associations__test_dangerous_association_name_raises_argumenterror` (compile-fail) — probe `associations__has_many_associations__test_dangerous_association_name_raises_argumenterror.rs`
- `associations__has_many_associations__test_get_ids_for_association_on_new_record_does_not_try_to_find_records` (port) — probe `associations__has_many_associations__test_get_ids_for_association_on_new_record_does_not_try_to_find_records.rs`
- `associations__has_many_associations__test_has_many_associations_on_new_records_use_null_relations` (port) — probe `associations__has_many_associations__test_has_many_associations_on_new_records_use_null_relations.rs`
- `associations__has_many_associations__test_invalid_key_raises_with_message_including_all_default_options` (compile-fail) — probe `associations__has_many_associations__test_invalid_key_raises_with_message_including_all_default_options.rs`
- `associations__has_many_associations__test_key_ensuring_owner_was_is_not_valid_without_dependent_option` (compile-fail) — probe `associations__has_many_associations__test_key_ensuring_owner_was_is_not_valid_without_dependent_option.rs`
- `associations__has_many_through_associations__test_has_many_through_associations_on_new_records_use_null_relations` (compile-fail) — probe `associations__has_many_through_associations__test_has_many_through_associations_on_new_records_use_null_relations.rs`
- `associations__has_one_associations__test_building_the_associated_object_with_an_unrelated_type` (compile-fail) — probe `associations__has_one_associations__test_building_the_associated_object_with_an_unrelated_type.rs`
- `associations__has_one_associations__test_dangerous_association_name_raises_argumenterror` (compile-fail) — probe `associations__has_one_associations__test_dangerous_association_name_raises_argumenterror.rs`
- `associations__has_one_associations__test_has_one_relationship_cannot_have_a_counter_cache` (compile-fail) — probe `associations__has_one_associations__test_has_one_relationship_cannot_have_a_counter_cache.rs`
- `associations__has_one_through_associations__test_has_one_through_relationship_cannot_have_a_counter_cache` (compile-fail) — probe `associations__has_one_through_associations__test_has_one_through_relationship_cannot_have_a_counter_cache.rs`
- `associations__has_one_through_associations__test_uninitialized_has_one_through_should_return_nil_for_unsaved_record` (compile-fail) — probe `associations__has_one_through_associations__test_uninitialized_has_one_through_should_return_nil_for_unsaved_record.rs`
- `associations__required__test_belongs_to_associations_can_be_required_by_default` (compile-fail) — probe `associations__required__test_belongs_to_associations_can_be_required_by_default.rs`
- `associations__required__test_required_belongs_to_associations_have_a_correct_error_message` (compile-fail) — probe `associations__required__test_required_belongs_to_associations_have_a_correct_error_message.rs`
- `associations__required__test_required_belongs_to_associations_have_presence_validated` (compile-fail) — probe `associations__required__test_required_belongs_to_associations_have_presence_validated.rs`
- `associations__test_bad_collection_keys` (compile-fail) — probe `associations__test_bad_collection_keys.rs`
- `counter_cache__test_the_passed_symbol_needs_to_be_an_association_name_or_counter_name` (compile-fail) — probe `persistence_counter_cache__test_the_passed_symbol_needs_to_be_an_association_name_or_counter_name.rs`

</details>

<details><summary>attributes: 16</summary>

- `attribute_methods__test_alias_attribute_with_a_manually_defined_method_raises_an_error` (compile-fail) — probe `attributes_attribute_methods__test_alias_attribute_with_a_manually_defined_method_raises_an_error.rs`
- `attribute_methods__test_alias_attribute_with_an_association_method_raises_an_error` (compile-fail) — probe `attributes_attribute_methods__test_alias_attribute_with_an_association_method_raises_an_error.rs`
- `attribute_methods__test_bulk_update_raises_activerecord_unknownattributeerror` (compile-fail) — probe `attributes_attribute_methods__test_bulk_update_raises_activerecord_unknownattributeerror.rs`
- `attribute_methods__test_bulk_updates_respect_access_control` (compile-fail) — probe `attributes_attribute_methods__test_bulk_updates_respect_access_control.rs`
- `attribute_methods__test_read_attribute_with_nil_should_not_asplode` (compile-fail) — probe `attributes_attribute_methods__test_read_attribute_with_nil_should_not_asplode.rs`
- `attribute_methods__test_set_attributes_without_a_hash` (compile-fail) — probe `attributes_attribute_methods__test_set_attributes_without_a_hash.rs`
- `attributes__test_attributes_do_not_require_a_type` (compile-fail) — probe `attributes__test_attributes_do_not_require_a_type.rs`
- `enum__test_conflict_message_grammar` (compile-fail) — probe `attributes_enum__test_conflict_message_grammar.rs`
- `enum__test_find_via_where_with_large_number` (compile-fail) — probe `attributes_enum__test_find_via_where_with_large_number.rs`
- `enum__test_reserved_enum_names` (compile-fail) — probe `attributes_enum__test_reserved_enum_names.rs`
- `enum__test_reserved_enum_values` (compile-fail) — probe `attributes_enum__test_reserved_enum_values.rs`
- `enum__test_reserved_enum_values_for_relation` (compile-fail) — probe `attributes_enum__test_reserved_enum_values_for_relation.rs`
- `forbidden_attributes_protection__test_create_with_checks_permitted` (compile-fail) — probe `forbidden_attributes_protection__test_create_with_checks_permitted.rs`
- `serialized_attribute__test_classes_without_no_arg_constructors_are_not_supported` (compile-fail) — probe `serialized_attribute__test_classes_without_no_arg_constructors_are_not_supported.rs`
- `serialized_attribute__test_serialized_attribute_should_raise_exception_on_assignment_with_wrong_type` (compile-fail) — probe `attributes_serialized_attribute__test_serialized_attribute_should_raise_exception_on_assignment_with_wrong_type.rs`
- `type__integer__test_casting_activerecord_models` (compile-fail) — probe `type__integer__test_casting_activerecord_models.rs`

</details>

<details><summary>persistence: 12</summary>

- `inheritance__test_inheritance_new_with_subclass_after_adding_type_column_and_resetting_schema_cache` (compile-fail) — probe `persistence_inheritance__test_inheritance_new_with_subclass_after_adding_type_column_and_resetting_schema_cache.rs`
- `inheritance__test_new_with_unrelated_namespaced_type` (compile-fail) — probe `persistence_inheritance__test_new_with_unrelated_namespaced_type.rs`
- `inheritance__test_new_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_new_with_unrelated_type.rs`
- `inheritance__test_new_without_storing_full_sti_class` (compile-fail) — probe `persistence_inheritance__test_new_without_storing_full_sti_class.rs`
- `inheritance__test_where_create_bang_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_where_create_bang_with_unrelated_type.rs`
- `inheritance__test_where_create_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_where_create_with_unrelated_type.rs`
- `inheritance__test_where_new_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_where_new_with_unrelated_type.rs`
- `insert_all__test_insert_all_raises_on_unknown_attribute` (compile-fail) — probe `persistence_insert_all__test_insert_all_raises_on_unknown_attribute.rs`
- `locking__test_lock_new_when_explicitly_passing_nil` (compile-fail) — probe `persistence_locking__test_lock_new_when_explicitly_passing_nil.rs`
- `persistence__test_create_columns_not_equal_attributes` (compile-fail) — probe `persistence__test_create_columns_not_equal_attributes.rs`, `persistence_persistence__test_create_columns_not_equal_attributes.rs`
- `persistence__test_reset_column_information_resets_children` (compile-fail) — probe `persistence__test_reset_column_information_resets_children.rs`
- `readonly__test_cant_touch_readonly_column` (compile-fail) — probe `readonly__test_cant_touch_readonly_column.rs`

</details>

<details><summary>misc: 6</summary>

- `collection_cache_key__test_cache_key_with_unknown_timestamp_column` (compile-fail) — probe `misc_collection_cache_key__test_cache_key_with_unknown_timestamp_column.rs`
- `quoting__test_quote_duration` (compile-fail) — probe `misc_quoting__test_quote_duration.rs`
- `quoting__test_quote_object_instance` (compile-fail) — probe `misc_quoting__test_quote_object_instance.rs`
- `quoting__test_quoting_classes` (compile-fail) — probe `misc_quoting__test_quoting_classes.rs`
- `quoting__test_type_cast_duration_should_raise_error` (compile-fail) — probe `misc_quoting__test_type_cast_duration_should_raise_error.rs`
- `quoting__test_type_cast_unknown_should_raise_error` (compile-fail) — probe `misc_quoting__test_type_cast_unknown_should_raise_error.rs`

</details>

<details><summary>validations: 5</summary>

- `validations__association_validation__test_validates_associated_missing` (compile-fail) — probe `validations__association_validation__test_validates_associated_missing.rs`
- `validations__numericality_validation__test_aliased_attribute` (compile-fail) — probe `validations__numericality_validation__test_aliased_attribute.rs`
- `validations__uniqueness_validation__test_validate_uniqueness_ignores_itself_when_primary_key_changed` (compile-fail) — probe `validations__uniqueness_validation__test_validate_uniqueness_ignores_itself_when_primary_key_changed.rs`
- `validations__uniqueness_validation__test_validate_uniqueness_of_custom_primary_key` (compile-fail) — probe `validations__uniqueness_validation__test_validate_uniqueness_of_custom_primary_key.rs`
- `validations__uniqueness_validation__test_validate_uniqueness_with_non_callable_conditions_is_not_supported` (compile-fail) — probe `validations__uniqueness_validation__test_validate_uniqueness_with_non_callable_conditions_is_not_supported.rs`

</details>

<details><summary>encryption: 1</summary>

- `encryption__encryptable_record_message_pack_serialized__test_text_columns_cannot_be_serialized_with_message_pack` (compile-fail) — probe `encryption__encryptable_record_message_pack_serialized__test_text_columns_cannot_be_serialized_with_message_pack.rs`

</details>

### B. Rails skips the test on sqlite

Rails' own suite skips these on sqlite (remote disconnection, prepared statements, pg-only column types),
so the port can only report a skip. kpi.py counts a skip as a non-pass. Adding a mechanical `rails-skipped`
cause would lift sqlite to 7765/7867 (98.7%).

- `adapter__test_active_detects_remote_disconnection` — adapter_test.rb:634
- `adapter__test_active_transaction_is_restored_after_remote_disconnection` — adapter_test.rb:820
- `adapter__test_dirty_transaction_cannot_be_restored_after_remote_disconnection` — adapter_test.rb:843
- `adapter__test_querying_a_clean_long_failed_connection_restores_and_succeeds` — adapter_test.rb:651
- `adapter__test_querying_a_clean_recently_used_but_now_failed_connection_skips_verification` — adapter_test.rb:670
- `adapter__test_quoting_a_string_on_a_clean_failed_connection_will_not_prevent_reconnecting` — adapter_test.rb:703
- `adapter__test_reconnect_restores_after_remote_disconnection` — adapter_test.rb:645
- `adapter__test_reset_empty_table_with_custom_pk` — adapter_test.rb:525
- `adapter__test_reset_table_with_non_integer_pk` — adapter_test.rb:531
- `adapter__test_transaction_restores_after_remote_disconnection` — adapter_test.rb:812
- `adapter__test_verify_restores_after_remote_disconnection` — adapter_test.rb:639
- `base__test_column_types_on_queries_on_postgresql` — base_test.rb:1685
- `hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_a_transaction` — hot_compatibility_test.rb:60
- `hot_compatibility__test_cleans_up_after_prepared_statement_failure_in_nested_transactions` — hot_compatibility_test.rb:86
- `migration__schema_definitions__test_build_change_column_default_definition` — migration/schema_definitions_test.rb:93
- `migration__schema_definitions__test_build_change_column_definition` — migration/schema_definitions_test.rb:81

### C. order-dependent value

- `finder__test_find_by_nil_attribute` — finder_test.rb:1764: fails in sqlite-rev, ok in sqlite; `oracle: value mismatch ... at L1766 (refute_nil, sqlite), first difference at .attributes.author_name`. It passes in declaration order and fails in reversed order, so the test depends on row order or on state another test leaves behind.

## postgres

Pending. This section is filled once the V0 `layers` failure is fixed and the unit verify reaches V4.

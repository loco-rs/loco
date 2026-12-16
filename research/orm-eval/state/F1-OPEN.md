# F1 open rows

Source: the unit verify of `claude/orm-unit-verify` at e72fa004 (`verify.sh unit --through V4`, split
conformance layout, rustc 1.98.1, local PostgreSQL 16.16), scored by kpi.py 13ea8077 (KPI 2: in-scope `port`
and `compile-fail` rows, arel excluded; `rails-skipped` unscored per D3814).
Each row has exactly one group, and the rules below assign it mechanically.

| Dialect | KPI 2 | Non-passes |
|---|---|---|
| sqlite | 7773/7867 (98.8%) | 94 |
| postgres | 8503/8604 (98.8%) | 101 |

F1 is the lower of the two: 98.8%.

## sqlite: 94 non-passes by root cause

| Group | Rule | Rows | Suggested owner |
|---|---|---|---|
| A. ui diagnostics drift | the row's ui probe (`tests/ui/<id>.rs` or `<area>_<id>.rs`) is one of the 113 trybuild mismatches | 93 | GEN (already fixing) |
| C. order-dependent value | fails only in one ordering run (oracle value mismatch) | 1 | CORE (finder) |

The former group B (16 rows Rails itself skips on sqlite) is no longer scored: D3814 `rails-skipped`.
Since the first cold run, 12 compile-fail rows left group A and 4 new compile-fail rows joined it
(`base__test_touch_should_raise_error_on_a_new_object`, `persistence__test_update_parameters`,
`readonly__test_cant_touch_readonly_record`, `readonly__test_cant_update_columns_readonly_record`).

### A. ui diagnostics drift (GEN)

All 113 ui probes mismatch against their `.stderr` for one cause: CORE 0ce2fb49 renders columns as
`loco_orm::col::Col<Model, __names::x, ..>`, writes "cannot create the record" and `NewX::<__State>`, while the
snapshots follow SPEC §15. None compiled. The per-area lists below are the sqlite rows; in the first cold run
(121 mismatches) 108 probes differed only in wording and 13 also lost a cascade E0425.

<details><summary>querying: 25</summary>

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
- `scoping__default_scoping__test_unscope_errors_with_invalid_value` (compile-fail) — probe `querying_scoping__default_scoping__test_unscope_errors_with_invalid_value.rs`
- `scoping__default_scoping__test_unscope_errors_with_non_symbol_or_hash_arguments` (compile-fail) — probe `querying_scoping__default_scoping__test_unscope_errors_with_non_symbol_or_hash_arguments.rs`
- `scoping__default_scoping__test_unscope_errors_with_non_where_hash_keys` (compile-fail) — probe `querying_scoping__default_scoping__test_unscope_errors_with_non_where_hash_keys.rs`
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

<details><summary>attributes: 15</summary>

- `attribute_methods__test_alias_attribute_with_a_manually_defined_method_raises_an_error` (compile-fail) — probe `attributes_attribute_methods__test_alias_attribute_with_a_manually_defined_method_raises_an_error.rs`
- `attribute_methods__test_alias_attribute_with_an_association_method_raises_an_error` (compile-fail) — probe `attributes_attribute_methods__test_alias_attribute_with_an_association_method_raises_an_error.rs`
- `attribute_methods__test_bulk_update_raises_activerecord_unknownattributeerror` (compile-fail) — probe `attributes_attribute_methods__test_bulk_update_raises_activerecord_unknownattributeerror.rs`
- `attribute_methods__test_bulk_updates_respect_access_control` (compile-fail) — probe `attributes_attribute_methods__test_bulk_updates_respect_access_control.rs`
- `attribute_methods__test_read_attribute_with_nil_should_not_asplode` (compile-fail) — probe `attributes_attribute_methods__test_read_attribute_with_nil_should_not_asplode.rs`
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

<details><summary>persistence: 11</summary>

- `inheritance__test_inheritance_new_with_subclass_after_adding_type_column_and_resetting_schema_cache` (compile-fail) — probe `persistence_inheritance__test_inheritance_new_with_subclass_after_adding_type_column_and_resetting_schema_cache.rs`
- `inheritance__test_new_with_unrelated_namespaced_type` (compile-fail) — probe `persistence_inheritance__test_new_with_unrelated_namespaced_type.rs`
- `inheritance__test_new_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_new_with_unrelated_type.rs`
- `inheritance__test_new_without_storing_full_sti_class` (compile-fail) — probe `persistence_inheritance__test_new_without_storing_full_sti_class.rs`
- `inheritance__test_where_create_bang_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_where_create_bang_with_unrelated_type.rs`
- `inheritance__test_where_create_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_where_create_with_unrelated_type.rs`
- `inheritance__test_where_new_with_unrelated_type` (compile-fail) — probe `persistence_inheritance__test_where_new_with_unrelated_type.rs`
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

<details><summary>new since the first cold run: 4</summary>

- `base__test_touch_should_raise_error_on_a_new_object` (compile-fail) — probe `misc_base__test_touch_should_raise_error_on_a_new_object.rs`
- `persistence__test_update_parameters` (compile-fail) — probe `persistence__test_update_parameters.rs`
- `readonly__test_cant_touch_readonly_record` (compile-fail) — probe `readonly__test_cant_touch_readonly_record.rs`
- `readonly__test_cant_update_columns_readonly_record` (compile-fail) — probe `readonly__test_cant_update_columns_readonly_record.rs`

</details>

### C. order-dependent value

- `finder__test_find_by_nil_attribute` — finder_test.rb:1764: fails in sqlite-rev, ok in sqlite; `oracle: value mismatch ... at L1766 (refute_nil, sqlite), first difference at .attributes.author_name`. It passes in declaration order and fails in reversed order, so the test depends on row order or on state another test leaves behind.

## postgres: 101 non-passes by root cause

| Group | Rule | Rows | Suggested owner |
|---|---|---|---|
| A. ui diagnostics drift | compile-fail row whose ui probe is one of the 113 trybuild mismatches (trybuild runs once, in the plain sqlite run, and is propagated) | 93 | GEN |
| D. server older than PG 18 | the port returns early on `pg18_missing()` (oracle line `pg18_missing: true`, no checks); the local server is 16.16 | 7 | environment: needs a PG 18 server, or a coordinator decision on a named unscored cause |
| E. port assertion | `FAILED` on postgres | 1 | CORE (connection pool) |

### A. ui diagnostics drift

The same 90 compile-fail rows as sqlite group A (every one also runs on postgres), plus 3 pg-only rows:

- `adapters__postgresql__enum__test_invalid_enum_update` — probe `adapters__postgresql__enum__test_invalid_enum_update.rs`
- `adapters__postgresql__range__test_empty_string_range_values` — probe `adapters__postgresql__range__test_empty_string_range_values.rs`
- `adapters__postgresql__range__test_ranges_correctly_escape_input` — probe `adapters__postgresql__range__test_ranges_correctly_escape_input.rs`

The 3 has_many `new_record` port rows are not in this group on postgres: there they pass.

### D. server older than PG 18

- `adapters__postgresql__optimizer_hints__test_optimizer_hints` — adapters/postgresql/optimizer_hints_test.rb:14
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_count_subquery` — :22
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_is_sanitized` — :30
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_unscope` — :44
- `adapters__postgresql__optimizer_hints__test_optimizer_hints_with_or` — :52
- `adapters__postgresql__virtual_column__test_change_table_as_stored_false` — adapters/postgresql/virtual_column_test.rb:71
- `adapters__postgresql__virtual_column__test_change_table_without_stored_option` — :82

### E. port assertion

- `connection_pool__test_removing_releases_latch_2` — connection_pool_test.rb:1878: `oracle: ... at L1887: Rails asserted
  assert_respond_to, the port held false` (tests/adapters/connection_pool.rs:960).

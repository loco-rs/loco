//! Unit H3 (D166): the deferred rows of `has_many_associations_test`, `has_many_through_associations_test`
//! and `associations_test` that need a feature loco-orm does not have. Each stops on a `known_gap`
//! whose slug has a row in GAPS-PP.md; the KPIs count it as not passing.
use crate::common::gap;

#[tokio::test]
async fn associations__has_many_associations__test_has_many_assignment_with_custom_primary_key() {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_default_scope_on_relations_is_not_cached() {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_build_with_options() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_from_association_should_respect_default_scope(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_from_association_should_respect_passed_attributes_over_default_scope(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_from_association_should_respect_unscope_over_default_scope(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_build_from_association_should_respect_scope() {
    if gap("create-with") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_from_association_with_nil_values_should_work(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_association_keys_bypass_attribute_protection() {
    if gap("upper-case-key-column") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_should_not_happen_within_scope()
{
    if gap("create-with") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_no_sql_should_be_fired_if_association_already_loaded(
) {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_cant_save_has_many_readonly_association() {
    if gap("readonly-records") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_with_bang_on_habtm_when_parent_is_new_raises(
) {
    if gap("habtm") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_adding_to_persisted() {
    if gap("callback-chain") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_models_with_composite_keys() {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_sharded_deleting_models() {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache_without_dependent_option(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache_with_dependent_delete_all(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache_with_dependent_destroy(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_restrict_with_error() {
    if gap("restrict-with-error") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_restrict_with_error_with_locale() {
    if gap("i18n-messages") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_for_new_record_owner_with_composite_primary_key_present(
) {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_for_new_record_owner_with_composite_primary_key_missing(
) {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_less_and_dependent_nullify() {
    if gap("company-self-association") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_failure() {
    if gap("replace-failure") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_replacing_on_persisted() {
    if gap("callback-chain") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_build_with_polymorphic_has_many_does_not_allow_to_override_type_and_id(
) {
    if gap("morph-has-many-build") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_set_when_initialized_from_has_many_null_relationship(
) {
    if gap("create-with") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_set_when_initialized_from_polymorphic_has_many_null_relationship(
) {
    if gap("create-with") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_replace() {
    if gap("upper-case-key-column") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_returns_target() {
    if gap("upper-case-key-column") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_first_or_initialize_adds_the_record_to_the_association(
) {
    if gap("create-with") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_when_not_loaded_doesn_t_load_the_records(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_proxy_respects_default_scope() {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_extend_option() {
    if gap("association-extensions") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_extend_option_with_multiple_extensions(
) {
    if gap("association-extensions") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_extend_option_affects_per_association() {
    if gap("association-extensions") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_record_with_complex_joins() {
    if gap("association-scope-joins") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_can_unscope_the_default_scope_of_the_associated_model(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_can_unscope_and_where_the_default_scope_of_the_associated_model(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_can_rewhere_the_default_scope_of_the_associated_model(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_unscopes_the_default_scope_of_associated_model_when_used_with_include(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_raises_recordnotdestroyed_when_replaced_child_can_t_be_destroyed(
) {
    if gap("replace-failure") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_updates_counter_cache_when_default_scope_is_given(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_passes_custom_context_validation_to_validate_children(
) {
    if gap("validation-contexts") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_associations_autosaves_when_object_is_already_persisted(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_association_size_calculation_works_with_default_scoped_selects_when_not_previously_fetched(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_prevent_double_insertion_of_new_object_when_the_parent_association_loaded_in_the_after_save_callback(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_prevent_double_firing_the_before_save_callback_of_new_object_when_the_parent_association_saved_in_the_callback(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_does_not_raise_when_association_errors_on_destroy(
) {
    if gap("destroy-returns-false") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_key_ensuring_owner_was_is_valid_when_dependent_option_is_destroy_async(
) {
    if gap("dependent-destroy-async") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_writer_with_composite_primary_key_and_string_ids(
) {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_async_load_has_many() {
    if gap("async-load") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_create_record() {
    if gap("in-memory-counter") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_no_pk_join_model_callbacks() {
    if gap("association-callbacks") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associating_new() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_new_by_building() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_save_with_has_many_inverse() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_save_with_has_one_inverse() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_then_remove_then_save() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_both_parent_ids_set_when_saving_new() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all_on_composite_primary_key_model(
) {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_destroy(
) {
    if gap("callback-chain") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete() {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_destroy(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_delete_with_dependent_nullify(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_replace_association(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy() {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_update_counter_caches_on_destroy_with_indestructible_through_record(
) {
    if gap("counter-cache-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_with_through_having_conditions(
) {
    if gap("association-scope-through-column") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_invalid_options(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_bang_and_invalid_options(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_record() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_join_record() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_association_callback_ordering() {
    if gap("association-callbacks") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_uses_the_through_model_to_create_transactions(
) {
    if gap("callback-chain") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_create_with_nonstandard_primary_key_on_belongs_to(
) {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_delete_with_nonstandard_primary_key_on_belongs_to(
) {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter_with_string_primary_keys(
) {
    if gap("string-key-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_through_setter_raises_exception_when_invalid_ids_set(
) {
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_build_a_model_from_hm_through_association_with_where_clause(
) {
    if gap("string-key-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_where_clause(
) {
    if gap("string-key-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_attributes_are_being_set_when_initialized_from_hm_through_association_with_multiple_where_clauses(
) {
    if gap("string-key-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_association_readonly_should_be_false(
) {
    if gap("readonly-records") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_join_model(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_has_many_through_with_default_scope_on_join_model(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_deleting_from_has_many_through_a_belongs_to_should_not_try_to_update_counter(
) {
    if gap("in-memory-counter") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_should_not_raise_exception_when_join_record_has_errors(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_assign_array_to_new_record_builds_join_records(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_bang_should_raise_exception_when_join_record_has_errors(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_bang_should_raise_exception_when_join_record_has_errors(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_save_returns_falsy_when_join_record_has_errors(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorphic_source(
) {
    if gap("through-polymorphic-source") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_polymorhic_join_model(
) {
    if gap("through-polymorphic-source") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_the_target(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_default_scope()
{
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_unscope_respects_join_model_default_scope(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_that_should_not_be_fully_merged(
) {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_do_not_cache_association_reader_if_the_though_method_has_default_scopes(
) {
    if gap("default-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_unscope_should_affect_to_through_scope(
) {
    if gap("unscope") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_is_affected_by_unscoping()
{
    if gap("scoping") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_isnt_affected_by_scoping()
{
    if gap("scoping") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_update_ids_with_conditions(
) {
    if gap("association-scope-through-column") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_single_has_many_through_association_with_unpersisted_parent_instance(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_nested_has_many_through_association_with_unpersisted_parent_instance(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_child_is_visible_to_join_model_in_add_association_callbacks(
) {
    if gap("association-callbacks") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_circular_autosave_association_correctly_saves_multiple_records(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_stale_target() {
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_association_build_through_singular()
{
    if gap("composite-keys") {
        return;
    }
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_load_most_recent_attributes_for_child_records_marked_for_destruction(
) {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__test_loading_cpk_association_when_persisted_and_in_memory_differ() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of() {
    if gap("inverse-of") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_association_primary_key_sets_inverse_of(
) {
    if gap("inverse-of") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_association_does_not_use_parent_query_constraints_if_not_configured_to(
) {
    if gap("association-writers") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_has_many_association() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_persisted_composite_foreign_key_belongs_to_association() {
    if gap("association-writers") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_belongs_to_association() {
    if gap("association-writers") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association() {
    if gap("association-writers") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_belongs_to_cpk_model_by_id_attribute() {
    if gap("association-writers") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association_with_autosave() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association_with_autosave() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association_with_autosave() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_has_many_through_association() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_save_on_parent_saves_children() {
    if gap("autosave") {
        return;
    }
}

#[tokio::test]
async fn associations__test_inverses_get_set_of_subsets_of_the_association() {
    if gap("inverse-of") {
        return;
    }
}

#[tokio::test]
async fn associations__test_first_works_on_loaded_associations() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_pluck_uses_loaded_target() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_pick_uses_loaded_target() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_habtm_association_redefinition_callbacks_should_differ_and_not_inherited(
) {
    if gap("habtm") {
        return;
    }
}

#[tokio::test]
async fn associations__test_habtm_association_redefinition_reflections_should_differ_and_not_inherited(
) {
    if gap("habtm") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_scope() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_does_not_concatenate_duplicate_records() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_with_already_loaded_records() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_through_records() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_through_records_with_already_loaded_middle_record() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_instance_dependent_through_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_through_instance_dependent_scope() {
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__test_some_already_loaded_associations() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope_at_second_level() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_sql_at_second_level() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_grouping_sets_inverse_association() {
    if gap("inverse-of") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_can_group_separate_levels() {
    if gap("instrumentation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_only_some_records_available() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_some_records_already_loaded() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_through_association() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_only_some_records_available_with_through_associations() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_multiple_classes() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_scoped() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_collection() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_incomplete() {
    if gap("preload-available-records") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_with_unpersisted_records_with_composite_foreign_key_no_ops() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_loaded_belongs_to_association_with_composite_foreign_key() {
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_keeps_built_has_many_records_with_composite_key_no_ops() {
    if gap("collection-proxy") {
        return;
    }
}

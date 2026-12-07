//! Unit H3 (D166): the deferred rows of `has_many_associations_test`, `has_many_through_associations_test`
//! and `associations_test` that need a feature loco-orm does not have. Each stops on a `known_gap`
//! whose slug has a row in GAPS-PP.md; the KPIs count it as not passing.
use crate::common::gap;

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
    if gap("default-scope-through-writer") {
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
    if gap("scope-thread") {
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
    if gap("composite-key-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_cpk_association_build_through_singular()
{
    if gap("composite-key-through") {
        return;
    }
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction(
) {
    if gap("marked-for-destruction-flag") {
        return;
    }
}

#[tokio::test]
async fn associations__test_loading_cpk_association_when_persisted_and_in_memory_differ() {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of() {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_association_primary_key_sets_inverse_of(
) {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_association_does_not_use_parent_query_constraints_if_not_configured_to(
) {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_has_many_association() {
    if gap("composite-key-nullable-component") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_persisted_composite_foreign_key_belongs_to_association() {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_belongs_to_association() {
    if gap("composite-key-nullable-component") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association() {
    if gap("unsaved-owner-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_belongs_to_cpk_model_by_id_attribute() {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association_with_autosave() {
    if gap("composite-key-autoincrement") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association_with_autosave() {
    if gap("unsaved-owner-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association() {
    if gap("composite-key-through") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association_with_autosave() {
    if gap("composite-key-through") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_has_many_through_association() {
    if gap("composite-key-through") {
        return;
    }
}

#[tokio::test]
async fn associations__test_save_on_parent_saves_children() {
    if gap("callback-built-children") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope() {
    if gap("preload-grouped-statements") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_with_already_loaded_records() {
    if gap("no-queries-type-guaranteed") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_through_records() {
    if gap("preload-grouped-statements") {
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

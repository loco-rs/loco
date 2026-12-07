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
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_the_target(
) {
    if gap("default-scope") {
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
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_association_primary_key_sets_inverse_of(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_association_does_not_use_parent_query_constraints_if_not_configured_to(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_has_many_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_persisted_composite_foreign_key_belongs_to_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_belongs_to_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_belongs_to_cpk_model_by_id_attribute() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association_with_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association_with_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_append_composite_has_many_through_association_with_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__test_nullify_composite_has_many_through_association() {
    if gap("persistence-composite-key") {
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
    if gap("composite-key-relations") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_loaded_belongs_to_association_with_composite_foreign_key() {
    if gap("composite-key-relations") {
        return;
    }
}

#[tokio::test]
async fn associations__test_preload_keeps_built_has_many_records_with_composite_key_no_ops() {
    if gap("composite-key-relations") {
        return;
    }
}

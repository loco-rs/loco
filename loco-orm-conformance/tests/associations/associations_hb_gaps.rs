//! Rows of unit HB (D218) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_for_composite_primary_key(
) {
    // Rails L369: composite-key-relations
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_explicit_composite_primary_key(
) {
    // Rails L378: composite-key-relations
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_reload_association_on_model_with_query_constraints_when_foreign_key_changes(
) {
    // Rails L425: composite-key-relations
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_add_callback() {
    // Rails L113: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_before_add_called_before_save() {
    // Rails L124: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_after_add_called_after_save() {
    // Rails L145: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_remove_callback() {
    // Rails L159: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_does_not_fire_callbacks_on_clear() {
    // Rails L172: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__callbacks__test_has_and_belongs_to_many_callbacks_for_save_on_parent() {
    // Rails L186: association-callbacks
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn associations__eager_singularization__test_eager_no_extra_singularization_has_and_belongs_to_many(
) {
    // Rails L125: harness-schema-crises
    if gap("harness-schema-crises") {
        return;
    }
    unreachable!("known gap: harness-schema-crises");
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_habtm() {
    // Rails L1124: association-scope-includes
    if gap("association-scope-includes") {
        return;
    }
    unreachable!("known gap: association-scope-includes");
}

#[tokio::test]
async fn associations__eager__test_preconfigured_includes_with_has_many_and_habtm() {
    // Rails L1133: association-scope-includes
    if gap("association-scope-includes") {
        return;
    }
    unreachable!("known gap: association-scope-includes");
}

#[tokio::test]
async fn associations__eager__test_including_associations_with_extensions_and_an_instance_dependent_scope_is_supported(
) {
    // Rails L1555: association-scope-owner-preload
    if gap("association-scope-owner-preload") {
        return;
    }
    unreachable!("known gap: association-scope-owner-preload");
}

#[tokio::test]
async fn associations__eager__test_eager_with_multiple_associations_with_same_table_has_many_and_habtm(
) {
    // Rails L1037: eager-habtm-post-types
    if gap("eager-habtm-post-types") {
        return;
    }
    unreachable!("known gap: eager-habtm-post-types");
}

#[tokio::test]
async fn associations__extension__test_extension_with_scopes() {
    // Rails L36: association-extensions
    if gap("association-extensions") {
        return;
    }
    unreachable!("known gap: association-extensions");
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_error() {
    // Rails L278: restrict-with-error
    if gap("restrict-with-error") {
        return;
    }
    unreachable!("known gap: restrict-with-error");
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_many() {
    // Rails L130: morph-optional
    if gap("morph-optional") {
        return;
    }
    unreachable!("known gap: morph-optional");
}

#[tokio::test]
async fn associations__join_model__test_set_polymorphic_has_one() {
    // Rails L136: morph-optional
    if gap("morph-optional") {
        return;
    }
    unreachable!("known gap: morph-optional");
}

#[tokio::test]
async fn associations__join_model__test_create_associate_when_adding_to_has_many_through() {
    // Rails L500: relation-unloaded-sql
    if gap("relation-unloaded-sql") {
        return;
    }
    unreachable!("known gap: relation-unloaded-sql");
}

#[tokio::test]
async fn associations__join_model__test_adding_to_has_many_through_should_return_self() {
    // Rails L553: collection-proxy
    if gap("collection-proxy") {
        return;
    }
    unreachable!("known gap: collection-proxy");
}

#[tokio::test]
async fn associations__join_model__test_deleting_by_integer_id_from_has_many_through() {
    // Rails L609: collection-proxy
    if gap("collection-proxy") {
        return;
    }
    unreachable!("known gap: collection-proxy");
}

#[tokio::test]
async fn associations__join_model__test_delete_associate_when_deleting_from_has_many_through_with_nonstandard_id(
) {
    // Rails L558: harness-book-enums
    if gap("harness-book-enums") {
        return;
    }
    unreachable!("known gap: harness-book-enums");
}

#[tokio::test]
async fn habtm_destroy_order__test_may_not_delete_a_lesson_with_students() {
    // Rails L8: hook-reads-association
    if gap("hook-reads-association") {
        return;
    }
    unreachable!("known gap: hook-reads-association");
}

#[tokio::test]
async fn habtm_destroy_order__test_not_destroying_a_student_with_lessons_leaves_student_lesson_association_intact(
) {
    // Rails L31: hook-reads-association
    if gap("hook-reads-association") {
        return;
    }
    unreachable!("known gap: hook-reads-association");
}

#[tokio::test]
async fn habtm_destroy_order__test_not_destroying_a_lesson_with_students_leaves_student_lesson_association_intact(
) {
    // Rails L50: hook-reads-association
    if gap("hook-reads-association") {
        return;
    }
    unreachable!("known gap: hook-reads-association");
}

#[tokio::test]
async fn reflection__test_aggregation_reflection() {
    // Rails L241: aggregation-reflection
    if gap("aggregation-reflection") {
        return;
    }
    unreachable!("known gap: aggregation-reflection");
}

#[tokio::test]
async fn reflection__test_type() {
    // Rails L475: polymorphic-type-column-name
    if gap("polymorphic-type-column-name") {
        return;
    }
    unreachable!("known gap: polymorphic-type-column-name");
}

#[tokio::test]
async fn reflection__test_foreign_type() {
    // Rails L481: foreign-type-option
    if gap("foreign-type-option") {
        return;
    }
    unreachable!("known gap: foreign-type-option");
}

#[tokio::test]
async fn reflection__test_association_primary_key_uses_explicit_primary_key_option_as_first_priority(
) {
    // Rails L687: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
    unreachable!("known gap: relation-primary-key");
}


#[tokio::test]
async fn reflection__test_counter_cache_column_defaults_when_counter_cache_hash_omits_column() {
    // Rails L739: counter-cache-options
    if gap("counter-cache-options") {
        return;
    }
    unreachable!("known gap: counter-cache-options");
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_from_association_should_respect_passed_attributes_over_default_scope() {
    // Rails L231: callback-instance-state
    if gap("callback-instance-state") {
        return;
    }
    unreachable!("known gap: callback-instance-state");
}

#[tokio::test]
async fn associations__has_many_associations__test_create_children_could_be_rolled_back_by_after_save() {
    // Rails L3177: callback-instance-state
    if gap("callback-instance-state") {
        return;
    }
    unreachable!("known gap: callback-instance-state");
}

#[tokio::test]
async fn reflection__test_association_primary_key_raises_when_missing_primary_key() {
    // Rails L455: unknown-primary-key-mapping
    if gap("unknown-primary-key-mapping") {
        return;
    }
    unreachable!("known gap: unknown-primary-key-mapping");
}

#[tokio::test]
async fn reflection__test_active_record_primary_key_raises_when_missing_primary_key() {
    // Rails L470: unknown-primary-key-mapping
    if gap("unknown-primary-key-mapping") {
        return;
    }
    unreachable!("known gap: unknown-primary-key-mapping");
}

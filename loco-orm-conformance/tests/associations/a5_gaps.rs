//! Rows of unit A5 (D164) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;

#[tokio::test]
async fn autosave_association__test_autosave_does_not_pass_through_non_custom_validation_contexts()
{
    if gap("validation-contexts") {
        return;
    }
    unreachable!("known gap: validation-contexts");
}

#[tokio::test]
async fn autosave_association__test_not_resaved_when_unchanged() {
    if gap("autosave-statement-trace") {
        return;
    }
    unreachable!("known gap: autosave-statement-trace");
}

#[tokio::test]
async fn autosave_association__test_foreign_key_attribute_is_not_set_unless_changed() {
    if gap("iris-schema") {
        return;
    }
    unreachable!("known gap: iris-schema");
}

#[tokio::test]
async fn autosave_association__test_store_association_in_two_relations_with_one_save() {
    if gap("shared-new-target") {
        return;
    }
    unreachable!("known gap: shared-new-target");
}

#[tokio::test]
async fn autosave_association__test_store_association_in_two_relations_with_one_save_in_existing_object(
) {
    if gap("shared-new-target") {
        return;
    }
    unreachable!("known gap: shared-new-target");
}

#[tokio::test]
async fn autosave_association__test_store_association_in_two_relations_with_one_save_in_existing_object_with_values(
) {
    if gap("shared-new-target") {
        return;
    }
    unreachable!("known gap: shared-new-target");
}

#[tokio::test]
async fn autosave_association__test_composite_primary_key_autosave() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn autosave_association__test_errors_should_be_indexed_when_passed_as_array() {
    if gap("numericality-rule") {
        return;
    }
    unreachable!("known gap: numericality-rule");
}

#[tokio::test]
async fn autosave_association__test_errors_details_should_be_indexed_when_passed_as_array() {
    if gap("numericality-rule") {
        return;
    }
    unreachable!("known gap: numericality-rule");
}

#[tokio::test]
async fn autosave_association__test_errors_details_with_error_on_base_should_be_indexed_when_passed_as_array(
) {
    if gap("nested-base-errors") {
        return;
    }
    unreachable!("known gap: nested-base-errors");
}

#[tokio::test]
async fn autosave_association__test_indexed_errors_should_be_properly_translated() {
    if gap("i18n-messages") {
        return;
    }
    unreachable!("known gap: i18n-messages");
}

#[tokio::test]
async fn autosave_association__test_indexed_errors_on_base_attribute_should_be_properly_translated()
{
    if gap("i18n-messages") {
        return;
    }
    unreachable!("known gap: i18n-messages");
}

#[tokio::test]
async fn autosave_association__test_adding_unsavable_association() {
    if gap("throw-on-save-instance") {
        return;
    }
    unreachable!("known gap: throw-on-save-instance");
}

#[tokio::test]
async fn autosave_association__test_parent_should_not_get_saved_with_duplicate_children_records() {
    if gap("unique-sibling-validation") {
        return;
    }
    unreachable!("known gap: unique-sibling-validation");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_belongs_to_cpk_model() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_cpk_for_two_models() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn autosave_association__test_has_one_cpk_has_one_autosave_with_id() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_for_through_a_belongs_to() {
    if gap("through-ids-new-owner") {
        return;
    }
    unreachable!("known gap: through-ids-new-owner");
}

#[tokio::test]
async fn autosave_association__test_autosave_cpk_association_should_destroy_parent_association_when_marked_for_destruction(
) {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn autosave_association__test_should_save_new_record_that_has_same_value_as_existing_record_marked_for_destruction_on_field_that_has_unique_index(
) {
    if gap("unique-index-ddl") {
        return;
    }
    unreachable!("known gap: unique-index-ddl");
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_has_many() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_has_many() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_should_run_add_callback_callback_type_s_for_habtm() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_should_run_remove_callback_callback_type_s_for_habtm() {
    if gap("association-callbacks") {
        return;
    }
    unreachable!("known gap: association-callbacks");
}

#[tokio::test]
async fn autosave_association__test_recognizes_inverse_polymorphic_association_changes_with_same_foreign_key(
) {
    if gap("polymorphic-inverse-autosave") {
        return;
    }
    unreachable!("known gap: polymorphic-inverse-autosave");
}

#[tokio::test]
async fn autosave_association__test_should_default_invalid_error_from_i18n() {
    if gap("i18n-messages") {
        return;
    }
    unreachable!("known gap: i18n-messages");
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context(
) {
    if gap("validation-contexts") {
        return;
    }
    unreachable!("known gap: validation-contexts");
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context_2(
) {
    if gap("validation-contexts") {
        return;
    }
    unreachable!("known gap: validation-contexts");
}

#[tokio::test]
async fn autosave_association__test_should_update_children_when_association_redefined_in_subclass()
{
    if gap("sti-association-redefinition") {
        return;
    }
    unreachable!("known gap: sti-association-redefinition");
}

#[tokio::test]
async fn autosave_association__test_should_not_raise_error() {
    if gap("polymorphic-record-attachment") {
        return;
    }
    unreachable!("known gap: polymorphic-record-attachment");
}

#[tokio::test]
async fn autosave_association__test_should_be_invalid_when_nested_attributes_deletion_breaks_validation(
) {
    if gap("nested-destroy-validation") {
        return;
    }
    unreachable!("known gap: nested-destroy-validation");
}

#[tokio::test]
async fn nested_attributes__test_should_not_create_duplicates_with_create_with() {
    if gap("create-with-nested-attributes") {
        return;
    }
    unreachable!("known gap: create-with-nested-attributes");
}

#[tokio::test]
async fn nested_attributes__test_updating_models_with_cpk_provided_as_strings() {
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn nested_attributes__test_validate_presence_of_parent_works_with_inverse_of() {
    if gap("nested-inverse-presence") {
        return;
    }
    unreachable!("known gap: nested-inverse-presence");
}

#[tokio::test]
async fn nested_attributes__test_can_use_symbols_as_object_identifier() {
    if gap("nested-habtm") {
        return;
    }
    unreachable!("known gap: nested-habtm");
}

#[tokio::test]
async fn nested_attributes__test_numeric_column_changes_from_zero_to_no_empty_string() {
    if gap("numericality-rule") {
        return;
    }
    unreachable!("known gap: numericality-rule");
}

#[tokio::test]
async fn nested_attributes__test_limit_with_less_records() {
    if gap("nested-habtm") {
        return;
    }
    unreachable!("known gap: nested-habtm");
}

#[tokio::test]
async fn nested_attributes__test_limit_with_number_exact_records() {
    if gap("nested-habtm") {
        return;
    }
    unreachable!("known gap: nested-habtm");
}

#[tokio::test]
async fn nested_attributes__test_limit_with_exceeding_records() {
    if gap("nested-habtm") {
        return;
    }
    unreachable!("known gap: nested-habtm");
}

#[tokio::test]
async fn nested_attributes__test_limit_does_not_count_the_attributes_of_a_single_record_hash() {
    if gap("nested-habtm") {
        return;
    }
    unreachable!("known gap: nested-habtm");
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_records_with_non_standard_primary_key() {
    if gap("non-standard-primary-key") {
        return;
    }
    unreachable!("known gap: non-standard-primary-key");
}

#[tokio::test]
async fn nested_attributes__test_circular_references_do_not_perform_unnecessary_queries() {
    if gap("circular-graph-save") {
        return;
    }
    unreachable!("known gap: circular-graph-save");
}

#[tokio::test]
async fn nested_attributes__test_index_in_nested_attributes_order_order() {
    if gap("numericality-rule") {
        return;
    }
    unreachable!("known gap: numericality-rule");
}

#[tokio::test]
async fn nested_attributes__test_index_unaffected_by_reject_if() {
    if gap("numericality-rule") {
        return;
    }
    unreachable!("known gap: numericality-rule");
}

#[tokio::test]
async fn nested_attributes__test_extend_affects_nested_attributes() {
    if gap("relation-extending") {
        return;
    }
    unreachable!("known gap: relation-extending");
}

#[tokio::test]
async fn nested_attributes__test_should_build_a_new_record_based_on_the_delegated_type() {
    if gap("delegated-type") {
        return;
    }
    unreachable!("known gap: delegated-type");
}

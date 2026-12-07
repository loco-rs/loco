//! Rows of unit A5 (D164) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use crate::common::gap;

#[tokio::test]
async fn autosave_association__test_composite_primary_key_autosave() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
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
async fn autosave_association__test_assign_ids_with_belongs_to_cpk_model() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_assign_ids_with_cpk_for_two_models() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn autosave_association__test_has_one_cpk_has_one_autosave_with_id() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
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
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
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
    if gap("validation-contexts-associated") {
        return;
    }
    unreachable!("known gap: validation-contexts-associated");
}

#[tokio::test]
async fn autosave_association__test_validations_still_fire_on_unchanged_association_with_custom_validation_context_2(
) {
    if gap("validation-contexts-associated") {
        return;
    }
    unreachable!("known gap: validation-contexts-associated");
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


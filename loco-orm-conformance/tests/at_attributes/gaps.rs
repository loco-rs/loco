//! Rows of unit AT (D254) triaged to a known gap (attributes, `composed_of` assignment); see
//! `research/orm-eval/state/GAPS-AT-attributes.md`.
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn attributes__test_overloading_types() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_overloaded_properties_save() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_properties_assigned_in_constructor() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_overloaded_properties_with_limit() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_overloaded_default_but_keeping_its_own_type() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_attributes_with_overridden_types_keep_their_type_when_a_default_value_is_configured_separately(
) {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_extra_options_are_forwarded_to_the_type_caster_constructor() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_changing_defaults() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_defaults_are_not_touched_on_the_columns() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_children_inherit_custom_properties() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_children_can_override_parents() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_overloading_properties_does_not_attribute_method_order() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_the_given_default_value_is_cast_from_user() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_procs_for_default_values() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_procs_for_default_values_are_evaluated_even_after_column_defaults_is_called(
) {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_procs_are_memoized_before_type_casting() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_array_types_can_be_specified() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_range_types_can_be_specified() {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_keep_their_type_when_a_default_value_is_configured_separately(
) {
    if gap("attribute-api") {
        return;
    }
    unreachable!("known gap: attribute-api");
}

#[tokio::test]
async fn attributes__test_time_zone_aware_attribute() {
    if gap("time-zone-aware") {
        return;
    }
    unreachable!("known gap: time-zone-aware");
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_are_not_dirty_when_unchanged() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_are_always_initialized() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_return_the_default_on_models_loaded_from_database(
) {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_properly_interact_with_mutation_and_dirty(
) {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn attributes__test_nonexistent_attribute() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn aggregations__test_change_single_value_object() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_inferred_mapping() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_allow_nil_gps_set_to_nil() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_allow_nil_set_address_attributes_to_nil() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_allow_nil_address_set_to_nil() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_nil_assignment_results_in_nil() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_nil_return_from_converter_is_respected_when_allow_nil_is_true() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_do_not_run_the_converter_when_nil_was_set() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_custom_converter() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_assigning_hash_to_custom_converter() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

#[tokio::test]
async fn aggregations__test_value_object_with_hash_mapping_assignment_changes_model_attributes() {
    if gap("composed-assign") {
        return;
    }
    unreachable!("known gap: composed-assign");
}

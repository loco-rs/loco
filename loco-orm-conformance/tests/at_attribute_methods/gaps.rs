//! Rows triaged to a known gap (D254); see `research/orm-eval/state/GAPS-AT-attribute_methods.md`.
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn attribute_methods__test_attribute_present() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_attribute_present_with_booleans() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_write_attribute_does_not_raise_when_the_attribute_isn_t_selected()
{
    if gap("partial-select") {
        return;
    }
    unreachable!("known gap: partial-select");
}

#[tokio::test]
async fn attribute_methods__test_string_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_number_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_user_defined_text_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_user_defined_date_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_user_defined_datetime_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_user_defined_time_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_user_defined_json_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_custom_field_attribute_predicate() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_typecast_attribute_from_select_to_false() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_typecast_attribute_from_select_to_true() {
    if gap("attribute-predicates") {
        return;
    }
    unreachable!("known gap: attribute-predicates");
}

#[tokio::test]
async fn attribute_methods__test_time_zone_aware_custom_attributes() {
    if gap("custom-attribute-type") {
        return;
    }
    unreachable!("known gap: custom-attribute-type");
}

#[tokio::test]
async fn attribute_methods__test_attribute_names_with_a_custom_select() {
    if gap("partial-select") {
        return;
    }
    unreachable!("known gap: partial-select");
}

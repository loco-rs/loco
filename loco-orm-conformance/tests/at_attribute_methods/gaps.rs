//! Rows triaged to a known gap (D254); see `research/orm-eval/state/GAPS-PP.md`.
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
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


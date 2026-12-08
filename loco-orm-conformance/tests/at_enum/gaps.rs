//! Rows of `enum_test.rb` triaged to a known gap (D254); see `research/orm-eval/state/GAPS-PP.md`.
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `enum :rating, { low: 0.0, medium: 0.5, high: 1.0 }` over a float column (`enum_test.rb:515`).
#[tokio::test]
async fn enum__test_enum_with_float_values() {
    if gap("enum-float-values") {
        return;
    }
    unreachable!("known gap: enum-float-values");
}

/// `attribute :status, default: 2; enum :status, ..` (`enum_test.rb:832`).
#[tokio::test]
async fn enum__test_enum_on_custom_attribute_with_default() {
    if gap("attribute-default") {
        return;
    }
    unreachable!("known gap: attribute-default");
}

/// `enum :status, [..], default: :published` (`enum_test.rb:842`).
#[tokio::test]
async fn enum__test_overloaded_default_by_default() {
    if gap("attribute-default") {
        return;
    }
    unreachable!("known gap: attribute-default");
}

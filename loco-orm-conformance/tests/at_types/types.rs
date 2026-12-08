//! `types_test.rb`: the one row is a known gap (D254, `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `Class.new(Type::Value) { def serialize(_) = raise }`: a user type whose `serialize`
/// raises, over an attribute assigned twice (`types_test.rb:8`).
#[tokio::test]
async fn types__test_attributes_which_are_invalid_for_database_can_still_be_reassigned() {
    if gap("custom-attribute-type") {
        return;
    }
    unreachable!("known gap: custom-attribute-type");
}

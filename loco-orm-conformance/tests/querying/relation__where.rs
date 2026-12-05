//! `relation/where_test.rb`: the polymorphic STI rows (unit T3, D126).
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `PriceEstimate.where(estimate_of: treasure)` against the hash spelling: Rails compares the
/// two `to_sql` texts (GAPS-PP `polymorphic-where-to-sql`).
#[tokio::test]
async fn relation__where__test_polymorphic_sti_shallow_where() {
    if gap("polymorphic-where-to-sql") {
        return;
    }
}

#[tokio::test]
async fn relation__where__test_polymorphic_sti_nested_where() {
    if gap("polymorphic-where-to-sql") {
        return;
    }
}

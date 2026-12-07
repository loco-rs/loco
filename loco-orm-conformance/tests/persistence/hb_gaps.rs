//! Rows of unit HB (D218) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn locking__test_removing_has_and_belongs_to_many_associations_upon_destroy() {
    // Rails L571: relation-unloaded-sql
    if gap("relation-unloaded-sql") {
        return;
    }
    unreachable!("known gap: relation-unloaded-sql");
}

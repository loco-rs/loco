//! Rows of unit HB (D218) that need something loco-orm does not build: the port stops on both
//! dialects and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn transactions__test_update_should_rollback_on_failure() {
    // Rails L654: update-collection-ids
    if gap("update-collection-ids") {
        return;
    }
    unreachable!("known gap: update-collection-ids");
}

#[tokio::test]
async fn transactions__test_update_should_rollback_on_failure_2() {
    // Rails L663: update-collection-ids
    if gap("update-collection-ids") {
        return;
    }
    unreachable!("known gap: update-collection-ids");
}

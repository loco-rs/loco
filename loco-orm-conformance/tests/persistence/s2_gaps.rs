//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_raises_when_index_is_missing() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "insert-all-unique-by-index") {
        return;
    }
    if known_gap(Dialect::Postgres, "insert-all-unique-by-index") {
        return;
    }
}


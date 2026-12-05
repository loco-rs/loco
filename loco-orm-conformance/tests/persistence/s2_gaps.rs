//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_with_index_finding_options() {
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

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_finds_index_with_inverted_unique_by_columns() {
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

#[tokio::test]
async fn persistence__test_create_columns_not_equal_attributes() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "instantiate-unknown-attribute") {
        return;
    }
    if known_gap(Dialect::Postgres, "instantiate-unknown-attribute") {
        return;
    }
}

#[tokio::test]
async fn persistence__test_update_columns_not_equal_attributes() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "instantiate-unknown-attribute") {
        return;
    }
    if known_gap(Dialect::Postgres, "instantiate-unknown-attribute") {
        return;
    }
}

#[tokio::test]
async fn persistence__test_reset_column_information_resets_children() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "runtime-column-information") {
        return;
    }
    if known_gap(Dialect::Postgres, "runtime-column-information") {
        return;
    }
}

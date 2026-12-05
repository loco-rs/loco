//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn calculations__test_pluck_without_column_names() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "pluck-all-columns") {
        return;
    }
    if known_gap(Dialect::Postgres, "pluck-all-columns") {
        return;
    }
}

#[tokio::test]
async fn column_alias__test_column_alias() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "result-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "result-object") {
        return;
    }
}

#[tokio::test]
async fn result__test_cast_values_returns_rows_after_type_casting() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "result-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "result-object") {
        return;
    }
}

#[tokio::test]
async fn result__test_cast_values_uses_identity_type_for_unknown_types() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "result-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "result-object") {
        return;
    }
}

#[tokio::test]
async fn result__test_cast_values_returns_single_dimensional_array_if_single_column() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "result-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "result-object") {
        return;
    }
}

#[tokio::test]
async fn result__test_cast_values_can_receive_types_to_use_instead() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "result-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "result-object") {
        return;
    }
}

#[tokio::test]
async fn result__test_column_types_handles_nil_types_in_the_column_types_array() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "result-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "result-object") {
        return;
    }
}

#[tokio::test]
async fn scoping__named_scoping__test_scoped_are_lazy_loaded_if_table_still_does_not_exist() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "lazy-schema-load") {
        return;
    }
    if known_gap(Dialect::Postgres, "lazy-schema-load") {
        return;
    }
}

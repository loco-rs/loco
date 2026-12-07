//! Unit RR (D219): `suppressor_test.rb`. `Model.suppress { .. }` is a scope on the class that
//! every save inside it consults; here a write goes through the executor it is given, so the
//! block has nothing to switch (GAPS-PP `suppress`).
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn suppressor__test_suppresses_create() {
    if gap("suppress") {
        return;
    }
    unreachable!("known gap: suppress");
}

#[tokio::test]
async fn suppressor__test_suppresses_update() {
    if gap("suppress") {
        return;
    }
    unreachable!("known gap: suppress");
}

#[tokio::test]
async fn suppressor__test_suppresses_create_in_callback() {
    if gap("suppress") {
        return;
    }
    unreachable!("known gap: suppress");
}

#[tokio::test]
async fn suppressor__test_resumes_saving_after_suppression_complete() {
    if gap("suppress") {
        return;
    }
    unreachable!("known gap: suppress");
}

#[tokio::test]
async fn suppressor__test_suppresses_validations_on_create() {
    if gap("suppress") {
        return;
    }
    unreachable!("known gap: suppress");
}

#[tokio::test]
async fn suppressor__test_suppresses_when_nested_multiple_times() {
    if gap("suppress") {
        return;
    }
    unreachable!("known gap: suppress");
}

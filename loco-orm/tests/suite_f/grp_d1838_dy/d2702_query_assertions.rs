//! D2702: Rails' `assert_queries_count`, `assert_no_queries`, `assert_queries_match` as `loco_orm::query_assertions`.
use loco_orm::prelude::*;
use loco_orm::query_assertions::*;
use loco_orm::raw;

async fn one(db: &Db) {
    let _ = raw::execute("SELECT 1").run().on(db).await;
}

#[tokio::test]
async fn count_and_messages() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert_queries_count(&db, 1, one(&db)).await;
    let (_, bad) = check_queries_count(&db, Some(2), false, one(&db)).await;
    assert!(bad.unwrap_err().contains("1 instead of 2 queries"));
    let (_, bad) = check_queries_count(&db, Some(0), false, one(&db)).await;
    assert!(bad.unwrap_err().contains("1 instead of 0 queries"));
    assert_any_queries(&db).on(one(&db)).await;
    let (_, bad) = check_queries_count(&db, None, false, async {}).await;
    assert!(bad.unwrap_err().contains("1 or more queries expected"));
    assert_no_queries(&db).on(async {}).await;
    let (_, bad) = check_queries_count(&db, Some(0), false, one(&db)).await;
    assert!(bad.is_err());
}

#[tokio::test]
async fn matching() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert_queries_match(&db, "SELECT", Some(1), one(&db)).await;
    assert_queries_match(&db, "SELECT", None, one(&db)).await;
    let (_, bad) = check_queries_match(&db, "SELECT", Some(2), false, one(&db)).await;
    assert!(bad.unwrap_err().contains("1 instead of 2 queries"));
    let (_, bad) = check_queries_match(&db, "ORDER BY", Some(1), false, one(&db)).await;
    assert!(bad.unwrap_err().contains("0 instead of 1 queries"));
    let (_, bad) = check_queries_match(&db, "something", None, false, async {}).await;
    assert!(bad
        .unwrap_err()
        .contains("1 or more queries expected, but none were executed"));
    assert_no_queries_match(&db, "something").on(async {}).await;
    assert_no_queries_match(&db, |q: &str| q.contains("ORDER BY")).on(one(&db)).await;
    let (_, bad) = check_queries_match(&db, "SELECT", Some(0), false, one(&db)).await;
    assert!(bad.unwrap_err().contains("1 instead of 0"));
}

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
    assert_queries_count(1, one(&db)).on(&db).await;
    let ((), bad) = check_queries_count(Some(2), false, one(&db)).on(&db).await;
    assert!(bad.unwrap_err().contains("1 instead of 2 queries"));
    let ((), bad) = check_queries_count(Some(0), false, one(&db)).on(&db).await;
    assert!(bad.unwrap_err().contains("1 instead of 0 queries"));
    assert_any_queries(one(&db)).on(&db).await;
    let ((), bad) = check_queries_count(None, false, async {}).on(&db).await;
    assert!(bad.unwrap_err().contains("1 or more queries expected"));
    assert_no_queries(async {}).on(&db).await;
    let ((), bad) = check_queries_count(Some(0), false, one(&db)).on(&db).await;
    assert!(bad.is_err());
}

#[tokio::test]
async fn matching() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert_queries_match("SELECT", Some(1), one(&db))
        .on(&db)
        .await;
    assert_queries_match("SELECT", None, one(&db)).on(&db).await;
    let ((), bad) = check_queries_match("SELECT", Some(2), false, one(&db))
        .on(&db)
        .await;
    assert!(bad.unwrap_err().contains("1 instead of 2 queries"));
    let ((), bad) = check_queries_match("ORDER BY", Some(1), false, one(&db))
        .on(&db)
        .await;
    assert!(bad.unwrap_err().contains("0 instead of 1 queries"));
    let ((), bad) = check_queries_match("something", None, false, async {})
        .on(&db)
        .await;
    assert!(bad
        .unwrap_err()
        .contains("1 or more queries expected, but none were executed"));
    assert_no_queries_match("something", async {}).on(&db).await;
    assert_no_queries_match(|q: &str| q.contains("ORDER BY"), one(&db))
        .on(&db)
        .await;
    let ((), bad) = check_queries_match("SELECT", Some(0), false, one(&db))
        .on(&db)
        .await;
    assert!(bad.unwrap_err().contains("1 instead of 0"));
}

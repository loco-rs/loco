//! `assertions/query_assertions_test.rb` (D2705): Rails' `assert_queries_count`, `assert_no_queries`,
//! `assert_queries_match` as `loco_orm::query_assertions` (D2702). Rails' `assert_raises(Minitest::Assertion)` is the
//! `Err(String)` of a `check_*` call (mapped to the label `failed`, D1957); its message is checked by `check_match`
//! against what Rails' text means for loco-orm's: the counts and the `Queries:` heading.
use loco_orm::query_assertions::*;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_failed, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn first(db: &Db) {
    let _ = Post::query().order(Post::id).first().on(db).await;
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_count() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    assert_queries_count(1, first(db)).on(db).await;
    let ((), two) = check_queries_count(Some(2), false, first(db)).on(db).await;
    check_failed("L16", &two);
    check_match(
        "L19",
        &two.unwrap_err(),
        "1 instead of 2 queries were executed\\. Queries:",
    );
    let ((), zero) = check_queries_count(Some(0), false, first(db)).on(db).await;
    check_failed("L21", &zero);
    check_match(
        "L24",
        &zero.unwrap_err(),
        "1 instead of 0 queries were executed\\. Queries:",
    );
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_count_any() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    assert_any_queries(first(db)).on(db).await;
    let ((), none) = check_queries_count(None, false, async {}).on(db).await;
    check_failed("L30", &none);
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_no_queries() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    assert_no_queries(async {}).on(db).await;
    let ((), one) = check_queries_count(Some(0), false, first(db)).on(db).await;
    check_failed("L38", &one);
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_match() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    assert_queries_match("LIMIT", Some(1), first(db))
        .on(db)
        .await;
    assert_queries_match("LIMIT", None, first(db)).on(db).await;
    let ((), two) = check_queries_match("LIMIT", Some(2), false, first(db))
        .on(db)
        .await;
    check_failed("L47", &two);
    check_match(
        "L50",
        &two.unwrap_err(),
        "1 instead of 2 queries were executed\\.\\nQueries:",
    );
    let ((), zero) = check_queries_match("LIMIT", Some(0), false, first(db))
        .on(db)
        .await;
    check_failed("L52", &zero);
    check_match(
        "L55",
        &zero.unwrap_err(),
        "1 instead of 0 queries were executed\\.\\nQueries:",
    );
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_match_with_matcher() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    // Rails' matcher is the bound-parameter text `"posts"."id" = ? LIMIT ?`; loco-orm sends the id as a value.
    let ((), none) =
        check_queries_match(r#"WHERE "posts"."id" = ? LIMIT ?"#, Some(1), false, async {
            let _ = Post::filter(Post::id.eq(Id::new(1))).first().on(db).await;
        })
        .on(db)
        .await;
    check_failed("L59", &none);
    check_match(
        "L64",
        &none.unwrap_err(),
        "0 instead of 1 queries were executed\\.\\nQueries:",
    );
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_match_when_there_are_no_queries() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    let ((), none) = check_queries_match("something", None, false, async {})
        .on(db)
        .await;
    check_failed("L68", &none);
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_no_queries_match() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    assert_no_queries_match("something", async {}).on(db).await;
    let ((), some) = check_queries_match("ORDER BY", Some(0), false, first(db))
        .on(db)
        .await;
    check_failed("L76", &some);
    check_match(
        "L79",
        &some.unwrap_err(),
        "1 instead of 0 queries were executed\\.\\nQueries:",
    );
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_no_queries_match_matcher() {
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    let ((), some) = check_queries_match("ORDER BY", Some(0), false, first(db))
        .on(db)
        .await;
    check_failed("L83", &some);
}

/// `Post.columns`: the table's columns, read from the schema cache or from the database.
async fn columns(db: &Db) {
    db.columns_hash("posts").await.unwrap();
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_count_include_schema() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    columns(db).await; // load columns
    let ((), none) = check_queries_count(None, true, columns(db)).on(db).await;
    check_failed("L93", &none);
    db.reset_column_information("posts");
    Box::pin(assert_queries_count_with_schema(db, columns(db))).await;
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_no_queries_include_schema() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    assert_no_queries(async {}).on(db).await;
    let ((), one) = check_queries_count(Some(0), false, first(db)).on(db).await;
    check_failed("L104", &one);
    db.reset_column_information("posts");
    let ((), schema) = check_queries_count(Some(0), true, columns(db)).on(db).await;
    check_failed("L109", &schema);
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_queries_match_include_schema() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    columns(db).await;
    let ((), none) = check_queries_match("SELECT", None, true, columns(db))
        .on(db)
        .await;
    check_failed("L116", &none);
    db.reset_column_information("posts");
    let ((), some) = check_queries_match("SELECT", None, true, columns(db))
        .on(db)
        .await;
    some.unwrap();
}

#[tokio::test]
async fn assertions__query_assertions__test_assert_no_queries_match_include_schema() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["posts"]).await;
    let db = cx.db();
    columns(db).await;
    let ((), quiet) = check_queries_match("SELECT", Some(0), true, columns(db))
        .on(db)
        .await;
    quiet.unwrap();
    db.reset_column_information("posts");
    let ((), loud) = check_queries_match("SELECT", Some(0), true, columns(db))
        .on(db)
        .await;
    check_failed("L129", &loud);
}

async fn assert_queries_count_with_schema(db: &Db, fut: impl std::future::Future<Output = ()>) {
    let ((), verdict) = check_queries_count(None, true, fut).on(db).await;
    verdict.unwrap();
}

//! `adapters/postgresql/optimizer_hints_test.rb` (unit QR, D1054). The statement shape is checked
//! on every dialect; `explain` needs the `pg_hint_plan` extension, which the test server lacks.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Clause;
use loco_orm::Dialect;

#[model(table_name = "qr_hint_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: i64,
}

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE qr_hint_posts (id INTEGER PRIMARY KEY, author_id INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO qr_hint_posts (author_id) VALUES (1),(1),(1),(1),(1),(1),(0)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db
}

fn sql<L: loco_orm::load::LoadSet<Post>>(q: &Query<Post, Post, L>) -> String {
    q.to_sql(Dialect::Postgres).unwrap()
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints() {
    let q = Post::query()
        .optimizer_hints("SeqScan(posts)")
        .filter(Post::author_id.in_list([0_i64, 1]));
    assert!(
        sql(&q).starts_with("SELECT /*+ SeqScan(posts) */"),
        "{}",
        sql(&q)
    );
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_with_count_subquery() {
    let db = db().await;
    let q = Post::query()
        .optimizer_hints("SeqScan(posts)")
        .filter(Post::author_id.in_list([0_i64, 1]))
        .limit(5);
    assert_eq!(q.count().on(&db).await.unwrap(), 5);
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_is_sanitized() {
    let q = Post::query().optimizer_hints("/*+ SeqScan(posts) */");
    assert!(sql(&q).starts_with("SELECT /*+ SeqScan(posts) */"));
    let q = Post::query().optimizer_hints("**// \"posts\".*, //**");
    assert!(
        sql(&q).starts_with("SELECT /*+ ** // \"posts\".*, // ** */"),
        "{}",
        sql(&q)
    );
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_with_unscope() {
    let q = Post::query()
        .optimizer_hints("/*+ SeqScan(posts) */")
        .filter(Post::author_id.in_list([0_i64, 1]))
        .unscope(Clause::OptimizerHints);
    assert!(
        sql(&q).starts_with("SELECT \"qr_hint_posts\".\"id\""),
        "{}",
        sql(&q)
    );
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_with_or() {
    let hinted = || Post::query().optimizer_hints("SeqScan(posts)");
    assert!(sql(&hinted().or(Post::query())).starts_with("SELECT /*+ SeqScan(posts) */"));
    let both = sql(&hinted().or(Post::query().optimizer_hints("IndexScan(posts)")));
    assert!(both.contains("/*+ SeqScan(posts) */"), "{both}");
    assert!(!both.contains("IndexScan"), "{both}");
    let right = sql(&Post::query().or(Post::query().optimizer_hints("IndexScan(posts)")));
    assert!(!right.contains("IndexScan"), "{right}");
}

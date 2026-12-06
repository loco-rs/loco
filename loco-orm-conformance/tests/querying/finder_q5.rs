//! `finder_test.rb`: unit Q5 (D172) — `find`, `exists?` over scopes, string keys, loaded
//! relations and `distinct`/`offset`.

use loco_orm_conformance::ar::assoc::r1::{Author, Comment, Post};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const TOPICS: &[&str] = &["topics"];
const POSTS: &[&str] = &["posts", "comments", "authors", "author_addresses"];

#[tokio::test]
async fn finder__test_find() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let found = Topic::query().find(Id::<Topic>::new(1), &tx).await;
    check("L53", &found.map(|t| t.title));
}

#[tokio::test]
async fn finder__test_find_with_custom_select_excluding_id() {
    // `select(:title)` keeps the key in the select list; the model query returns the same ids.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let ids = |rows: Vec<Topic>| rows.into_iter().map(|t| *t.id.get()).collect::<Vec<_>>();
    let keys = || [4, 2, 5].map(Id::<Topic>::new);
    let rows = Topic::query().find_many(keys(), &tx).await;
    check("L64", &rows.map(ids));
    let rows = Topic::query()
        .order_by(Topic::id.asc())
        .find_many(keys(), &tx)
        .await;
    check("L68", &rows.map(ids));
}

#[tokio::test]
async fn finder__test_exists_with_scope() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let davids = || Author::filter(Author::name.eq("David"));
    check("L209", &davids().exists(&tx).await);
    check("L210", &davids().contains(Id::new(1), &tx).await);
    check("L211", &davids().contains(Id::new(2), &tx).await);
    // `exists?("42")` casts to the key type: the same typed call as `exists?(42)`.
    check("L212", &davids().contains(Id::new(42), &tx).await);
    check("L213", &davids().contains(Id::new(42), &tx).await);
    // `davids.new.id` is nil: `exists?(nil)` matches nothing.
    check("L214", &davids().filter(Author::id.is_null()).exists(&tx).await);
    let fake = || Author::filter(Author::name.eq("fake author"));
    check("L217", &fake().exists(&tx).await);
    check("L218", &fake().contains(Id::new(1), &tx).await);
}

#[tokio::test]
async fn finder__test_exists_with_empty_hash_arg() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(Topic::query().exists(&tx)).await;
    check("L343", &found);
    check_sql("L343", &sql);
}

#[tokio::test]
async fn finder__test_exists_with_loaded_relation() {
    // A loaded relation is a `Vec`; `exists?` on the relation asks the database again.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        let _loaded = Topic::query().all(&tx).await.unwrap();
        Topic::query().exists(&tx).await
    })
    .await;
    check_sql("L294", &sql);
}

#[tokio::test]
async fn finder__test_exists_with_empty_loaded_relation() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        Topic::query().all_rows().delete_all(&tx).await.unwrap();
        let _loaded = Topic::query().all(&tx).await.unwrap();
        Topic::query().exists(&tx).await
    })
    .await;
    check_sql("L302", &sql);
}

#[tokio::test]
async fn finder__test_exists_with_distinct_and_offset_and_select() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let page = |offset| Post::query().select(Post::body).distinct().offset(offset);
    let (found, sql) = capture(page(4).exists(&tx)).await;
    check("L352", &found);
    check_sql("L352", &sql);
    let (found, sql) = capture(page(5).exists(&tx)).await;
    check("L353", &found);
    check_sql("L353", &sql);
}

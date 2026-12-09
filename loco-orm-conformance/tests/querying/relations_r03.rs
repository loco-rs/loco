//! `relations_test.rb`: rows whose SQL string is only incidental (`order("id ASC")`,
//! `where("a = ?", x)`), spelled with the typed builder (unit PY, D662, L337).

use loco_orm_conformance::models::{Author, Post, Topic};
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "topics"];

#[tokio::test]
async fn relations__test_multivalue_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .filter(Post::author_id.eq(1))
        .filter(Post::id.eq(Id::new(1)))
        .all(&tx)
        .await
        .unwrap();
    check("L68", &posts.len());
}

#[tokio::test]
async fn relations__test_finding_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The hash, array and `?`-bind spellings are one typed `eq`.
    for (line, name) in [("L268", "David"), ("L269", "Mary"), ("L270", "Mary")] {
        let found = Author::query()
            .filter(Author::name.eq(name))
            .all(&tx)
            .await
            .unwrap();
        let names: Vec<String> = found.iter().map(|a| a.name.clone()).collect();
        check(line, &names);
    }
}

// `find_by("author_id = 2")` and `find_by("author_id = ?", 2)` are `find_by(author_id.eq(2))`:
// the string only spells the condition (L337). `!` is `required()`.
async fn first_by_author(tx: &impl Executor) -> loco_orm::Result<Option<Post>> {
    Post::query()
        .order_by(Post::id.asc())
        .find_by(Post::author_id.eq(2), tx)
        .await
}

#[tokio::test]
async fn relations__test_find_by_with_non_hash_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L2078", &first_by_author(&tx).await.unwrap());
}

#[tokio::test]
async fn relations__test_find_by_with_multi_arg_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L2082", &first_by_author(&tx).await.unwrap());
}

#[tokio::test]
async fn relations__test_find_by_returns_nil_if_the_record_is_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `"1 = 0"` is a condition nothing satisfies: `id` is never null.
    let found = Post::query().find_by(Post::id.is_null(), &tx).await;
    check("L2086", &found.unwrap());
}

#[tokio::test]
async fn relations__test_find_by_with_non_hash_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L2102", &first_by_author(&tx).await.required().unwrap());
}

#[tokio::test]
async fn relations__test_find_by_with_multi_arg_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L2106", &first_by_author(&tx).await.required().unwrap());
}

#[tokio::test]
async fn relations__test_find_by_raises_recordnotfound_if_the_record_is_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Post::query().find_by(Post::id.is_null(), &tx).await;
    check_err("L2114", &found.required());
}

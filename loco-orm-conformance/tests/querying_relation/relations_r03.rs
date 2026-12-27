//! `relations_test.rb`: rows whose SQL string is only incidental (`order("id ASC")`,
//! `where("a = ?", x)`), spelled with the typed builder (unit PY, D675, L337). The rows about the string form
//! itself use `raw::condition`.

use loco_orm::raw::condition;
use loco_orm::sql::count_of;
use loco_orm_conformance::models::{Author, Post};
use loco_orm_conformance::oracle::{check_err, unchecked};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "topics", "comments"];

#[tokio::test]
async fn relations__test_multivalue_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::filter(
        condition("author_id = ? AND id = ?")
            .bind(1_i64)
            .bind(1_i64),
    )
    .all()
    .on(&tx)
    .await
    .unwrap();
    check("L68", &posts.len());
}

#[tokio::test]
async fn relations__test_finding_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The hash is a typed `eq`; the array and the `?` form are one text with its value.
    let text = || condition("name = ?").bind("Mary".to_owned());
    for (line, query) in [
        ("L268", Author::filter(Author::name.eq("David"))),
        ("L269", Author::filter(text())),
        ("L270", Author::filter(text())),
    ] {
        let found = query.all().on(&tx).await.unwrap();
        let names: Vec<String> = found.iter().map(|a| a.name.clone()).collect();
        check(line, &names);
    }
}

/// `Post.order(:id).find_by(condition)`; `!` is `required()`.
async fn first_by(
    condition: loco_orm::raw::RawCond,
    tx: &impl Executor,
) -> loco_orm::Result<Option<Post>> {
    Post::query()
        .order(Post::id.asc())
        .find_by(condition)
        .on(tx)
        .await
}

#[tokio::test]
async fn relations__test_find_by_with_non_hash_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = first_by(condition("author_id = 2"), &tx).await;
    check("L2078", &found.unwrap());
}

#[tokio::test]
async fn relations__test_find_by_with_multi_arg_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = first_by(condition("author_id = ?").bind(2_i64), &tx).await;
    check("L2082", &found.unwrap());
}

#[tokio::test]
async fn relations__test_find_by_returns_nil_if_the_record_is_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Post::query().find_by(condition("1 = 0")).on(&tx).await;
    check("L2086", &found.unwrap());
}

#[tokio::test]
async fn relations__test_find_by_with_non_hash_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = first_by(condition("author_id = 2"), &tx).await;
    check("L2102", &found.required().unwrap());
}

#[tokio::test]
async fn relations__test_find_by_with_multi_arg_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = first_by(condition("author_id = ?").bind(2_i64), &tx).await;
    check("L2106", &found.required().unwrap());
}

#[tokio::test]
async fn relations__test_find_by_raises_recordnotfound_if_the_record_is_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Post::query().find_by(condition("1 = 0")).on(&tx).await;
    check_err("L2114", &found.required());
}

#[tokio::test]
async fn relations__test_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1043", &Post::query().count().on(&tx).await.unwrap());
    // `count(:all)` and `count(:id)`: `id` is never null, so the same count.
    check("L1044", &Post::query().count().on(&tx).await.unwrap());
    let by_id = Post::query()
        .select(count_of(Post::id))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1045", &by_id);
    let over_one = Post::filter(condition("legacy_comments_count > 1"));
    check("L1047", &over_one.count().on(&tx).await.unwrap());
    let none = Post::filter(Post::legacy_comments_count.eq(0));
    check("L1048", &none.count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn relations__test_multiple_selects() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order(Post::id.asc())
        .select(Post::legacy_comments_count)
        .merge_select(Post::query().select(Post::title))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1123", &post.clone().map(|(_, title)| title));
    check("L1124", &post.map(|(count, _)| count));
}

#[tokio::test]
async fn relations__test_find_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ordered = || Author::query().order(Author::id.asc());
    let results = ordered().find_many([1, 2]).on(&tx).await.unwrap();
    unchecked("L825", &["assert_kind_of"], "the rows are a `Vec` by type");
    check("L826", &results.len());
    check("L827", &results[0].name);
    check("L828", &results[1].name);
    check("L829", &ordered().find_many([1, 2]).on(&tx).await.unwrap());
    let missing = ordered()
        .filter(Author::name.eq("lifo"))
        .find_many([1, 42])
        .on(&tx)
        .await;
    check_err("L831", &missing);
    check_err("L832", &ordered().find_many([42, 43]).on(&tx).await);
}

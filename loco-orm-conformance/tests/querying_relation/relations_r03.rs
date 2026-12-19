//! `relations_test.rb`: rows whose SQL string is only incidental (`order("id ASC")`,
//! `where("a = ?", x)`), spelled with the typed builder (unit PY, D675, L337).

use loco_orm::sql::count_of;
use loco_orm_conformance::models::{Author, Post};
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "topics", "comments"];

#[tokio::test]
async fn relations__test_multivalue_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .filter(Post::author_id.eq(1))
        .filter(Post::id.eq(Id::new(1)))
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
    // The hash, array and `?`-bind spellings are one typed `eq`.
    for (line, name) in [("L268", "David"), ("L269", "Mary"), ("L270", "Mary")] {
        let found = Author::query()
            .filter(Author::name.eq(name))
            .all()
            .on(&tx)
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
        .order(Post::id.asc())
        .find_by(Post::author_id.eq(2))
        .on(tx)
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
    let found = Post::query().find_by(Post::id.is_null()).on(&tx).await;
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
    let found = Post::query().find_by(Post::id.is_null()).on(&tx).await;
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
    let over_one = Post::query()
        .filter(Post::legacy_comments_count.gt(1))
        .count()
        .on(&tx)
        .await;
    check("L1047", &over_one.unwrap());
    let none = Post::query()
        .filter(Post::legacy_comments_count.eq(0))
        .count()
        .on(&tx);
    check("L1048", &none.await.unwrap());
}

#[tokio::test]
async fn relations__test_multiple_selects() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .select((Post::legacy_comments_count, Post::title))
        .order(Post::id.asc())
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

//! `unsafe_raw_sql_test.rb` (unit HY, D242): the rows that pass typed columns where Rails passes
//! symbols. The string and `Arel.sql` rows are `na(R03)` and the "disallows" rows are compile-fail
//! probes. A direction is `.asc()` / `.desc()`, so the spellings Rails coerces (`:ASC`, `"asc"`)
//! have no typed form (`na(R17)`, D205 `spec:type-guaranteed:order-direction`).

use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments"];

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_symbol_column_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(:title).pluck(:id)`.
    let ids = Post::query()
        .order(Post::title)
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L23", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_downcase_symbol_direction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(title: :asc).pluck(:id)`.
    let ids = Post::query()
        .order(Post::title.asc())
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L31", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(:author_id, :title).pluck(:id)`.
    let ids = Post::query()
        .order((Post::author_id, Post::title))
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L55", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_mixed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(:author_id, title: :asc).pluck(:id)`.
    let ids = Post::query()
        .order(Post::author_id)
        .order(Post::title.asc())
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L63", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_symbol_column_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.pluck(:title)`, in primary key order.
    let titles = Post::query()
        .order(Post::id.asc())
        .select(Post::title)
        .all()
        .on(&tx)
        .await;
    check("L220", &titles);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_multiple_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.pluck(:title, :id)`.
    let values = Post::query()
        .order(Post::id.asc())
        .select((Post::title, Post::id))
        .all()
        .on(&tx)
        .await;
    check("L228", &values);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_column_names_with_includes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).pluck(:title, :id)` reads the `LEFT OUTER JOIN`: one value per
    // comment, so a post with two comments appears twice.
    let values = Post::query()
        .eager_load(Post::comments)
        .order((Post::id.asc(), Comment::id.asc()))
        .select((Post::title, Post::id))
        .all()
        .on(&tx)
        .await;
    // The statement has no order the test names; Rails' own two reads agree, the recorded list is
    // in the database's join order.
    check_unordered("L236", &values);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_auto_generated_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.pluck(:tags_count)`: a column no `attribute` line declares.
    let counts = Post::query()
        .order(Post::id.asc())
        .select(Post::tags_count)
        .all()
        .on(&tx)
        .await;
    check("L244", &counts);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_always_allows_arel() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(Arel.sql("length(title)")).pluck(:title)`: the typed `length` expression.
    let titles = Post::query()
        .order(length(Post::title))
        .select(Post::title)
        .all()
        .on(&tx)
        .await;
    check_unordered("L137", &titles);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_always_allows_arel() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).pluck(:title, Arel.sql("length(title)"))`.
    let values = Post::query()
        .eager_load(Post::comments)
        .order((Post::id.asc(), Comment::id.asc()))
        .select((Post::title, length(Post::title)))
        .all()
        .on(&tx)
        .await;
    check_unordered("L293", &values);
}

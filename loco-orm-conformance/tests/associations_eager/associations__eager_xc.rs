//! `associations/eager_test.rb`: raw SQL text beside an include (unit XC, D2225). `includes(..).references(..).order("posts.id")` is
//! `with(..)` + `references(..)` + a `raw_expr` order: the query names a table it does not read, so the include is read through a join.
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "categories",
    "categories_posts",
];

#[tokio::test]
async fn associations__eager__test_calculate_with_string_in_from_and_eager_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let count = RPost::query()
        .from_raw("authors, posts")
        .eager_load(RPost::comments)
        .filter(raw::condition("posts.author_id = authors.id"))
        .count(&tx)
        .await
        .unwrap();
    check("L247", &count);
}

#[tokio::test]
async fn associations__eager__test_with_two_tables_in_from_without_getting_double_quoted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = RPost::query()
        .from_raw("authors, posts")
        .eager_load(RPost::comments)
        .filter(raw::condition("posts.author_id = authors.id"))
        .order_by(raw_expr::<i64>("posts.id"))
        .all(&tx)
        .await
        .unwrap();
    check("L252", &posts[0].comments().len());
}

async fn belongs_to_with_order(key: &str, order: &str) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let read = RComment::query()
        .with(RComment::post)
        .references(RComment::post)
        .order_by(raw_expr::<i64>(order))
        .all(&tx)
        .await;
    check_holds(key, read.is_ok());
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_order_string_with_unquoted_table_name(
) {
    belongs_to_with_order("L515", "posts.id").await;
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_order_string_with_quoted_table_name(
) {
    belongs_to_with_order("L521", "\"posts\".\"id\"").await;
}

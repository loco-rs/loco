//! `associations/eager_test.rb`: raw SQL text beside an include (unit XC, D2225). `includes(..).references(..).order("posts.id")` is
//! `includes(..)` + `references(..)` + a `raw_expr` order: the query names a table it does not read, so the include is read through a join.
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::j1;
use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
use loco_orm_conformance::ar::assoc::xc::XcRating;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;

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
        .count()
        .on(&tx)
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
        .order(raw_expr::<i64>("posts.id"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L252", &posts[0].comments().len());
}

async fn belongs_to_with_order(key: &str, order: &str) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let read = RComment::query()
        .includes(RComment::post)
        .references(RComment::post)
        .order(raw_expr::<i64>(order))
        .all()
        .on(&tx)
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

#[tokio::test]
async fn associations__eager__test_join_eager_with_empty_order_should_generate_valid_sql() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).order("").where(comments: { body: .. }).first`: the blank order text is dropped.
    let post = RPost::query()
        .includes(RPost::comments)
        .order(raw_expr::<i64>(""))
        .references(RPost::comments)
        .filter(raw::condition("comments.body = ?").bind("Thank you for the welcome".to_owned()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1366", &post.as_deref());
}

#[tokio::test]
async fn associations__eager__test_preloading_associations_with_string_joins_and_order_references()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (author, sql) = capture(
        j1::Author::query()
            .includes(j1::Author::posts)
            .joins_sql("LEFT JOIN posts ON posts.author_id = authors.id")
            .order(raw_expr::<String>("posts.title DESC"))
            .first()
            .on(&tx),
    )
    .await;
    let author = author.unwrap().unwrap();
    check("L1483/1:assert_equal", &sql.statements.len());
    // `assert_no_queries { assert_equal 5, author.posts.size }`
    let (posts, sql) = capture(async { author.posts().len() }).await;
    check("L1486/0:assert_equal", &posts);
    check("L1486/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_loading_association_with_string_joins() {
    let cx = Cx::new(&["ratings", "taggings", "tags", "comments", "posts"]).await;
    let tx = cx.tx().await;
    let rating = XcRating::query().first().on(&tx).await.unwrap().unwrap();
    let related = rating
        .related(XcRating::taggings_with_no_tag)
        .all()
        .on(&tx)
        .await;
    check(
        "L113",
        &crate::common::relation("Tagging", &related.map(crate::common::models_of)),
    );
    let preloaded = XcRating::query()
        .includes(XcRating::taggings_with_no_tag)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L116",
        &crate::common::relation(
            "Tagging",
            &Ok::<_, loco_orm::Error>(crate::common::models_of(
                preloaded.taggings_with_no_tag().to_vec(),
            )),
        ),
    );
    let eager = XcRating::query()
        .eager_load(XcRating::taggings_with_no_tag)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L119",
        &crate::common::relation(
            "Tagging",
            &Ok::<_, loco_orm::Error>(crate::common::models_of(
                eager.taggings_with_no_tag().to_vec(),
            )),
        ),
    );
}

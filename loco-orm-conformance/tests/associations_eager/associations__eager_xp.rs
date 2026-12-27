//! `associations/eager_test.rb` rows left at na(R03) whose raw `where` string sits beside an eager
//! load (unit XP, D3505): the condition is `raw::condition`, the eager load is typed.

use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::r3::RComment;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments", "authors"];

/// `Comment.includes(:post).references(:posts).where(<text>, 4)`: the eager-loaded read with the
/// raw condition naming the joined table, checked as Rails' `assert_nothing_raised` at `key`.
async fn comments_of_post_4(key: &str, text: &str) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let read = RComment::query()
        .includes(RComment::post)
        .references(RComment::post)
        .filter(condition(text).bind(4_i64))
        .all()
        .on(&tx)
        .await;
    check_holds(key, read.is_ok());
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_conditions_string_with_unquoted_table_name(
) {
    comments_of_post_4("L491", "posts.id = ?").await;
}

#[tokio::test]
async fn associations__eager__test_eager_association_loading_with_belongs_to_and_conditions_string_with_quoted_table_name(
) {
    // `quote_table_name("posts.id")`
    comments_of_post_4("L509", "\"posts\".\"id\" = ?").await;
}

#[tokio::test]
async fn associations__eager__test_eager_with_floating_point_numbers() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.all.merge!(where: "123.456 = 123.456", includes: :post)`: the numbers name no
    // table, so the post is preloaded, not joined: two statements.
    let (rows, sql) = capture(
        RComment::filter(condition("123.456 = 123.456"))
            .includes(RComment::post)
            .all()
            .on(&tx),
    )
    .await;
    let n = if rows.is_ok() {
        sql.statements.len()
    } else {
        usize::MAX
    };
    check("L1093", &n);
}

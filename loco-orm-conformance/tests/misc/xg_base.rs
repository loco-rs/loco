//! `base_test.rb` rows recheck (D2629): what a Rust model can observe of the Rails tests that are about class machinery.
use loco_orm::model::Column;
use loco_orm_conformance::ar::assoc::xg::AliasPost;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

fn column_name<C: Column>(_: C) -> &'static str {
    C::NAME
}

/// `Post.arel_table["body"] == Post.arel_table[:body] == Post.arel_table[:text]`: the alias names the `body` column.
#[tokio::test]
async fn base__test_arel_attribute_normalization() {
    let _cx = Cx::new(&[]).await;
    check_held(
        "L124",
        &["assert_equal"],
        column_name(AliasPost::body) == "body",
    );
    check_held(
        "L125",
        &["assert_equal"],
        column_name(AliasPost::text) == column_name(AliasPost::body),
    );
}

/// `dev.dup`: a copy of a record starts from its values (the aggregate over `salary` reads the same amount).
#[tokio::test]
async fn base__test_dup_with_aggregate_of_same_name_as_attribute() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let dev = Developer::find(1, &tx).await.unwrap();
    let dup = Developer::new_from(&dev);
    check("L1019", &dup.attribute(Developer::salary));
}

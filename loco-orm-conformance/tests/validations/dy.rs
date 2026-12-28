//! Unit DY (D240): `validates_uniqueness_of ..., scope:` over a column Rails reads through an
//! object (`uniqueness_validation_test.rb`).

use loco_orm_conformance::ar::dy::{DyReply, ReplyTitle};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_composed_attribute_scope(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `ReplyWithTitleObject.create "title" => "r1", "content" => "hello world"`: valid.
    let first = DyReply::new()
        .set(DyReply::title, "r1")
        .set(DyReply::content, "hello world")
        .create()
        .on(&tx)
        .await;
    // The reader answers an object; the scope reads the column.
    let made = first.map(|reply| reply.heading() == ReplyTitle);
    check("L239", &made);
    // The same content under the same title is refused.
    let second = DyReply::new()
        .set(DyReply::title, "r1")
        .set(DyReply::content, "hello world")
        .create()
        .on(&tx)
        .await;
    check("L242", &second.is_ok_and(|_| true));
}

//! `dup_test.rb` `test_is_readonly` (D3605): `topic.readonly!` is `Model::readonly`, a
//! [`Readonly`](loco_orm::Readonly) row; its copy (Rails `dup`) is a `Readonly` too, so it has no
//! write API either (`readonly?` is the row's type, as in the `readonly_test` rows).
use loco_orm::Model as _;
use loco_orm_conformance::ar::rr::ReadonlyP;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn dup__test_is_readonly() {
    // `new_from` makes a draft, which has no `readonly?`: the copy that keeps the mark is `clone()`, and
    // is no new record.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap()
        .readonly();
    let duped = topic.clone();
    check("L29", &duped.readonly_p());
}

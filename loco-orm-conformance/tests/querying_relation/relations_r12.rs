//! `relations_test.rb`: rows once ruled n/a(R12) "Arel node internals" whose subject is a
//! real query (unit AR, D575). `Topic.arel_table[:id].asc` is the typed `Topic::id.asc()`;
//! `.lower` is `lower(Topic::title)`; the order is a typed term, so the same rows read back.

use loco_orm::expr::lower;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::t::Topic;

#[tokio::test]
async fn relations__test_finding_with_arel_order() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order(Topic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L281", &topics.len());
    let first = Topic::query()
        .order(Topic::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L282", &first.title);
}

#[tokio::test]
async fn relations__test_reverse_arel_order_with_function() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let first = Topic::query()
        .order(lower(Topic::title).asc())
        .reverse_order()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L316", &first.title);
}

#[tokio::test]
async fn relations__test_finding_last_with_arel_order() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let last = Topic::query()
        .order(Topic::id.asc())
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L425", &last.title);
}

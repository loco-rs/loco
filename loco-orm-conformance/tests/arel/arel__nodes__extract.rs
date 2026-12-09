//! `arel/nodes/extract_test.rb`: `Nodes::Extract` and its alias. Rails compiles the node
//! to `EXTRACT(.. FROM ..)` on every dialect (D561); SQLite rejects it only when run.

use loco_orm::sql::{extract, DatePart};
use loco_orm_conformance::arel::{Named, UserClock};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__extract__test_should_extract_field() {
    let cx = Cx::arel().await;
    let q = UserClock::query().select(extract(DatePart::Date, UserClock::timestamp));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L8", &sql);
}

#[tokio::test]
async fn arel__nodes__extract__test_as_should_alias_the_extract() {
    let cx = Cx::arel().await;
    let q = UserClock::query()
        .select(extract(DatePart::Date, UserClock::timestamp).as_(Named::foo));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L16", &sql);
}

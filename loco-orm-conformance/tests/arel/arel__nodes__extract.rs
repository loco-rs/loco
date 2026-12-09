//! `arel/nodes/extract_test.rb`: `Nodes::Extract` and its alias. Rails compiles the node
//! without running it; SQLite has no `EXTRACT`, so both rows are PostgreSQL only (D561).

use loco_orm::sql::{extract, DatePart};
use loco_orm_conformance::arel::{Named, UserClock};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__extract__test_should_extract_field() {
    // SQLite has no EXTRACT; the row is declared for PostgreSQL only.
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    let q = UserClock::query().select(extract(DatePart::Date, UserClock::timestamp));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L8", &sql);
}

#[tokio::test]
async fn arel__nodes__extract__test_as_should_alias_the_extract() {
    // SQLite has no EXTRACT; the row is declared for PostgreSQL only.
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    let q = UserClock::query()
        .select(extract(DatePart::Date, UserClock::timestamp).as_(Named::foo));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L16", &sql);
}

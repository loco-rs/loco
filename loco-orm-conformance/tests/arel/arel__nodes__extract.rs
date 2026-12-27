//! `arel/nodes/extract_test.rb`: `Nodes::Extract` and its alias. Rails compiles the node
//! to `EXTRACT(.. FROM ..)` on every dialect (D561). SQLite has no `EXTRACT`, so loco-orm runs
//! `strftime` there (D956); the port compares the Postgres text, which is Rails' text, and
//! does not run it.

#![allow(deprecated, reason = "Arel's `extract(\"date\")`")]

use loco_orm::sql::{extract, DatePart};
use loco_orm_conformance::arel::{Named, UserClock};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__extract__test_should_extract_field() {
    let _cx = Cx::arel().await;
    let q = UserClock::query().select(extract(DatePart::Date, UserClock::timestamp));
    let sql = Sql::of(&q, loco_orm::Dialect::Postgres);
    check_sql("L8", &sql);
}

#[tokio::test]
async fn arel__nodes__extract__test_as_should_alias_the_extract() {
    let _cx = Cx::arel().await;
    let q =
        UserClock::query().select(extract(DatePart::Date, UserClock::timestamp).as_(Named::foo));
    let sql = Sql::of(&q, loco_orm::Dialect::Postgres);
    check_sql("L16", &sql);
}

//! `type/date_test.rb`.

use loco_orm::cast;
use loco_orm::exec::DefaultTimezone;
use loco_orm::multiparameter::{self, Part, Parts};
use loco_orm::types::AttributeType as _;
use loco_orm_conformance::oracle::check_today;
use loco_orm_conformance::prelude::*;

/// A date from its parts, `{ 1 => year, 2 => month, 3 => day }`.
fn from_parts(date: [i64; 3]) -> Option<Date> {
    let parts: Parts = (1..).zip(date.map(|n| Some(Part::Int(n)))).collect();
    multiparameter::date("date", &parts, DefaultTimezone::Utc).unwrap()
}

#[tokio::test]
async fn am__type__date__test_type_cast_date() {
    use chrono::Datelike as _;
    let cx = Cx::active_model().await;
    check("L10", &cast::DateAttr::cast(None::<&str>.into()).unwrap());
    check("L11", &cast::date(""));
    check("L12", &cast::date(" "));
    check("L13", &cast::date("ABC"));
    check("L14", &cast::date(&" ".repeat(129)));
    let today = cx.db().now().date_naive();
    let text = today.format("%F").to_string();
    let shown = |date: Option<Date>| date.unwrap().format("%F").to_string();
    check_today("L19", &shown(cast::date(&text)), today);
    let parts = [
        i64::from(today.year()),
        i64::from(today.month()),
        i64::from(today.day()),
    ];
    check_today("L20", &shown(from_parts(parts)), today);
}

#[tokio::test]
async fn am__type__date__test_returns_correct_year() {
    let _cx = Cx::active_model().await;
    check("L31", &from_parts([1, 1, 1]));
}

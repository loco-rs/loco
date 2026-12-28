//! `type/time_test.rb`.

use loco_orm::cast::{self, TimeAttr};
use loco_orm::exec::DefaultTimezone;
use loco_orm::multiparameter::{self, Part, Parts};
use loco_orm::types::AttributeType;
use loco_orm::zone::{with_zone_sync, TimeZone, ZonedTimeAttr};
use loco_orm_conformance::oracle::check_pair_equal;
use loco_orm_conformance::prelude::*;

/// Rails holds a time as a moment on 2000-01-01.
fn cast(text: &str) -> Option<NaiveDateTime> {
    cast::time_on_day_one(text)
}

fn on_day_one(time: Time) -> NaiveDateTime {
    Date::from_ymd_opt(2000, 1, 1).unwrap().and_time(time)
}

#[tokio::test]
async fn am__type__time__test_type_cast_time() {
    let cx = Cx::active_model().await;
    check("L10", &TimeAttr::<6>::cast(None::<&str>.into()).unwrap());
    check("L11", &cast(""));
    check("L12", &cast("ABC"));
    check("L13", &cast(&" ".repeat(129)));
    let now = cx.db().now().format("%T").to_string();
    let back = cast(&now).unwrap().format("%T").to_string();
    check_held("L16", &["assert_equal"], back == now);
    check("L18", &cast("2015-06-13T19:45:54+03:00"));
    check("L19", &cast("06:07:08+09:00"));
    let parts: Parts = (4..)
        .zip([16, 45, 54].map(|n| Some(Part::Int(n))))
        .collect();
    let time = multiparameter::time_of_day("time", &parts, DefaultTimezone::Utc).unwrap();
    check("L20", &time.map(on_day_one));
    check("L21", &cast("2023-01-01T00:00:00-03:30"));
}

#[tokio::test]
async fn am__type__time__test_user_input_in_time_zone() {
    use chrono::Timelike as _;
    let _cx = Cx::active_model().await;
    let zone = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone_sync(zone, || {
        let input = |text: Option<&str>| ZonedTimeAttr::cast(text.into()).unwrap();
        let hour = |text: Option<&str>| input(text).map(|at| at.time().hour());
        check("L27", &hour(None));
        check("L28", &hour(Some("")));
        check("L29", &hour(Some("ABC")));
        check("L30", &hour(Some(&" ".repeat(129))));
        let offset = "-08:00";
        let text = format!("2015-02-09T19:45:54{offset}");
        check("L35", &hour(Some(&text)));
        let hours = input(Some(&text)).unwrap().offset_hours();
        check(
            "L36",
            &format!("{}{:02}:00", if hours < 0 { '-' } else { '+' }, hours.abs()),
        );
    });
}

#[tokio::test]
async fn am__type__time__test_serialize_cast_value_is_equivalent_to_serialize_after_cast() {
    let _cx = Cx::active_model().await;
    let text = "1999-12-31T12:34:56.789-10:00";
    let value = TimeAttr::<1>::cast(text.into()).unwrap().unwrap();
    let serialized = TimeAttr::<1>::serialize(&value);
    let cast_value = TimeAttr::<1>::try_serialize(&value).unwrap();
    check_pair_equal("L44", &on_day_one(serialized), &on_day_one(cast_value));
    check("L44#0", &on_day_one(cast_value));
}

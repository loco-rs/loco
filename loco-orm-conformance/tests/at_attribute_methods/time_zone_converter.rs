//! `attribute_methods/time_zone_converter_test.rb`.
use loco_orm_conformance::prelude::*;

/// `topics` has `bonus_time`, a `time` column.
const FIXTURES: &[&str] = &["topics"];

#[tokio::test]
async fn attribute_methods__time_zone_converter__test_time_attribute_dirty_tracking_with_fixed_date(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create!(bonus_time: "08:00")`, `reload`, `topic.bonus_time = "08:00"`: the same value is not
    // a change. Zones are UTC only (SPEC 12.20), so the `Time.zone = "Tokyo"` set-up is not a step.
    let eight = Time::from_hms_opt(8, 0, 0).expect("08:00");
    let topic = crate::models::AtTopic::new()
        .set(crate::models::AtTopic::bonus_time, eight)
        .create()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    let pending = topic
        .change()
        .set(crate::models::AtTopic::bonus_time, eight);
    check(
        "L62",
        &!pending.will_save_change_to(crate::models::AtTopic::bonus_time),
    );
}

/// Rails `test_time_attributes_with_fixed_date_normalization`: with `Time.zone = "Tokyo"` a `time`
/// attribute casts `"14:30"` to 2000-01-01 14:30 in the zone, every time.
#[tokio::test]
async fn attribute_methods__time_zone_converter__test_time_attributes_with_fixed_date_normalization(
) {
    use chrono::{Datelike, Timelike};
    use loco_orm::types::Attr;
    use loco_orm::zone::{with_zone, TimeZone, ZonedTimeAttr};
    let _cx = Cx::new(&[]).await;
    with_zone(TimeZone::named("Tokyo").unwrap(), async {
        let first = Attr::<ZonedTimeAttr>::cast("14:30")
            .unwrap()
            .unwrap()
            .0
            .time();
        check("L30", &i64::from(first.year()));
        check("L31", &i64::from(first.month()));
        check("L32", &i64::from(first.day()));
        check("L33", &i64::from(first.hour()));
        check("L34", &i64::from(first.minute()));
        let second = Attr::<ZonedTimeAttr>::cast("14:30")
            .unwrap()
            .unwrap()
            .0
            .time();
        check("L38", &i64::from(second.year()));
        check("L39", &i64::from(second.month()));
        check("L40", &i64::from(second.day()));
    })
    .await;
}

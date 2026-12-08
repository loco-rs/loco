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
        .bonus_time(eight)
        .create(&tx)
        .await
        .unwrap()
        .reload(&tx)
        .await
        .unwrap();
    let pending = topic.change().bonus_time(eight);
    check(
        "L62",
        &!pending.will_save_change_to(crate::models::AtTopic::bonus_time),
    );
}

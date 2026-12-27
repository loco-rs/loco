//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

// ---- upsert target (D220) ------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::t1::Speedometer;
use loco_orm_conformance::prelude::*;

/// `Speedometer.upsert_all [{ speedometer_id: "s1", .. }]` with no unique index on its configured
/// primary key: `ArgumentError`, "No unique index found for `speedometer_id`", before any statement.
#[tokio::test]
async fn insert_all__test_upsert_all_updates_existing_record_by_configured_primary_key_fails_when_database_supports_insert_conflict_target(
) {
    let cx = Cx::new(&["speedometers"]).await;
    let tx = cx.tx().await;
    let result = Speedometer::upsert_all([Speedometer::new()
        .set(Speedometer::speedometer_id, "s1")
        .set(Speedometer::name, "New Speedometer")])
    .on_conflict(Speedometer::speedometer_id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await;
    check_err("L487", &result);
    let message = match &result {
        Err(loco_orm::Error::Configuration(message)) => Some(message.clone()),
        _ => None,
    };
    check("L490", &message);
}

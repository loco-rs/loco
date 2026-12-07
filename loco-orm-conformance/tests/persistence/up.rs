//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn locking__test_with_lock_sets_isolation() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_raises_when_no_unique_index_found_for_composite_primary_key() {
    if gap("composite-keys") {
        return;
    }
    unreachable!("known gap: composite-keys");
}

#[tokio::test]
async fn persistence__test_destroy_with_invalid_ids_for_a_model_that_expects_composite_keys() {
    if gap("composite-keys") {
        return;
    }
    unreachable!("known gap: composite-keys");
}


// ---- upsert target (D220) ------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::t1::Speedometer;
use loco_orm_conformance::prelude::*;

/// `Speedometer.upsert_all [{ speedometer_id: "s1", .. }]` with no unique index on its configured
/// primary key: `ArgumentError`, "No unique index found for speedometer_id", before any statement.
#[tokio::test]
async fn insert_all__test_upsert_all_updates_existing_record_by_configured_primary_key_fails_when_database_supports_insert_conflict_target() {
    let cx = Cx::new(&["speedometers"]).await;
    let tx = cx.tx().await;
    let result = Speedometer::upsert_many([Speedometer::new().speedometer_id("s1").name("New Speedometer")])
        .on_conflict(Speedometer::speedometer_id)
        .update_all_columns()
        .run(&tx)
        .await;
    check_err("L487", &result);
    let message = match &result {
        Err(loco_orm::Error::Configuration(message)) => Some(message.clone()),
        _ => None,
    };
    check("L490", &message);
}

//! `dirty_test.rb` `partial insert off with ... default function attribute` (unit XB, D2145). With
//! partial writes off Rails writes every attribute, and the default-function column (`manufactured_at`
//! defaults to the database clock) must still get its default when unchanged and keep the given value
//! when set. loco-orm writes a `#[column(default)]` column only when the builder sets it, so the
//! default is the database's in both cases.
#![allow(non_snake_case)]

use chrono::{Duration, Timelike, Utc};
use loco_orm_conformance::models::Aircraft;
use loco_orm_conformance::oracle::{check_held, check_in_delta};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn dirty__test_partial_insert_off_with_unchanged_default_function_attribute() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let made = Aircraft::new().name("Boeing").create(&tx).await.unwrap();
    check("L944", &made.name);
    let aircraft = Aircraft::find(made.id, &tx).await.unwrap();
    check("L949", &aircraft.name);
    check_in_delta(
        "L950",
        Utc::now().naive_utc(),
        aircraft.manufactured_at.unwrap(),
        1.1,
    );
}

#[tokio::test]
async fn dirty__test_partial_insert_off_with_changed_default_function_attribute() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let when = (Utc::now() - Duration::days(365))
        .naive_utc()
        .with_nanosecond(0)
        .unwrap();
    let made = Aircraft::new()
        .name("Boeing2")
        .manufactured_at(Some(when))
        .create(&tx)
        .await
        .unwrap();
    check("L959", &made.name);
    check_held(
        "L960",
        &["assert_equal"],
        made.manufactured_at == Some(when),
    );
    let aircraft = Aircraft::find(made.id, &tx).await.unwrap();
    check("L965", &aircraft.name);
    check_held(
        "L966",
        &["assert_equal"],
        aircraft.manufactured_at == Some(when),
    );
}

// ---- assigning a key: `rekey` -----------------------------------------------------------------

#[tokio::test]
async fn primary_keys__test_primary_key_update_with_custom_key_name() {
    use loco_orm_conformance::ar::assoc::t1::Dashboard;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let dashboard = Dashboard::new()
        .dashboard_id("1")
        .create(&tx)
        .await
        .unwrap();
    // `dashboard.id = "2"; dashboard.save!`
    dashboard
        .change()
        .rekey("2".to_owned())
        .update(&tx)
        .await
        .unwrap();
    let first = Dashboard::query().first(&tx).await.unwrap().unwrap();
    check("L240", &first.dashboard_id);
}

#[tokio::test]
async fn persistence__test_update_columns_changing_id() {
    use loco_orm_conformance::models::Topic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(1), &tx).await.unwrap();
    // `topic.update_columns(id: 123)`
    let moved = topic
        .change()
        .rekey(Id::new(123))
        .update_columns(&tx)
        .await
        .unwrap();
    check("L1411", &*moved.id.get());
    let reloaded = moved.reload(&tx).await.unwrap();
    check("L1413", &*reloaded.id.get());
}

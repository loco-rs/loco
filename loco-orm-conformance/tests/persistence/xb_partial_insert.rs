//! `dirty_test.rb` `partial insert off with ... default function attribute` (unit XB, D2145). With
//! partial writes off Rails writes every attribute, and the default-function column (`manufactured_at`
//! defaults to the database clock) must still get its default when unchanged and keep the given value
//! when set. loco-orm writes a `#[column(default)]` column only when the builder sets it, so the
//! default is the database's in both cases.
#![allow(non_snake_case)]

use chrono::{Duration, Timelike, Utc};
use loco_orm_conformance::models::Aircraft;
use loco_orm_conformance::oracle::{check_held, check_in_delta, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn dirty__test_partial_insert_off_with_unchanged_default_function_attribute() {
    // `with_partial_writes Aircraft, false`: there is no such switch (D163), an insert always leaves an
    // unset column to its default. That one with every column works too is the known gap.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let aircraft = Aircraft::new().set(Aircraft::name, "Boeing");
    check("L944", &aircraft.attribute(Aircraft::name));
    let made = aircraft.create().on(&tx).await.unwrap();
    let aircraft = Aircraft::find(made.id).on(&tx).await.unwrap();
    check("L949", &aircraft.name);
    check_in_delta(
        "L950",
        Utc::now().naive_utc(),
        aircraft.manufactured_at.unwrap(),
        1.1,
    );
    let _ = known_gap(OracleDialect::current(), "partial-writes-switch");
}

#[tokio::test]
async fn dirty__test_partial_insert_off_with_changed_default_function_attribute() {
    // `with_partial_writes Aircraft, false`: there is no such switch (D163), an insert always names the
    // columns that are set. That one with every column works too is the known gap.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let when = (Utc::now() - Duration::days(365))
        .naive_utc()
        .with_nanosecond(0)
        .unwrap();
    let aircraft = Aircraft::new()
        .set(Aircraft::name, "Boeing2")
        .set(Aircraft::manufactured_at, Some(when));
    check("L959", &aircraft.attribute(Aircraft::name));
    check_held(
        "L960",
        &["assert_equal"],
        aircraft.attribute(Aircraft::manufactured_at) == Some(when),
    );
    let made = aircraft.create().on(&tx).await.unwrap();
    let aircraft = Aircraft::find(made.id).on(&tx).await.unwrap();
    check("L965", &aircraft.name);
    check_held(
        "L966",
        &["assert_equal"],
        aircraft.manufactured_at == Some(when),
    );
    let _ = known_gap(OracleDialect::current(), "partial-writes-switch");
}

// ---- assigning a key: `rekey` -----------------------------------------------------------------

#[tokio::test]
async fn primary_keys__test_primary_key_update_with_custom_key_name() {
    use loco_orm_conformance::ar::assoc::t1::Dashboard;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let dashboard = Dashboard::new()
        .set(Dashboard::dashboard_id, "1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `dashboard.id = "2"; dashboard.save!`
    dashboard
        .change()
        .rekey("2".to_owned())
        .update()
        .on(&tx)
        .await
        .unwrap();
    let first = Dashboard::query().first().on(&tx).await.unwrap().unwrap();
    check("L240", &first.dashboard_id);
}

#[tokio::test]
async fn persistence__test_update_columns_changing_id() {
    use loco_orm_conformance::models::Topic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(1)).on(&tx).await.unwrap();
    // `topic.update_columns(id: 123)`
    let moved = topic
        .change()
        .rekey(Id::new(123))
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1411", moved.id.get());
    let reloaded = moved.reload().on(&tx).await.unwrap();
    check("L1413", reloaded.id.get());
}

// ---- dirty state of a record that failed to save ---------------------------------------------

#[model(table_name = "pirates")]
pub struct DirtyPirate {
    pub id: Id<DirtyPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
}
loco_orm_conformance::ser_model!(DirtyPirate);

#[tokio::test]
async fn dirty__test_changed_attributes_should_be_preserved_if_save_failure() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let builder = DirtyPirate::new().set(DirtyPirate::parrot_id, Some(1));
    // `assert_not pirate.save`: the draft is cloned into `create`, which consumes it.
    let saved = builder.clone().create().on(&tx).await.is_ok();
    check("L400", &saved);
    let names = |b: &loco_orm::Build<DirtyPirate>| -> Vec<&'static str> {
        b.changes().iter().map(|c| c.column().name()).collect()
    };
    check("L1007#0", &!builder.changes().is_empty());
    check(
        "L1008#0",
        &builder.will_save_change_to(DirtyPirate::parrot_id),
    );
    check("L1009#0", &names(&builder));
    check(
        "L1010#0",
        &builder
            .attribute_change(DirtyPirate::parrot_id)
            .and_then(|c| c.0),
    );
    // `pirate.save!`
    let raised = builder.clone().create().on(&tx).await.map(|_| ());
    check_err("L405", &raised);
    check("L1007#1", &!builder.changes().is_empty());
    check(
        "L1008#1",
        &builder.will_save_change_to(DirtyPirate::parrot_id),
    );
    check("L1009#1", &names(&builder));
    check(
        "L1010#1",
        &builder
            .attribute_change(DirtyPirate::parrot_id)
            .and_then(|c| c.0),
    );
}

// ---- a record touched later is not dirty ---------------------------------------------------------

#[tokio::test]
async fn touch_later__test_touch_later_dont_set_dirty_attributes() {
    use loco_orm_conformance::ar::rr::RrInvoice;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let invoice = RrInvoice::new().create().on(&tx).await.unwrap();
    let touched = invoice.touch_later().on(&tx).await.unwrap();
    // `assert_not_predicate invoice, :changed?`: a changeset over the touched record has no change.
    check("L28", &!touched.change().has_changes_to_save());
}

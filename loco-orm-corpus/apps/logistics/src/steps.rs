//! Logistics steps L01..L10 (KPI 16 round, D1038): recursive routes, state machine with an
//! optimistic lock, numeric ranges, bulk status updates, soft delete, polymorphic events.
//! Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{json, Value};

use crate::schema::{Event, Leg, Location, Reach, Route, Shipment, Subject};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("L01", |db| Box::pin(l01(db))),
    ("L02", |db| Box::pin(l02(db))),
    ("L03", |db| Box::pin(l03(db))),
    ("L04", |db| Box::pin(l04(db))),
    ("L05", |db| Box::pin(l05(db))),
    ("L06", |db| Box::pin(l06(db))),
    ("L07", |db| Box::pin(l07(db))),
    ("L08", |db| Box::pin(l08(db))),
    ("L09", |db| Box::pin(l09(db))),
    ("L10", |db| Box::pin(l10(db))),
];

fn loc(n: i64) -> Id<Location> {
    Id::from(n)
}

fn now() -> Timestamp {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 30, 0).unwrap()
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

/// Everything reachable from `start` in at most `max` legs, with the hops and hours it took (UNION ALL).
fn walk(start: i64, max: i32) -> Query<Route> {
    Query::<Route>::recursive_cte(
        Leg::filter(Leg::from_id.eq(loc(start))).select((Leg::to_id, val(1i32), Leg::hours)),
        move |r| {
            r.join_on::<Leg, _, _>(Route::location_id.eq(Leg::from_id))
                .filter(Route::hops.lt(max))
                .select((Leg::to_id, Route::hops + 1, Route::hours + Leg::hours))
        },
    )
}

/// logistics.01 multi_leg_routes: every route of at most 3 legs out of Amsterdam to Budapest.
async fn l01(db: &Db) -> Value {
    let routes: Vec<Route> = walk(1, 3)
        .filter(Route::location_id.eq(loc(6)))
        .order((Route::hours, Route::hops))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        routes
            .iter()
            .map(|r| json!({"to": r.location_id.into_inner(), "hops": r.hops, "hours": r.hours}))
            .collect(),
    )
}

/// logistics.02 fastest_per_destination: min hours and fewest hops per reachable place.
async fn l02(db: &Db) -> Value {
    type Row = (Id<Location>, i64, Option<i32>, Option<i32>);
    let rows: Vec<Row> = Location::query()
        .with_cte(&walk(1, 4))
        .join_on::<Route, _, _>(Route::location_id.eq(Location::id))
        .order(Location::id)
        .group(Location::id)
        .select((Location::id, count(), min(Route::hours), min(Route::hops)))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(id, n, h, k)| json!({"loc": id.into_inner(), "walks": n, "fastest": h, "fewest": k}))
            .collect(),
    )
}

/// logistics.03 cycle_safe_reach: UNION walk over the FRA-VIE-BUD-ZAG-FRA loop terminates.
async fn l03(db: &Db) -> Value {
    let reach = Query::<Reach>::recursive_cte_distinct(
        Leg::filter(Leg::from_id.eq(loc(2))).select(Leg::to_id),
        |r| {
            r.join_on::<Leg, _, _>(Reach::location_id.eq(Leg::from_id))
                .select(Leg::to_id)
        },
    );
    let codes: Vec<String> = Location::query()
        .with_cte(&reach)
        .filter(Location::id.in_query(Reach::query().select(Reach::location_id)))
        .order(Location::code)
        .select(Location::code)
        .all(db)
        .await
        .unwrap();
    json!({"reach": codes})
}

fn code_of(s: &Shipment) -> Value {
    json!({"tracking": s.tracking, "status": s.status, "v": s.lock_version})
}

/// logistics.04 state_machine_lock: two handles on one shipment; the second write is stale.
async fn l04(db: &Db) -> Value {
    let mine = Shipment::find(1, db).await.unwrap();
    let theirs = Shipment::find(1, db).await.unwrap();
    let a = mine
        .change()
        .set(Shipment::status, "picked_up")
        .update(db)
        .await
        .unwrap();
    let lost = theirs
        .change()
        .set(Shipment::status, "cancelled")
        .update(db)
        .await;
    let lost_label = match &lost {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    };
    // Retry from a fresh read, then a stale delete.
    let fresh = Shipment::find(1, db).await.unwrap();
    let b = fresh
        .change()
        .set(Shipment::status, "in_transit")
        .update(db)
        .await
        .unwrap();
    let a_json = code_of(&a);
    let stale_delete = a.destroy(db).await;
    let del_label = match &stale_delete {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    };
    let now_row = Shipment::find(1, db).await.unwrap();
    json!({"a": a_json, "lost": lost_label, "b": code_of(&b), "stale_delete": del_label, "now": code_of(&now_row)})
}

/// logistics.05 numeric_ranges: weight bands and a lat/lng box.
async fn l05(db: &Db) -> Value {
    let light: Vec<String> =
        Shipment::filter(Shipment::weight_kg.between(Decimal::new(300, 2), Decimal::new(1000, 2)))
            .order(Shipment::tracking)
            .select(Shipment::tracking)
            .all(db)
            .await
            .unwrap();
    let boxed: Vec<String> = Location::filter(
        Location::lat.between(Decimal::new(480000, 4), Decimal::new(520000, 4))
            & Location::lng.between(Decimal::new(40000, 4), Decimal::new(170000, 4)),
    )
    .order(Location::code)
    .select(Location::code)
    .all(db)
    .await
    .unwrap();
    let (n, total, heavy): (i64, Option<Decimal>, Option<Decimal>) = Shipment::query()
        .select((count(), sum(Shipment::weight_kg), max(Shipment::weight_kg)))
        .one(db)
        .await
        .unwrap();
    json!({"light": light, "box": boxed, "n": n, "total": total.map(|d| dec(d, 2)), "heaviest": heavy.map(|d| dec(d, 2))})
}

/// logistics.06 bulk_status_returning: move all `created` to `picked_up`, then read back what moved.
async fn l06(db: &Db) -> Value {
    let ids: Vec<Id<Shipment>> = Shipment::filter(Shipment::status.eq("created"))
        .order(Shipment::id)
        .select(Shipment::id)
        .all(db)
        .await
        .unwrap();
    let moved = db
        .transaction(async |tx| {
            let n = Shipment::filter(Shipment::id.in_list(ids.clone()))
                .change()
                .set(Shipment::status, "picked_up")
                .update_all(tx)
                .await?;
            let rows: Vec<Shipment> = Shipment::filter(Shipment::id.in_list(ids.clone()))
                .order(Shipment::id)
                .all(tx)
                .await?;
            Ok::<_, Error>((n, rows))
        })
        .await
        .unwrap();
    json!({"updated": moved.0, "rows": moved.1.iter().map(code_of).collect::<Vec<_>>()})
}

/// logistics.07 soft_delete: delete, hide, restore, force delete.
async fn l07(db: &Db) -> Value {
    let s = Shipment::find(11, db).await.unwrap();
    s.destroy(db).await.unwrap();
    let hidden = Shipment::find(11, db).await.map(|_| true).unwrap_or(false);
    let live = Shipment::query().count(db).await.unwrap();
    let all = Shipment::query().with_deleted().count(db).await.unwrap();
    let gone: Vec<String> = Shipment::query()
        .only_deleted()
        .order(Shipment::tracking)
        .select(Shipment::tracking)
        .all(db)
        .await
        .unwrap();
    let back = Shipment::query()
        .only_deleted()
        .sole(db)
        .await
        .unwrap()
        .restore(db)
        .await
        .unwrap();
    let removed = Shipment::filter(Shipment::status.eq("delivered"))
        .delete_all(db)
        .await
        .unwrap();
    let still = Shipment::query()
        .with_deleted()
        .filter(Shipment::status.eq("delivered"))
        .count(db)
        .await
        .unwrap();
    let forced = Shipment::filter(Shipment::tracking.eq("LG-0012"))
        .force_delete_all(db)
        .await
        .unwrap();
    json!({"hidden": !hidden, "live": live, "all": all, "gone": gone,
           "restored": back.deleted_at.is_none(), "bulk_deleted": removed, "kept": still, "forced": forced,
           "total": Shipment::query().with_deleted().count(db).await.unwrap()})
}

/// logistics.08 polymorphic_events: events on shipments and locations.
async fn l08(db: &Db) -> Value {
    let on_ship = Event::filter(Event::subject.is_a::<Shipment>())
        .count(db)
        .await
        .unwrap();
    let on_loc = Event::filter(Event::subject.is_a::<Location>())
        .count(db)
        .await
        .unwrap();
    let ship = Shipment::find(5, db).await.unwrap();
    Event::new()
        .set_morph(Event::subject, ship.id)
        .set(Event::kind, "scan")
        .set(Event::note, Some("hub FRA".to_owned()))
        .set(Event::occurred_at, now())
        .create(db)
        .await
        .unwrap();
    Event::new()
        .set_morph(Event::subject, Subject::Location(loc(2)))
        .set(Event::kind, "closure")
        .set(Event::occurred_at, now())
        .create(db)
        .await
        .unwrap();
    let evs: Vec<Event> = Event::query().order(Event::id).all(db).await.unwrap();
    let of_5 = Event::filter(Event::subject.eq(Subject::Shipment(ship.id)))
        .count(db)
        .await
        .unwrap();
    json!({"ship": on_ship, "loc": on_loc, "of_5": of_5,
           "events": evs.iter().map(|e| json!({"id": e.id.into_inner(), "kind": e.kind, "note": e.note,
              "subject": match e.subject { Subject::Shipment(i) => json!(["Shipment", i.into_inner()]), Subject::Location(i) => json!(["Location", i.into_inner()]) }})).collect::<Vec<_>>()})
}

/// logistics.09 unique_with_deleted: a tracking number of a soft-deleted row is still taken.
async fn l09(db: &Db) -> Value {
    Shipment::find(3, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let dup = Shipment::new()
        .set(Shipment::tracking, "LG-0003")
        .set(Shipment::origin_id, loc(1))
        .set(Shipment::destination_id, loc(2))
        .set(Shipment::status, "created")
        .set(Shipment::weight_kg, Decimal::new(100, 2))
        .create(db)
        .await;
    json!({"error": dup.err().map(|e| e.label())})
}

/// logistics.10 bulk_insert_returning: insert a batch in a transaction and read the stored rows back.
async fn l10(db: &Db) -> Value {
    let rows: Vec<_> = (0..4)
        .map(|n| {
            Shipment::new()
                .set(Shipment::tracking, format!("LG-1{n:03}"))
                .set(Shipment::origin_id, loc(1 + n))
                .set(Shipment::destination_id, loc(8))
                .set(Shipment::status, "created")
                .set(Shipment::weight_kg, Decimal::new(250 + n * 10, 2))
        })
        .collect();
    let stored = db
        .transaction(async |tx| Shipment::insert_all(rows).returning(tx).await)
        .await
        .unwrap();
    Value::Array(
        stored
            .iter()
            .map(|s| json!({"tracking": s.tracking, "status": s.status, "w": dec(s.weight_kg, 2), "v": s.lock_version, "created": ts(&s.created_at)}))
            .collect(),
    )
}

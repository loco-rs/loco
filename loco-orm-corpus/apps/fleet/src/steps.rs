//! Fleet workload steps (F01-F12). Each returns the JSON `value` the SPEC defines.
//! F05-F11 need PostgreSQL multiranges, exclusion constraints, arrays and a custom range type;
//! on SQLite they print `{"n_a":"sqlite"}`.

use std::future::Future;
use std::ops::Bound;
use std::pin::Pin;

use loco_orm::expr::JsonPath;
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::{
    Booking, Customer, Km, KmBand, Reservation, Vehicle, VehicleProfile, VehicleWindows,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("F01", |db| Box::pin(f01(db))),
    ("F02", |db| Box::pin(f02(db))),
    ("F03", |db| Box::pin(f03(db))),
    ("F04", |db| Box::pin(f04(db))),
    ("F05", |db| Box::pin(f05(db))),
    ("F06", |db| Box::pin(f06(db))),
    ("F07", |db| Box::pin(f07(db))),
    ("F08", |db| Box::pin(f08(db))),
    ("F09", |db| Box::pin(f09(db))),
    ("F10", |db| Box::pin(f10(db))),
    ("F11", |db| Box::pin(f11(db))),
    ("F12", |db| Box::pin(f12(db))),
];

pub fn now() -> Timestamp {
    "2026-04-01T12:00:00Z".parse().unwrap()
}

fn t(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn vid(n: i64) -> Id<Vehicle> {
    Id::new(n)
}

fn ids<T>(v: &[Id<T>]) -> Vec<i64> {
    v.iter().map(|i| i.into_inner()).collect()
}

fn is_pg(db: &Db) -> bool {
    db.dialect() == Dialect::Postgres
}

fn n_a() -> Value {
    json!({"n_a": "sqlite"})
}

fn span(a: &str, b: &str) -> PgRange<Timestamp> {
    PgRange::from(t(a)..t(b))
}

fn windows(parts: &[(&str, &str)]) -> PgMultirange<Timestamp> {
    parts.iter().map(|(a, b)| span(a, b)).collect()
}

/// The bound of a stored range as the JSON the corpus prints.
fn bound(b: Option<&Bound<Timestamp>>) -> Value {
    match b {
        Some(Bound::Included(x) | Bound::Excluded(x)) => json!(ts(*x)),
        _ => Value::Null,
    }
}

fn pieces(m: &PgMultirange<Timestamp>) -> Value {
    json!(m
        .ranges()
        .iter()
        .map(|r| json!([bound(r.lower()), bound(r.upper())]))
        .collect::<Vec<_>>())
}

/// F01 stats of the active vehicles per class.
async fn f01(db: &Db) -> Value {
    type Row = (String, i64, Option<i64>, Option<i64>, Option<i64>);
    let rows: Vec<Row> = Vehicle::filter(Vehicle::status.eq("active"))
        .group(Vehicle::category)
        .select((
            Vehicle::category,
            count(),
            sum(Vehicle::seats),
            min(Vehicle::daily_cents),
            max(Vehicle::daily_cents),
        ))
        .order(Vehicle::category)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!({"category": r.0, "n": r.1, "seats": r.2, "min": r.3, "max": r.4}))
        .collect::<Vec<_>>())
}

/// F02 vehicle specs: the JSON document read at a path (both dialects) and `@>` (PostgreSQL).
async fn f02(db: &Db) -> Value {
    async fn pick(db: &Db, c: Cond<Vehicle>) -> Result<Vec<i64>, loco_orm::Error> {
        let v: Vec<Id<Vehicle>> = Vehicle::filter(c)
            .order(Vehicle::id)
            .select(Vehicle::id)
            .all(db)
            .await?;
        Ok(ids(&v))
    }
    let long = pick(db, Vehicle::specs.number_at(&["range_km"]).ge(700.0)).await;
    let electric = pick(db, Vehicle::specs.text_at(&["fuel"]).eq("electric")).await;
    let towbar = pick(
        db,
        Vehicle::specs.contains(Json(json!({"features": ["towbar"]}))),
    )
    .await;
    json!({
        "long_range": long.unwrap(),
        "electric": electric.unwrap(),
        "towbar": match towbar {
            Ok(v) => json!(v),
            Err(e) => json!({"error": e.label()}),
        },
    })
}

/// F03 reserve a vehicle in a transaction: a clash, a retired or serviced vehicle and a
/// cancelled overlap are application-level `conflict`s. Gold customers pay 90 percent.
async fn f03(db: &Db) -> Value {
    async fn reserve(
        db: &Db,
        vehicle: i64,
        customer: i64,
        from: &str,
        to: &str,
    ) -> Result<Value, loco_orm::Error> {
        let (from, to) = (t(from), t(to));
        db.transaction(async |tx| {
            let v = Vehicle::find(vid(vehicle), tx).await?;
            let c = Customer::find(Id::new(customer), tx).await?;
            if v.status != "active" {
                return Ok(json!({"error": "conflict"}));
            }
            let clashes = Reservation::filter(
                Reservation::vehicle_id.eq(v.id)
                    & Reservation::status.ne("cancelled")
                    & Reservation::starts_at.lt(to)
                    & Reservation::ends_at.gt(from),
            )
            .count(tx)
            .await?;
            if clashes > 0 {
                return Ok(json!({"error": "conflict"}));
            }
            let days = (to - from).num_days();
            let mut total = v.daily_cents * days;
            if c.tier == "gold" {
                total = total * 90 / 100;
            }
            let r = Reservation::new()
                .set(Reservation::vehicle_id, v.id)
                .set(Reservation::customer_id, c.id)
                .set(Reservation::starts_at, from)
                .set(Reservation::ends_at, to)
                .set(Reservation::status, "confirmed")
                .set(Reservation::total_cents, total)
                .create(tx)
                .await?;
            Ok({
                let _ = r;
                json!({"booked": true, "total": total})
            })
        })
        .await
    }
    json!({
        "clash": reserve(db, 1, 2, "2026-04-12T09:00:00Z", "2026-04-15T09:00:00Z").await.unwrap(),
        "between": reserve(db, 1, 3, "2026-04-13T09:00:00Z", "2026-04-20T09:00:00Z").await.unwrap(),
        "serviced": reserve(db, 6, 1, "2026-04-02T09:00:00Z", "2026-04-04T09:00:00Z").await.unwrap(),
        "cancelled_overlap": reserve(db, 7, 4, "2026-04-05T12:00:00Z", "2026-04-08T12:00:00Z").await.unwrap(),
        "gold": reserve(db, 3, 1, "2026-04-02T09:00:00Z", "2026-04-04T09:00:00Z").await.unwrap(),
    })
}

/// F04 reservation totals per customer, cancelled ones left out.
async fn f04(db: &Db) -> Value {
    let rows: Vec<(Id<Customer>, i64, Option<i64>)> =
        Reservation::filter(Reservation::status.ne("cancelled"))
            .group(Reservation::customer_id)
            .select((
                Reservation::customer_id,
                count(),
                sum(Reservation::total_cents),
            ))
            .order(Reservation::customer_id)
            .all(db)
            .await
            .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0.into_inner(), r.1, r.2]))
        .collect::<Vec<_>>())
}

/// F05 open windows as multiranges; overlapping and adjacent members merge on write.
async fn f05(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let split = windows(&[
        ("2026-05-01T00:00:00Z", "2026-05-15T00:00:00Z"),
        ("2026-05-20T00:00:00Z", "2026-06-01T00:00:00Z"),
    ]);
    let merging = windows(&[
        ("2026-05-01T00:00:00Z", "2026-05-10T00:00:00Z"),
        ("2026-05-05T00:00:00Z", "2026-05-20T00:00:00Z"),
        ("2026-05-20T00:00:00Z", "2026-06-01T00:00:00Z"),
    ]);
    for v in [1, 2, 3, 4, 5, 7, 8, 10] {
        let open = if v % 2 == 1 {
            split.clone()
        } else {
            merging.clone()
        };
        VehicleWindows::new()
            .set(VehicleWindows::vehicle_id, vid(v))
            .set(VehicleWindows::open, open)
            .create(db)
            .await
            .unwrap();
    }
    let rows: Vec<VehicleWindows> = VehicleWindows::query()
        .order(VehicleWindows::vehicle_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.vehicle_id.into_inner(), pieces(&r.open)]))
        .collect::<Vec<_>>())
}

/// F06 which vehicles are open: for a whole stay (`@>` a range), at an instant (`@>` a value),
/// and overlapping a set of days (`&&` a multirange).
async fn f06(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    async fn pick(db: &Db, c: Cond<VehicleWindows>) -> Vec<i64> {
        let v: Vec<Id<Vehicle>> = VehicleWindows::filter(c)
            .order(VehicleWindows::vehicle_id)
            .select(VehicleWindows::vehicle_id)
            .all(db)
            .await
            .unwrap();
        ids(&v)
    }
    json!({
        "whole_stay": pick(db, VehicleWindows::open.contains_range(span("2026-05-10T00:00:00Z", "2026-05-14T00:00:00Z"))).await,
        "across_gap": pick(db, VehicleWindows::open.contains_range(span("2026-05-14T00:00:00Z", "2026-05-21T00:00:00Z"))).await,
        "at_instant": pick(db, VehicleWindows::open.contains_value(t("2026-05-17T12:00:00Z"))).await,
        "touching": pick(db, VehicleWindows::open.overlaps(windows(&[
            ("2026-05-15T00:00:00Z", "2026-05-16T00:00:00Z"),
            ("2026-05-31T00:00:00Z", "2026-06-02T00:00:00Z"),
        ]))).await,
    })
}

/// F07 computed multiranges: the windows left once some days are blocked, and the outer bounds
/// and the number of pieces of every vehicle's windows.
async fn f07(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let blocks = windows(&[
        ("2026-05-03T00:00:00Z", "2026-05-05T00:00:00Z"),
        ("2026-05-12T00:00:00Z", "2026-05-22T00:00:00Z"),
    ]);
    type Row = (
        Id<Vehicle>,
        PgMultirange<Timestamp>,
        i32,
        Option<Timestamp>,
        Option<Timestamp>,
    );
    let rows: Vec<Row> = VehicleWindows::query()
        .select((
            VehicleWindows::vehicle_id,
            VehicleWindows::open.difference(blocks),
            VehicleWindows::open.range_count(),
            VehicleWindows::open.lower_bound(),
            VehicleWindows::open.upper_bound(),
        ))
        .order(VehicleWindows::vehicle_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!({
            "vehicle": r.0.into_inner(),
            "left": pieces(&r.1),
            "pieces": r.2,
            "from": r.3.map(ts),
            "to": r.4.map(ts),
        }))
        .collect::<Vec<_>>())
}

/// F08 bookings under the exclusion constraint: back-to-back periods are accepted, an overlapping
/// one is refused with the constraint's name, a different vehicle is unaffected.
async fn f08(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    async fn book(db: &Db, v: i64, c: i64, a: &str, b: &str) -> Value {
        match Booking::new()
            .set(Booking::vehicle_id, vid(v))
            .set(Booking::customer_id, Id::new(c))
            .set(Booking::period, span(a, b))
            .create(db)
            .await
        {
            Ok(_) => json!("booked"),
            Err(e @ loco_orm::Error::ExclusionViolation(_)) => {
                json!({"error": "conflict", "constraint": e.constraint()})
            }
            Err(e) => json!({"error": e.label()}),
        }
    }
    let results = json!([
        book(db, 1, 1, "2026-05-01T00:00:00Z", "2026-05-05T00:00:00Z").await,
        book(db, 1, 2, "2026-05-05T00:00:00Z", "2026-05-10T00:00:00Z").await,
        book(db, 1, 3, "2026-05-04T00:00:00Z", "2026-05-06T00:00:00Z").await,
        book(db, 3, 3, "2026-05-02T00:00:00Z", "2026-05-04T00:00:00Z").await,
        book(db, 5, 4, "2026-05-12T00:00:00Z", "2026-05-15T00:00:00Z").await,
        book(db, 5, 1, "2026-05-14T00:00:00Z", "2026-05-16T00:00:00Z").await,
    ]);
    type Row = (
        Id<Vehicle>,
        Id<Customer>,
        Option<Timestamp>,
        Option<Timestamp>,
    );
    let rows: Vec<Row> = Booking::query()
        .select((
            Booking::vehicle_id,
            Booking::customer_id,
            Booking::period.lower_bound(),
            Booking::period.upper_bound(),
        ))
        .order((Booking::vehicle_id, Booking::period.lower_bound()))
        .all(db)
        .await
        .unwrap();
    json!({
        "results": results,
        "stored": rows.iter().map(|r| json!([r.0.into_inner(), r.1.into_inner(), r.2.map(ts), r.3.map(ts)])).collect::<Vec<_>>(),
    })
}

/// F09 range operators on the bookings, and the vehicles that are both open and unbooked for a
/// stay (the multirange of F05 against the ranges of F08).
async fn f09(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    async fn pick(db: &Db, c: Cond<Booking>) -> Vec<(i64, i64)> {
        let v: Vec<(Id<Vehicle>, Id<Customer>)> = Booking::filter(c)
            .order((Booking::vehicle_id, Booking::customer_id))
            .select((Booking::vehicle_id, Booking::customer_id))
            .all(db)
            .await
            .unwrap();
        v.iter()
            .map(|r| (r.0.into_inner(), r.1.into_inner()))
            .collect()
    }
    let stay = || span("2026-05-04T00:00:00Z", "2026-05-13T00:00:00Z");
    let busy: Vec<Id<Vehicle>> = Booking::filter(Booking::period.overlaps(stay()))
        .order(Booking::vehicle_id)
        .select(Booking::vehicle_id)
        .distinct()
        .all(db)
        .await
        .unwrap();
    let open: Vec<Id<Vehicle>> =
        VehicleWindows::filter(VehicleWindows::open.contains_range(stay()))
            .order(VehicleWindows::vehicle_id)
            .select(VehicleWindows::vehicle_id)
            .all(db)
            .await
            .unwrap();
    let busy = ids(&busy);
    let free: Vec<i64> = ids(&open)
        .into_iter()
        .filter(|v| !busy.contains(v))
        .collect();
    json!({
        "overlap": pick(db, Booking::period.overlaps(stay())).await,
        "at_may_5": pick(db, Booking::period.contains_value(t("2026-05-05T00:00:00Z"))).await,
        "inside_may_1_10": pick(db, Booking::period.contained_by(span("2026-05-01T00:00:00Z", "2026-05-10T00:00:00Z"))).await,
        "touching_may_10": pick(db, Booking::period.adjacent_to(span("2026-05-10T00:00:00Z", "2026-05-11T00:00:00Z"))).await,
        "before_may_12": pick(db, Booking::period.strictly_left_of(span("2026-05-12T00:00:00Z", "2026-06-01T00:00:00Z"))).await,
        "free_for_stay": free,
    })
}

fn band(lower: Bound<f64>, upper: Bound<f64>) -> KmBand {
    let m = |b: Bound<f64>| match b {
        Bound::Included(v) => Bound::Included(CustomRange::<Km>(v)),
        Bound::Excluded(v) => Bound::Excluded(CustomRange::<Km>(v)),
        Bound::Unbounded => Bound::Unbounded,
    };
    PgRange::new(m(lower), m(upper))
}

fn num(b: Option<&Bound<CustomRange<Km>>>) -> Value {
    match b {
        Some(Bound::Included(x) | Bound::Excluded(x)) => json!(x.0),
        _ => Value::Null,
    }
}

/// F10 vehicle profiles: a text array, a custom `floatrange` band and a jsonb document.
async fn f10(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    use Bound::{Excluded, Included, Unbounded};
    let profiles = [
        (
            1,
            vec!["city", "bluetooth"],
            band(Included(0.0), Excluded(60000.0)),
            json!({"warranty": {"years": 2}, "colour": "red"}),
        ),
        (
            2,
            vec!["city", "cruise"],
            band(Included(30000.0), Excluded(90000.0)),
            json!({"warranty": {"years": 3}, "colour": "blue"}),
        ),
        (
            3,
            vec!["city", "charger"],
            band(Included(0.0), Included(40000.0)),
            json!({"warranty": {"years": 3}, "colour": "white"}),
        ),
        (
            4,
            vec!["charger", "autopilot"],
            band(Included(0.0), Excluded(80000.0)),
            json!({"warranty": {"years": 4}, "colour": "black"}),
        ),
        (
            5,
            vec!["towbar", "cruise"],
            band(Included(50000.0), Unbounded),
            json!({"warranty": {"years": 2}, "colour": "grey"}),
        ),
        (
            7,
            vec!["towbar", "ramp"],
            band(Excluded(20000.0), Included(120000.0)),
            json!({"warranty": {"years": 1}, "colour": "white"}),
        ),
    ];
    for (v, tags, km, attrs) in profiles {
        VehicleProfile::new()
            .set(VehicleProfile::vehicle_id, vid(v))
            .set(
                VehicleProfile::tags,
                tags.into_iter().map(String::from).collect::<Vec<String>>(),
            )
            .set(VehicleProfile::km_band, km)
            .set(VehicleProfile::attrs, Json(attrs))
            .create(db)
            .await
            .unwrap();
    }
    let rows: Vec<VehicleProfile> = VehicleProfile::query()
        .order(VehicleProfile::vehicle_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!({
            "vehicle": r.vehicle_id.into_inner(),
            "tags": r.tags,
            "band": [num(r.km_band.lower()), num(r.km_band.upper())],
            "inc": [
                matches!(r.km_band.lower(), Some(Bound::Included(_))),
                matches!(r.km_band.upper(), Some(Bound::Included(_))),
            ],
            "attrs": r.attrs.0,
        }))
        .collect::<Vec<_>>())
}

/// F11 array, custom range and jsonb operators over the profiles.
async fn f11(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    async fn pick(db: &Db, c: Cond<VehicleProfile>) -> Vec<i64> {
        let v: Vec<Id<Vehicle>> = VehicleProfile::filter(c)
            .order(VehicleProfile::vehicle_id)
            .select(VehicleProfile::vehicle_id)
            .all(db)
            .await
            .unwrap();
        ids(&v)
    }
    let tags = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
    json!({
        "has_both": pick(db, VehicleProfile::tags.contains(tags(&["charger", "city"]))).await,
        "has_any": pick(db, VehicleProfile::tags.overlaps(tags(&["towbar", "autopilot"]))).await,
        "has_cruise": pick(db, VehicleProfile::tags.any("cruise")).await,
        "at_45000": pick(db, VehicleProfile::km_band.contains_value(CustomRange::<Km>(45000.0))).await,
        "at_20000": pick(db, VehicleProfile::km_band.contains_value(CustomRange::<Km>(20000.0))).await,
        "overlap_70k_95k": pick(db, VehicleProfile::km_band.overlaps(band(Bound::Included(70000.0), Bound::Excluded(95000.0)))).await,
        "warranty_3": pick(db, VehicleProfile::attrs.contains(Json(json!({"warranty": {"years": 3}})))).await,
        "white": pick(db, VehicleProfile::attrs.text_at(&["colour"]).eq("white")).await,
    })
}

/// F12 final tallies.
async fn f12(db: &Db) -> Value {
    let by_status: Vec<(String, i64)> = Reservation::query()
        .group(Reservation::status)
        .select((Reservation::status, count()))
        .order(Reservation::status)
        .all(db)
        .await
        .unwrap();
    let pg = is_pg(db);
    json!({
        "reservations": by_status.iter().map(|r| json!([r.0, r.1])).collect::<Vec<_>>(),
        "windows": if pg { json!(VehicleWindows::query().count(db).await.unwrap()) } else { n_a() },
        "bookings": if pg { json!(Booking::query().count(db).await.unwrap()) } else { n_a() },
        "profiles": if pg { json!(VehicleProfile::query().count(db).await.unwrap()) } else { n_a() },
    })
}

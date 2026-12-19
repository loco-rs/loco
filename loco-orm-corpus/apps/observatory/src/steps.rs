//! Observatory steps O01..O13. Portable steps run on both dialects; the range, hstore, jsonb,
//! geometry and BRIN steps need PostgreSQL and print `{"n_a":"sqlite"}` on SQLite.

use std::future::Future;
use std::ops::Bound::{Excluded, Included, Unbounded};
use std::pin::Pin;

use chrono::Duration;
use loco_orm::expr::json_text;
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::Dialect;
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{json, Value};

use crate::schema::{Bucket, Sample, Station, StationTag};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("O01", |db| Box::pin(o01(db))),
    ("O02", |db| Box::pin(o02(db))),
    ("O03", |db| Box::pin(o03(db))),
    ("O04", |db| Box::pin(o04(db))),
    ("O05", |db| Box::pin(o05(db))),
    ("O06", |db| Box::pin(o06(db))),
    ("O07", |db| Box::pin(o07(db))),
    ("O08", |db| Box::pin(o08(db))),
    ("O09", |db| Box::pin(o09(db))),
    ("O10", |db| Box::pin(o10(db))),
    ("O11", |db| Box::pin(o11(db))),
    ("O12", |db| Box::pin(o12(db))),
    ("O13", |db| Box::pin(o13(db))),
];

pub fn now() -> Timestamp {
    "2026-06-01T12:00:00Z".parse().unwrap()
}

fn hours_ago(h: i64) -> Timestamp {
    now() - Duration::hours(h)
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn odec(d: Option<Decimal>, scale: u32) -> Value {
    d.map_or(Value::Null, |d| Value::String(dec(d, scale)))
}

fn is_pg(db: &Db) -> bool {
    db.dialect() == Dialect::Postgres
}

fn n_a() -> Value {
    json!({"n_a": "sqlite"})
}

fn sid(n: i64) -> Id<Station> {
    Id::new(n)
}

fn bound_ts(b: &std::ops::Bound<Timestamp>) -> Value {
    match b {
        Included(t) | Excluded(t) => json!(ts(*t)),
        Unbounded => Value::Null,
    }
}

fn bound_num(b: &std::ops::Bound<Infinitable<Decimal>>) -> String {
    match b {
        Included(Infinitable::Finite(d)) | Excluded(Infinitable::Finite(d)) => dec(*d, 0),
        Included(Infinitable::Infinity) | Excluded(Infinitable::Infinity) => "infinity".into(),
        Included(Infinitable::NegInfinity) | Excluded(Infinitable::NegInfinity) => {
            "-infinity".into()
        }
        Unbounded => String::new(),
    }
}

fn win_json(w: &Bucket) -> Value {
    match (
        w.span.lower(),
        w.span.upper(),
        w.band.lower(),
        w.band.upper(),
    ) {
        (Some(a), Some(b), Some(lo), Some(hi)) => json!({
            "id": w.id.into_inner(), "label": w.label,
            "from": bound_ts(a), "to": bound_ts(b),
            "band": [bound_num(lo), bound_num(hi)],
        }),
        _ => json!({"id": w.id.into_inner(), "label": w.label, "empty": true}),
    }
}

fn ids<T>(v: &[Id<T>]) -> Vec<i64> {
    v.iter().map(|i| i.into_inner()).collect()
}

/// O01 bulk insert: 24 hourly pH samples for the spare station, then aggregates over them.
async fn o01(db: &Db) -> Value {
    let rows: Vec<_> = (0..24)
        .map(|n| {
            Sample::new()
                .set(Sample::station_id, sid(4))
                .set(Sample::metric, "ph")
                .set(Sample::value, Decimal::new(7_000 + n * 11, 3))
                .set(Sample::taken_at, hours_ago(n))
                .set(Sample::meta, Some(Json(json!({"q": 1 + n % 3, "seq": n}))))
        })
        .collect();
    Sample::insert_all(rows).run(db).await.unwrap();
    let (n, s, lo, hi): (i64, Option<Decimal>, Option<Decimal>, Option<Decimal>) =
        Sample::filter(Sample::station_id.eq(sid(4)))
            .select((
                count(),
                sum(Sample::value),
                min(Sample::value),
                max(Sample::value),
            ))
            .one(db)
            .await
            .unwrap();
    json!({"rows": n, "sum": odec(s, 3), "min": odec(lo, 3), "max": odec(hi, 3)})
}

/// O02 lag window: the change between consecutive samples of station 1.
async fn o02(db: &Db) -> Value {
    let w = Window::new().order(Sample::taken_at);
    let rows: Vec<(Timestamp, Decimal, Option<Decimal>)> =
        Sample::filter(Sample::station_id.eq(sid(1)) & Sample::metric.eq("pm25"))
            .select((Sample::taken_at, Sample::value, lag(Sample::value).over(w)))
            .order(Sample::taken_at)
            .limit(6)
            .all(db)
            .await
            .unwrap();
    Value::Array(
        rows.iter()
            .map(|(at, v, prev)| json!({"at": ts(*at), "value": dec(*v, 3), "delta": odec(prev.map(|p| *v - p), 3)}))
            .collect(),
    )
}

/// O03 PG: eight six-hour windows for station 1, each with a reading band whose last band runs to
/// infinity, and one empty window.
async fn o03(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let fin = |n: i64| Infinitable::Finite(Decimal::new(n, 0));
    let bands = [
        PgRange::new(Included(fin(0)), Excluded(fin(12))),
        PgRange::new(Included(fin(12)), Excluded(fin(35))),
        PgRange::new(Included(fin(35)), Excluded(Infinitable::Infinity)),
    ];
    for i in 0..8i64 {
        Bucket::new()
            .set(Bucket::station_id, sid(1))
            .set(Bucket::label, format!("w{i}"))
            .set(
                Bucket::span,
                PgRange::new(
                    Included(hours_ago(48 - 6 * i)),
                    Excluded(hours_ago(42 - 6 * i)),
                ),
            )
            .set(Bucket::band, bands[(i % 3) as usize].clone())
            .create(db)
            .await
            .unwrap();
    }
    Bucket::new()
        .set(Bucket::station_id, sid(1))
        .set(Bucket::label, "void")
        .set(Bucket::span, PgRange::Empty)
        .set(Bucket::band, PgRange::Empty)
        .create(db)
        .await
        .unwrap();
    let all: Vec<Bucket> = Bucket::query().order(Bucket::id).all(db).await.unwrap();
    Value::Array(all.iter().map(win_json).collect())
}

/// O04 PG: count and sum the samples inside each window, store them on the window.
async fn o04(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let wins: Vec<Bucket> = Bucket::filter(Bucket::label.ne("void"))
        .order(Bucket::id)
        .all(db)
        .await
        .unwrap();
    let mut out = vec![];
    for w in wins {
        let (Some(Included(lo)), Some(Excluded(hi))) = (w.span.lower(), w.span.upper()) else {
            continue;
        };
        let (n, total): (i64, Option<Decimal>) = Sample::filter(
            Sample::station_id.eq(w.station_id)
                & Sample::taken_at.ge(*lo)
                & Sample::taken_at.lt(*hi),
        )
        .select((count(), sum(Sample::value)))
        .one(db)
        .await
        .unwrap();
        let w = w
            .change()
            .set(Bucket::n, Some(n as i32))
            .set(Bucket::total, total)
            .update(db)
            .await
            .unwrap();
        out.push(json!({"label": w.label, "n": w.n, "total": odec(w.total, 3)}));
    }
    Value::Array(out)
}

/// O05 PG: window aggregates over the range column: running total, previous count and rank,
/// partitioned by station and ordered by the lower bound of the span.
async fn o05(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let by_start = Window::new()
        .partition_by(Bucket::station_id)
        .order(Bucket::span.lower_bound());
    let by_size = Window::new().order(Bucket::total.desc());
    let rows: Vec<(String, Option<i32>, Option<i64>, Option<i32>, i64)> =
        Bucket::filter(Bucket::n.is_not_null())
            .select((
                Bucket::label,
                Bucket::n,
                sum(Bucket::n).over(by_start.clone()),
                lag(Bucket::n).over(by_start),
                rank().over(by_size),
            ))
            .order(Bucket::span.lower_bound())
            .all(db)
            .await
            .unwrap();
    Value::Array(
        rows.iter()
            .map(|(l, n, run, prev, rk)| json!({"label": l, "n": n, "running": run, "prev": prev, "rank": rk}))
            .collect(),
    )
}

/// O06 PG: range operators on the time span.
async fn o06(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let span = |a: i64, b: i64| PgRange::new(Included(hours_ago(a)), Excluded(hours_ago(b)));
    let pick = |c: Cond<Bucket>| async move {
        let v: Vec<Id<Bucket>> = Bucket::filter(c)
            .order(Bucket::id)
            .select(Bucket::id)
            .all(db)
            .await
            .unwrap();
        ids(&v)
    };
    json!({
        "at_17h": pick(Bucket::span.contains_value(hours_ago(17))).await,
        "overlap_20_10": pick(Bucket::span.overlaps(span(20, 10))).await,
        "touch_36_30": pick(Bucket::span.adjacent_to(span(36, 30))).await,
        "inside_30_0": pick(Bucket::span.contained_by(span(30, 0))).await,
        "left_of_30": pick(Bucket::span.strictly_left_of(span(30, 0))).await,
        "empty": pick(Bucket::span.is_empty()).await,
    })
}

/// O07 PG: reading bands, including the one that runs to infinity.
async fn o07(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    // `Infinitable<Decimal>` is a range bound but not a column type, so `contains_value` is out of
    // reach: a point is asked as the closed range `[n,n]` (GAPS-PP: pg-range-infinitable-value).
    let at = |n: i64| {
        let p = Infinitable::Finite(Decimal::new(n, 0));
        PgRange::new(Included(p.clone()), Included(p))
    };
    let pick = |c: Cond<Bucket>| async move {
        let v: Vec<Id<Bucket>> = Bucket::filter(c)
            .order(Bucket::id)
            .select(Bucket::id)
            .all(db)
            .await
            .unwrap();
        ids(&v)
    };
    json!({
        "has_5": pick(Bucket::band.contains(at(5))).await,
        "has_12": pick(Bucket::band.contains(at(12))).await,
        "has_40": pick(Bucket::band.contains(at(40))).await,
        "has_huge": pick(Bucket::band.contains(at(1_000_000_000))).await,
    })
}

/// O08 PG: station tags (hstore, jsonb, point) written and read back.
async fn o08(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let rows = [
        (
            1,
            Hstore::new().with("zone", "north").with("indoor", "no"),
            json!({"tier": "gold", "mast": 40}),
            Point::new(1.0, 2.0),
        ),
        (
            2,
            Hstore::new().with("zone", "north").with_null("note"),
            json!({"tier": "silver", "mast": 25}),
            Point::new(4.0, 6.0),
        ),
        (
            3,
            Hstore::new().with("zone", "south").with("indoor", "yes"),
            json!({"tier": "gold", "mast": 12}),
            Point::new(9.0, 1.0),
        ),
    ];
    for (id, labels, attrs, loc) in rows {
        StationTag::new()
            .set(StationTag::station_id, sid(id))
            .set(StationTag::labels, labels)
            .set(StationTag::attrs, Json(attrs))
            .set(StationTag::loc, loc)
            .create(db)
            .await
            .unwrap();
    }
    let all: Vec<StationTag> = StationTag::query()
        .order(StationTag::station_id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        all.iter()
            .map(|t| {
                let labels: serde_json::Map<String, Value> = t
                    .labels
                    .0
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone().map_or(Value::Null, Value::String)))
                    .collect();
                json!({"station": t.station_id.into_inner(), "labels": labels, "attrs": t.attrs.0, "loc": [t.loc.x, t.loc.y]})
            })
            .collect(),
    )
}

/// O09 PG: hstore operators, then an edit that merges one key and drops another.
async fn o09(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let pick = |c: Cond<StationTag>| async move {
        let v: Vec<Id<Station>> = StationTag::filter(c)
            .order(StationTag::station_id)
            .select(StationTag::station_id)
            .all(db)
            .await
            .unwrap();
        ids(&v)
    };
    let has_indoor = pick(StationTag::labels.has_key("indoor")).await;
    let north = pick(StationTag::labels.value("zone").eq("north")).await;
    let holds = pick(StationTag::labels.contains(Hstore::new().with("zone", "north"))).await;
    let any = pick(StationTag::labels.has_any_key(&["note", "missing"])).await;
    let all = pick(StationTag::labels.has_all_keys(&["zone", "indoor"])).await;
    let t = StationTag::find(sid(2), db).await.unwrap();
    let edited = t
        .labels
        .clone()
        .merge(
            Hstore::new()
                .with("zone", "ridge")
                .with("checked", "2026-06-01"),
        )
        .without("note");
    let t = t
        .change()
        .set(StationTag::labels, edited)
        .update(db)
        .await
        .unwrap();
    let stored = StationTag::find(sid(2), db).await.unwrap();
    assert_eq!(t.labels, stored.labels);
    let labels: serde_json::Map<String, Value> = stored
        .labels
        .0
        .iter()
        .map(|(k, v)| (k.clone(), v.clone().map_or(Value::Null, Value::String)))
        .collect();
    json!({"has_indoor": has_indoor, "north": north, "contains_north": holds, "any_key": any, "all_keys": all, "edited": labels})
}

/// O10 PG: jsonb containment and a path read.
async fn o10(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let pick = |c: Cond<StationTag>| async move {
        let v: Vec<Id<Station>> = StationTag::filter(c)
            .order(StationTag::station_id)
            .select(StationTag::station_id)
            .all(db)
            .await
            .unwrap();
        ids(&v)
    };
    let gold = pick(StationTag::attrs.contains(Json(json!({"tier": "gold"})))).await;
    let silver_tall =
        pick(StationTag::attrs.contains(Json(json!({"tier": "silver", "mast": 25})))).await;
    let tiers: Vec<(Id<Station>, Option<String>)> = StationTag::query()
        .select((StationTag::station_id, json_text(StationTag::attrs, "tier")))
        .order(StationTag::station_id)
        .all(db)
        .await
        .unwrap();
    json!({"gold": gold, "silver_tall": silver_tall, "tiers": tiers.iter().map(|(i, t)| json!([i.into_inner(), t])).collect::<Vec<_>>()})
}

/// O11 PG: geometry: nearest stations to a point and the stations inside a box.
async fn o11(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let nearest: Vec<Id<Station>> = StationTag::query()
        .order((
            StationTag::loc.distance(Point::new(5.0, 5.0)),
            StationTag::station_id,
        ))
        .limit(2)
        .select(StationTag::station_id)
        .all(db)
        .await
        .unwrap();
    let viewport = Box2D {
        upper_right: Point::new(5.0, 7.0),
        lower_left: Point::new(0.0, 0.0),
    };
    let inside: Vec<Id<Station>> = StationTag::filter(StationTag::loc.lies_in(viewport))
        .order(StationTag::station_id)
        .select(StationTag::station_id)
        .all(db)
        .await
        .unwrap();
    json!({"nearest2": ids(&nearest), "in_box": ids(&inside)})
}

/// O12 PG: the BRIN index on `taken_at` and a time-range scan it serves.
async fn o12(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let idx = db.schema().indexes("samples").await.unwrap();
    let brin = idx
        .iter()
        .find(|i| i.columns == ["taken_at"])
        .map(|i| i.using.clone());
    let rows: Vec<(Id<Station>, i64, Option<Decimal>)> =
        Sample::filter(Sample::taken_at.ge(hours_ago(30)) & Sample::taken_at.lt(hours_ago(6)))
            .group(Sample::station_id)
            .select((Sample::station_id, count(), sum(Sample::value)))
            .order(Sample::station_id)
            .all(db)
            .await
            .unwrap();
    json!({
        "index": brin,
        "scan": rows.iter().map(|(s, n, v)| json!({"station": s.into_inner(), "n": n, "sum": odec(*v, 3)})).collect::<Vec<_>>(),
    })
}

/// O13 final tallies.
async fn o13(db: &Db) -> Value {
    let by_kind: Vec<(String, i64)> = Station::query()
        .group(Station::kind)
        .select((Station::kind, count()))
        .order(Station::kind)
        .all(db)
        .await
        .unwrap();
    json!({
        "stations": by_kind.iter().map(|k| json!([k.0, k.1])).collect::<Vec<_>>(),
        "samples": Sample::query().count(db).await.unwrap(),
        "windows": if is_pg(db) { json!(Bucket::query().count(db).await.unwrap()) } else { n_a() },
        "tags": if is_pg(db) { json!(StationTag::query().count(db).await.unwrap()) } else { n_a() },
    })
}

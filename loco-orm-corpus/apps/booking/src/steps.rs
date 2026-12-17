//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use chrono_tz::Tz;
use loco_orm::prelude::*;
use loco_orm::{Error, InTransaction, Primary};
use serde_json::{json, Value};

use crate::r#gen::{d, hm, local_of, slots, t10, t2, tz, GRID, NOW};
use crate::schema::{
    Booking, BookingSlot, Closure, Customer, Location, Resource, Series, Service, WaitlistEntry,
    WeeklyHour,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("B01", |db| Box::pin(b01(db))),
    ("B02", |db| Box::pin(b02(db))),
    ("B03", |db| Box::pin(b03(db))),
    ("B04", |db| Box::pin(b04(db))),
    ("B05", |db| Box::pin(b05(db))),
    ("B06", |db| Box::pin(b06(db))),
    ("B07", |db| Box::pin(b07(db))),
    ("B08", |db| Box::pin(b08(db))),
    ("B09", |db| Box::pin(b09(db))),
    ("B10", |db| Box::pin(b10(db))),
    ("B11", |db| Box::pin(b11(db))),
    ("B12", |db| Box::pin(b12(db))),
    ("B13", |db| Box::pin(b13(db))),
    ("B14", |db| Box::pin(b14(db))),
    ("B15", |db| Box::pin(b15(db))),
    ("B16", |db| Box::pin(b16(db))),
    ("B17", |db| Box::pin(b17(db))),
    ("B18", |db| Box::pin(b18(db))),
    ("B19", |db| Box::pin(b19(db))),
    ("B20", |db| Box::pin(b20(db))),
    ("B21", |db| Box::pin(b21(db))),
    ("B22", |db| Box::pin(b22(db))),
    ("B23", |db| Box::pin(b23(db))),
    ("B24", |db| Box::pin(b24(db))),
    ("B25", |db| Box::pin(b25(db))),
    ("B26", |db| Box::pin(b26(db))),
    ("B27", |db| Box::pin(b27(db))),
    ("B28", |db| Box::pin(b28(db))),
    ("B29", |db| Box::pin(b29(db))),
    ("B30", |db| Box::pin(b30(db))),
    ("B31", |db| Box::pin(b31(db))),
    ("B32", |db| Box::pin(b32(db))),
    ("B33", |db| Box::pin(b33(db))),
    ("B34", |db| Box::pin(b34(db))),
    ("B35", |db| Box::pin(b35(db))),
    ("B36", |db| Box::pin(b36(db))),
    ("B37", |db| Box::pin(b37(db))),
    ("B38", |db| Box::pin(b38(db))),
    ("B39", |db| Box::pin(b39(db))),
    ("B40", |db| Box::pin(b40(db))),
    ("B41", |db| Box::pin(b41(db))),
    ("B42", |db| Box::pin(b42(db))),
    ("B43", |db| Box::pin(b43(db))),
    ("B44", |db| Box::pin(b44(db))),
    ("B45", |db| Box::pin(b45(db))),
];

// ------------------------------------------------------------------------------------------
// helpers
// ------------------------------------------------------------------------------------------

const LIVE: [&str; 4] = ["held", "confirmed", "completed", "no_show"];

fn live_statuses() -> Vec<String> {
    LIVE.iter().map(|s| s.to_string()).collect()
}

fn secs(t: Timestamp) -> i64 {
    t.timestamp()
}

fn out_ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S.000000Z").to_string()
}

fn money(mut p: Decimal) -> String {
    p.rescale(2);
    p.to_string()
}

async fn location(db: &Db, name: &str) -> Location {
    Location::filter(Location::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn resource(db: &Db, name: &str) -> (Resource, Tz) {
    let r = Resource::filter(Resource::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let l = Location::find(r.location_id, db).await.unwrap();
    let z = tz(&l.time_zone);
    (r, z)
}

async fn service(db: &Db, location_id: i64, name: &str) -> Service {
    Service::filter(Service::location_id.eq(location_id) & Service::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn customer(db: &Db, email: &str) -> Customer {
    Customer::filter(Customer::email.eq(email))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

fn is_stale(b: &Booking) -> bool {
    b.status == "held" && b.hold_expires_at.map(secs).unwrap_or(0) <= NOW
}

fn shape(b: &Booking, zone: Tz) -> Value {
    json!({
        "external_calendar_id": b.external_calendar_id,
        "status": b.status,
        "starts_at": out_ts(b.starts_at),
        "ends_at": out_ts(b.ends_at),
        "local_date": b.local_date.to_string(),
        "local_start": t10(zone, secs(b.starts_at)),
    })
}

/// Opening intervals (instants) of a resource on a local date, ordered.
async fn intervals<E: Executor>(
    db: &E,
    resource_id: i64,
    zone: Tz,
    date: NaiveDate,
) -> Vec<(i64, i64)> {
    try_intervals(db, resource_id, zone, date).await.unwrap()
}

async fn try_intervals<E: Executor>(
    db: &E,
    resource_id: i64,
    zone: Tz,
    date: NaiveDate,
) -> Result<Vec<(i64, i64)>, Error> {
    let wd = date.weekday().number_from_monday() as i16;
    let rows =
        WeeklyHour::filter(WeeklyHour::resource_id.eq(resource_id) & WeeklyHour::weekday.eq(wd))
            .order(WeeklyHour::opens_at)
            .all(db)
            .await?;
    Ok(rows
        .iter()
        .map(|h| (t2(zone, date, h.opens_at), t2(zone, date, h.closes_at)))
        .collect())
}

async fn closed<E: Executor>(db: &E, res: &Resource, date: NaiveDate) -> bool {
    try_closed(db, res, date).await.unwrap()
}

async fn try_closed<E: Executor>(db: &E, res: &Resource, date: NaiveDate) -> Result<bool, Error> {
    Closure::filter(
        Closure::location_id.eq(res.location_id)
            & Closure::local_date.eq(date)
            & (Closure::resource_id.is_null() | Closure::resource_id.eq(*res.id.get())),
    )
    .exists(db)
    .await
}

/// Occupancy intervals [start, end + buffer) of bookings that block (T7) near `[lo, hi)`.
async fn blocking(db: &Db, resource_id: i64, lo: i64, hi: i64) -> Vec<(i64, i64)> {
    let svc: HashMap<i64, i32> = Service::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|s| (*s.id.get(), s.buffer_minutes))
        .collect();
    let lo_ts = chrono::DateTime::from_timestamp(lo - 86_400, 0).unwrap();
    let hi_ts = chrono::DateTime::from_timestamp(hi, 0).unwrap();
    let rows = Booking::filter(
        Booking::resource_id.eq(resource_id)
            & Booking::starts_at.ge(lo_ts)
            & Booking::starts_at.lt(hi_ts),
    )
    .all(db)
    .await
    .unwrap();
    rows.iter()
        .filter(|b| {
            matches!(b.status.as_str(), "confirmed" | "completed" | "no_show")
                || (b.status == "held" && !is_stale(b))
        })
        .map(|b| {
            (
                secs(b.starts_at),
                secs(b.ends_at) + i64::from(svc[&b.service_id]) * 60,
            )
        })
        .collect()
}

/// T8 availability: (minutes_open, starts) for one date; `only` restricts opening intervals.
async fn availability(
    db: &Db,
    res: &Resource,
    zone: Tz,
    svc: &Service,
    date: NaiveDate,
    only: Option<NaiveTime>,
) -> (i64, Vec<String>) {
    let wd = date.weekday().number_from_monday() as i16;
    let rows =
        WeeklyHour::filter(WeeklyHour::resource_id.eq(*res.id.get()) & WeeklyHour::weekday.eq(wd))
            .order(WeeklyHour::opens_at)
            .all(db)
            .await
            .unwrap();
    let ivs: Vec<(i64, i64)> = rows
        .iter()
        .filter(|h| only.is_none_or(|c| h.closes_at == c))
        .map(|h| (t2(zone, date, h.opens_at), t2(zone, date, h.closes_at)))
        .collect();
    let open_min: i64 = ivs.iter().map(|(a, b)| (b - a) / 60).sum();
    if ivs.is_empty() || closed(db, res, date).await {
        return (open_min, vec![]);
    }
    let lo = ivs.iter().map(|i| i.0).min().unwrap();
    let hi = ivs.iter().map(|i| i.1).max().unwrap();
    let busy = blocking(db, *res.id.get(), lo, hi).await;
    let need = i64::from(svc.duration_minutes + svc.buffer_minutes) * 60;
    let mut out = Vec::new();
    for (a, b) in &ivs {
        let mut t = *a;
        while t + need <= *b {
            if t >= NOW && !busy.iter().any(|(s, e)| *s < t + need && t < *e) {
                out.push(t10(zone, t));
            }
            t += GRID;
        }
    }
    (open_min, out)
}

fn offset_fmt(secs: i64) -> String {
    crate::r#gen::fmt_off(secs)
}

// ------------------------------------------------------------------------------------------
// reads
// ------------------------------------------------------------------------------------------

async fn b01(db: &Db) -> Value {
    let locs = Location::query()
        .order(Location::name)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        locs.iter()
            .map(|l| {
                let z = tz(&l.time_zone);
                json!({"name": l.name, "time_zone": l.time_zone, "offset": offset_fmt(crate::r#gen::off(z, NOW))})
            })
            .collect(),
    )
}

async fn b02(db: &Db) -> Value {
    let (r, z) = resource(db, "NY Chair 1").await;
    let s = service(db, r.location_id, "Haircut 45").await;
    let (_, starts) = availability(db, &r, z, &s, d(2026, 3, 9), None).await;
    json!(starts)
}

async fn gap_shape(db: &Db, date: NaiveDate) -> Value {
    let (r, z) = resource(db, "NY Night Desk").await;
    let s = service(db, r.location_id, "Consult 60").await;
    let (m, starts) = availability(db, &r, z, &s, date, None).await;
    json!({"minutes_open": m, "starts": starts})
}

async fn b03(db: &Db) -> Value {
    gap_shape(db, d(2026, 3, 8)).await
}

async fn b04(db: &Db) -> Value {
    gap_shape(db, d(2026, 11, 1)).await
}

async fn b05(db: &Db) -> Value {
    let (r, z) = resource(db, "Lord Howe Studio").await;
    let s = service(db, r.location_id, "Consult 60").await;
    let mut out = Vec::new();
    for date in [d(2026, 4, 5), d(2026, 10, 4)] {
        let (m, starts) = availability(db, &r, z, &s, date, Some(hm(6, 0))).await;
        out.push(json!({"date": date.to_string(), "minutes_open": m, "starts": starts}));
    }
    Value::Array(out)
}

async fn b06(_db: &Db) -> Value {
    let cases = [
        ("America/New_York", d(2026, 3, 8), hm(2, 30)),
        ("America/New_York", d(2026, 11, 1), hm(1, 30)),
        ("Europe/London", d(2026, 3, 29), hm(1, 30)),
        ("Europe/London", d(2026, 10, 25), hm(1, 30)),
        ("Australia/Lord_Howe", d(2026, 10, 4), hm(2, 15)),
        ("Australia/Lord_Howe", d(2026, 4, 5), hm(1, 45)),
        ("Pacific/Chatham", d(2026, 9, 27), hm(3, 0)),
        ("Pacific/Chatham", d(2026, 4, 5), hm(3, 0)),
        ("Asia/Kolkata", d(2026, 3, 9), hm(9, 30)),
        ("America/Sao_Paulo", d(2026, 11, 1), hm(0, 0)),
    ];
    Value::Array(
        cases
            .iter()
            .map(|(zn, date, time)| {
                let z = tz(zn);
                let t = t2(z, *date, *time);
                json!({"instant": crate::r#gen::out_ts(t), "local": t10(z, t)})
            })
            .collect(),
    )
}

async fn location_resource_ids(db: &Db, loc_id: i64) -> Vec<i64> {
    Resource::filter(Resource::location_id.eq(loc_id))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect()
}

fn ids(rows: &[Booking]) -> Vec<i64> {
    rows.iter().map(|b| *b.id.get()).collect()
}

async fn b07(db: &Db) -> Value {
    let ny = location(db, "New York").await;
    let z = tz(&ny.time_zone);
    let rids = location_resource_ids(db, *ny.id.get()).await;
    let by_col = Booking::filter(
        Booking::resource_id.in_list(rids.clone()) & Booking::local_date.eq(d(2026, 3, 8)),
    )
    .order(Booking::starts_at)
    .order(Booking::id)
    .all(db)
    .await
    .unwrap();
    let lo = chrono::DateTime::from_timestamp(t2(z, d(2026, 3, 8), hm(0, 0)), 0).unwrap();
    let hi = chrono::DateTime::from_timestamp(t2(z, d(2026, 3, 9), hm(0, 0)), 0).unwrap();
    let by_rng = Booking::filter(
        Booking::resource_id.in_list(rids) & Booking::starts_at.ge(lo) & Booking::starts_at.lt(hi),
    )
    .order(Booking::starts_at)
    .order(Booking::id)
    .all(db)
    .await
    .unwrap();
    let (a, b) = (ids(&by_col), ids(&by_rng));
    json!({"by_column": a, "by_range": b, "equal": a == b})
}

async fn b08(db: &Db) -> Value {
    let (r, z) = resource(db, "NY Chair 1").await;
    let mut out = serde_json::Map::new();
    for (key, from) in [("a", hm(10, 30)), ("b", hm(10, 45))] {
        let a = t2(z, d(2026, 3, 9), from);
        let b = t2(z, d(2026, 3, 9), hm(11, 30));
        let a_ts = chrono::DateTime::from_timestamp(a, 0).unwrap();
        let b_ts = chrono::DateTime::from_timestamp(b, 0).unwrap();
        let rows = Booking::filter(
            Booking::resource_id.eq(*r.id.get())
                & Booking::starts_at.lt(b_ts)
                & Booking::ends_at.gt(a_ts)
                & Booking::status.in_list(live_statuses()),
        )
        .order(Booking::starts_at)
        .order(Booking::id)
        .all(db)
        .await
        .unwrap();
        let v: Vec<Value> = rows
            .iter()
            .filter(|b| !is_stale(b))
            .map(|b| shape(b, z))
            .collect();
        out.insert(key.into(), Value::Array(v));
    }
    Value::Object(out)
}

async fn b09(db: &Db) -> Value {
    let alice = customer(db, "alice@example.com").await;
    let z = tz(alice.time_zone.as_deref().unwrap());
    let now = chrono::DateTime::from_timestamp(NOW, 0).unwrap();
    let rows = Booking::filter(
        Booking::customer_id.eq(*alice.id.get())
            & Booking::starts_at.ge(now)
            & Booking::status.in_list(vec!["held".to_string(), "confirmed".to_string()]),
    )
    .order(Booking::starts_at)
    .order(Booking::id)
    .all(db)
    .await
    .unwrap();
    let res: HashMap<i64, String> = Resource::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (*r.id.get(), r.name))
        .collect();
    Value::Array(
        rows.iter()
            .map(|b| {
                json!({
                    "external_calendar_id": b.external_calendar_id,
                    "resource": res[&b.resource_id],
                    "starts_display": t10(z, secs(b.starts_at)),
                })
            })
            .collect(),
    )
}

async fn b10(db: &Db) -> Value {
    let mut out = Vec::new();
    for name in ["London Night", "London Room A"] {
        let (r, z) = resource(db, name).await;
        let mut ivs = Vec::new();
        for i in 0..7 {
            let date = d(2026, 3, 23) + Duration::days(i);
            ivs.extend(intervals(db, *r.id.get(), z, date).await);
        }
        let open: i64 = ivs.iter().map(|(a, b)| (b - a) / 60).sum();
        let lo = t2(z, d(2026, 3, 23), hm(0, 0));
        let hi = t2(z, d(2026, 3, 30), hm(0, 0));
        let lo_ts = chrono::DateTime::from_timestamp(lo - 86_400, 0).unwrap();
        let hi_ts = chrono::DateTime::from_timestamp(hi, 0).unwrap();
        let rows = Booking::filter(
            Booking::resource_id.eq(*r.id.get())
                & Booking::starts_at.ge(lo_ts)
                & Booking::starts_at.lt(hi_ts)
                & Booking::status.in_list(live_statuses()),
        )
        .all(db)
        .await
        .unwrap();
        let mut booked = 0i64;
        for b in &rows {
            let (s, e) = (secs(b.starts_at), secs(b.ends_at));
            for (a, c) in &ivs {
                let ov = e.min(*c) - s.max(*a);
                if ov > 0 {
                    booked += ov / 60;
                }
            }
        }
        out.push(json!({"resource": r.name, "open_minutes": open, "booked_minutes": booked}));
    }
    Value::Array(out)
}

async fn b11(db: &Db) -> Value {
    let lh = location(db, "Lord Howe").await;
    let rids = location_resource_ids(db, *lh.id.get()).await;
    let rows = Booking::filter(
        Booking::resource_id.in_list(rids)
            & Booking::local_date.ge(d(2026, 4, 1))
            & Booking::local_date.le(d(2026, 4, 7))
            & Booking::status.in_list(live_statuses()),
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        (0..7)
            .map(|i| {
                let date = d(2026, 4, 1) + Duration::days(i);
                json!({"date": date.to_string(), "count": rows.iter().filter(|b| b.local_date == date).count()})
            })
            .collect(),
    )
}

async fn zones_by_resource(db: &Db) -> HashMap<i64, Tz> {
    let locs: HashMap<i64, Tz> = Location::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|l| (*l.id.get(), tz(&l.time_zone)))
        .collect();
    Resource::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (*r.id.get(), locs[&r.location_id]))
        .collect()
}

async fn b12(db: &Db) -> Value {
    let rows = Booking::filter(Booking::local_date.eq(d(2028, 2, 29)))
        .order(Booking::starts_at)
        .order(Booking::id)
        .all(db)
        .await
        .unwrap();
    let zs = zones_by_resource(db).await;
    Value::Array(rows.iter().map(|b| shape(b, zs[&b.resource_id])).collect())
}

/// T11 occurrence dates.
fn expand(s: &Series) -> Vec<NaiveDate> {
    let iv = i64::from(s.interval);
    let mut out = Vec::new();
    match s.freq.as_str() {
        "daily" => {
            let mut dt = s.starts_on;
            while dt <= s.until_on {
                out.push(dt);
                dt += Duration::days(iv);
            }
        }
        "weekly" => {
            let wd = i64::from(s.weekday.unwrap());
            let cur = i64::from(s.starts_on.weekday().number_from_monday());
            let mut dt = s.starts_on + Duration::days((wd - cur).rem_euclid(7));
            while dt <= s.until_on {
                out.push(dt);
                dt += Duration::days(7 * iv);
            }
        }
        _ => {
            let dom = s.day_of_month.unwrap() as u32;
            let (mut y, mut m) = (s.starts_on.year(), s.starts_on.month());
            loop {
                if let Some(dt) = NaiveDate::from_ymd_opt(y, m, dom) {
                    if dt > s.until_on {
                        break;
                    }
                    if dt >= s.starts_on {
                        out.push(dt);
                    }
                } else if NaiveDate::from_ymd_opt(y, m, 1).unwrap() > s.until_on {
                    break;
                }
                let idx = y * 12 + (m as i32 - 1) + iv as i32;
                y = idx.div_euclid(12);
                m = (idx.rem_euclid(12) + 1) as u32;
            }
        }
    }
    out
}

async fn series_by_label(db: &Db, label: &str) -> Series {
    Series::filter(Series::label.eq(label))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn b13(db: &Db) -> Value {
    let s = series_by_label(db, "anchor-weekly-ny").await;
    let zs = zones_by_resource(db).await;
    let z = zs[&s.resource_id];
    let booked: HashSet<i64> =
        Booking::filter(Booking::series_id.eq(*s.id.get()) & Booking::status.ne("cancelled"))
            .all(db)
            .await
            .unwrap()
            .iter()
            .map(|b| secs(b.starts_at))
            .collect();
    Value::Array(
        expand(&s)
            .iter()
            .map(|date| {
                let t = t2(z, *date, s.local_start_time);
                json!({"local": t10(z, t), "instant": crate::r#gen::out_ts(t), "booked": booked.contains(&t)})
            })
            .collect(),
    )
}

async fn b14(db: &Db) -> Value {
    let s = series_by_label(db, "anchor-monthly-31").await;
    json!(expand(&s).iter().map(|x| x.to_string()).collect::<Vec<_>>())
}

async fn b15(db: &Db) -> Value {
    let (k, kz) = resource(db, "Kolkata Clinic").await;
    let ks = service(db, k.location_id, "Consult 60").await;
    let (_, kol) = availability(db, &k, kz, &ks, d(2026, 3, 14), None).await;
    let (sp, sz) = resource(db, "Sao Paulo Sala").await;
    let ss = service(db, sp.location_id, "Consult 60").await;
    let (_, sao) = availability(db, &sp, sz, &ss, d(2026, 3, 9), None).await;
    let n = Closure::filter(
        Closure::location_id.eq(sp.location_id) & Closure::local_date.eq(d(2026, 3, 9)),
    )
    .count(db)
    .await
    .unwrap();
    json!({"kolkata": kol, "sao_paulo": sao, "sao_paulo_closures": n})
}

async fn b16(db: &Db) -> Value {
    let (r, _) = resource(db, "NY Chair 1").await;
    let rows = WaitlistEntry::filter(
        WaitlistEntry::resource_id.eq(*r.id.get()) & WaitlistEntry::local_date.eq(d(2026, 3, 9)),
    )
    .order(WaitlistEntry::position)
    .all(db)
    .await
    .unwrap();
    let mut out = Vec::new();
    for w in rows {
        let c = Customer::find(w.customer_id, db).await.unwrap();
        out.push(json!({
            "position": w.position,
            "email": c.email,
            "earliest": w.earliest.format("%H:%M:%S").to_string(),
            "latest": w.latest.format("%H:%M:%S").to_string(),
        }));
    }
    Value::Array(out)
}

async fn b17(db: &Db) -> Value {
    let rows = Booking::filter(
        Booking::status.in_list(vec!["completed".to_string(), "no_show".to_string()]),
    )
    .all(db)
    .await
    .unwrap();
    let mut agg: HashMap<i64, (i64, i64)> = HashMap::new();
    for b in &rows {
        let e = agg.entry(b.customer_id).or_default();
        e.0 += 1;
        if b.status == "no_show" {
            e.1 += 1;
        }
    }
    let emails: HashMap<i64, String> = Customer::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|c| (*c.id.get(), c.email))
        .collect();
    let mut v: Vec<(i64, String, i64, i64)> = agg
        .into_iter()
        .filter(|(_, (t, _))| *t >= 5)
        .map(|(c, (t, n))| (100 * n / t, emails[&c].clone(), t, n))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Value::Array(
        v.into_iter().take(20).map(|(pct, email, total, no)| json!({"email": email, "total": total, "no_shows": no, "pct": pct})).collect(),
    )
}

async fn b18(db: &Db) -> Value {
    let ny = location(db, "New York").await;
    let z = tz(&ny.time_zone);
    let rids = location_resource_ids(db, *ny.id.get()).await;
    let rows = Booking::filter(
        Booking::resource_id.in_list(rids)
            & Booking::local_date.ge(d(2025, 1, 1))
            & Booking::local_date.le(d(2025, 12, 31))
            & Booking::status.in_list(live_statuses()),
    )
    .all(db)
    .await
    .unwrap();
    let mut hours = [0u64; 24];
    for b in &rows {
        hours[chrono::Timelike::hour(&local_of(z, secs(b.starts_at))) as usize] += 1;
    }
    Value::Array(
        hours
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .map(|(h, c)| json!({"hour": h, "count": c}))
            .collect(),
    )
}

async fn b19(db: &Db) -> Value {
    let rows = Booking::filter(
        Booking::status.eq("completed")
            & Booking::local_date.ge(d(2026, 1, 1))
            & Booking::local_date.le(d(2026, 3, 31)),
    )
    .all(db)
    .await
    .unwrap();
    let locs: HashMap<i64, String> = Location::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|l| (*l.id.get(), l.name))
        .collect();
    let res: HashMap<i64, i64> = Resource::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (*r.id.get(), r.location_id))
        .collect();
    let svc: HashMap<i64, String> = Service::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|s| (*s.id.get(), s.name))
        .collect();
    let mut agg: HashMap<(String, String, i64), (i64, Decimal)> = HashMap::new();
    for b in &rows {
        let e = agg
            .entry((
                locs[&res[&b.resource_id]].clone(),
                svc[&b.service_id].clone(),
                b.service_id,
            ))
            .or_insert((0, Decimal::ZERO));
        e.0 += 1;
        e.1 += b.price;
    }
    let mut v: Vec<_> = agg.into_iter().collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(
        v.into_iter()
            .map(|((l, s, _), (n, sum))| json!({"location": l, "service": s, "bookings": n, "revenue": money(sum)}))
            .collect(),
    )
}

async fn b20(db: &Db) -> Value {
    let ldn = location(db, "London").await;
    let rids = location_resource_ids(db, *ldn.id.get()).await;
    let lo = chrono::DateTime::from_timestamp(1_735_689_600, 0).unwrap(); // 2025-01-01
    let hi = chrono::DateTime::from_timestamp(1_767_225_600, 0).unwrap(); // 2026-01-01
    let rows = Booking::filter(
        Booking::resource_id.in_list(rids)
            & Booking::created_at.ge(lo)
            & Booking::created_at.lt(hi),
    )
    .all(db)
    .await
    .unwrap();
    let sum: i64 = rows
        .iter()
        .map(|b| (secs(b.starts_at) - secs(b.created_at)).div_euclid(86_400))
        .sum();
    let n = rows.len() as i64;
    json!({"bookings": n, "avg_days": if n == 0 { 0 } else { sum.div_euclid(n) }})
}

// ------------------------------------------------------------------------------------------
// writes
// ------------------------------------------------------------------------------------------

/// A step-level failure: the label the step prints.
struct Fail(String);

impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail(e.label().to_string())
    }
}

fn fail(label: &str) -> Fail {
    Fail(label.to_string())
}

fn ts(s: i64) -> Timestamp {
    chrono::DateTime::from_timestamp(s, 0).unwrap()
}

fn err_json(f: Fail) -> Value {
    json!({ "error": f.0 })
}

async fn expire<E: Executor + InTransaction + Primary>(e: &E, b: &Booking) -> Result<(), Fail> {
    b.clone()
        .change()
        .set(Booking::status, "expired")
        .update(e)
        .await?;
    BookingSlot::filter(BookingSlot::booking_id.eq(*b.id.get()))
        .delete_all(e)
        .await?;
    Ok(())
}

async fn cancel<E: Executor + InTransaction + Primary>(e: &E, b: &Booking) -> Result<(), Fail> {
    b.clone()
        .change()
        .set(Booking::status, "cancelled")
        .set(Booking::cancelled_at, Some(ts(NOW)))
        .update(e)
        .await?;
    BookingSlot::filter(BookingSlot::booking_id.eq(*b.id.get()))
        .delete_all(e)
        .await?;
    Ok(())
}

/// T7: a writer that needs a slot owned by a stale hold expires that hold first.
async fn claim<E: Executor + InTransaction + Primary>(
    e: &E,
    res_id: i64,
    needed: &[i64],
) -> Result<(), Fail> {
    let owned = BookingSlot::filter(
        BookingSlot::resource_id.eq(res_id)
            & BookingSlot::slot_start.in_list(needed.iter().map(|s| ts(*s)).collect::<Vec<_>>()),
    )
    .all(e)
    .await?;
    let mut ids: Vec<i64> = owned.iter().map(|s| s.booking_id).collect();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let b = Booking::find(id, e).await?;
        if is_stale(&b) {
            expire(e, &b).await?;
        }
    }
    Ok(())
}

struct Plan {
    start: i64,
    ends: i64,
    local_date: NaiveDate,
    slots: Vec<i64>,
}

async fn plan<E: Executor>(
    e: &E,
    res: &Resource,
    zone: Tz,
    svc: &Service,
    date: NaiveDate,
    time: NaiveTime,
) -> Result<Plan, Fail> {
    let start = t2(zone, date, time);
    let ends = start + i64::from(svc.duration_minutes) * 60;
    let occ_end = ends + i64::from(svc.buffer_minutes) * 60;
    let local_date = local_of(zone, start).date();
    let ok = try_intervals(e, *res.id.get(), zone, local_date)
        .await?
        .iter()
        .any(|(a, b)| *a <= start && occ_end <= *b);
    if !ok {
        return Err(fail("validation:outside_hours"));
    }
    if try_closed(e, res, local_date).await? {
        return Err(fail("validation:closed"));
    }
    Ok(Plan {
        start,
        ends,
        local_date,
        slots: slots(start, occ_end),
    })
}

async fn put_slots<E: Executor + InTransaction + Primary>(
    e: &E,
    res_id: i64,
    booking_id: i64,
    needed: &[i64],
) -> Result<(), Fail> {
    for s in needed {
        match BookingSlot::new()
            .set(BookingSlot::resource_id, res_id)
            .set(BookingSlot::slot_start, ts(*s))
            .set(BookingSlot::booking_id, booking_id)
            .create(e)
            .await
        {
            Ok(_) => {}
            Err(er) if er.label() == "unique_violation" => {
                return Err(fail("validation:slot_taken"))
            }
            Err(er) => return Err(er.into()),
        }
    }
    Ok(())
}

struct Req<'a> {
    res: &'a Resource,
    zone: Tz,
    svc: &'a Service,
    customer_id: i64,
    date: NaiveDate,
    time: NaiveTime,
    ext: String,
    status: &'a str,
    hold: Option<i64>,
    series_id: Option<i64>,
}

async fn book<E: Executor + InTransaction + Primary>(e: &E, r: Req<'_>) -> Result<Booking, Fail> {
    let p = plan(e, r.res, r.zone, r.svc, r.date, r.time).await?;
    let res_id = *r.res.id.get();
    claim(e, res_id, &p.slots).await?;
    let b = Booking::new()
        .set(Booking::resource_id, res_id)
        .set(Booking::service_id, *r.svc.id.get())
        .set(Booking::customer_id, r.customer_id)
        .set(Booking::series_id, r.series_id)
        .set(Booking::starts_at, ts(p.start))
        .set(Booking::ends_at, ts(p.ends))
        .set(Booking::local_date, p.local_date)
        .set(Booking::status, r.status)
        .set(Booking::hold_expires_at, r.hold.map(ts))
        .set(Booking::price, r.svc.price)
        .set(Booking::external_calendar_id, Some(r.ext))
        .create(e)
        .await?;
    put_slots(e, res_id, *b.id.get(), &p.slots).await?;
    Ok(b)
}

fn req<'a>(
    res: &'a Resource,
    zone: Tz,
    svc: &'a Service,
    customer_id: i64,
    date: NaiveDate,
    time: NaiveTime,
    ext: &str,
) -> Req<'a> {
    Req {
        res,
        zone,
        svc,
        customer_id,
        date,
        time,
        ext: ext.to_string(),
        status: "confirmed",
        hold: None,
        series_id: None,
    }
}

async fn ctx(db: &Db, res: &str, svc: &str) -> (Resource, Tz, Service) {
    let (r, z) = resource(db, res).await;
    let s = service(db, r.location_id, svc).await;
    (r, z, s)
}

async fn by_ext(db: &impl Executor, ext: &str) -> Booking {
    Booking::filter(Booking::external_calendar_id.eq(ext))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

fn into_value(r: Result<Value, Fail>) -> Value {
    r.unwrap_or_else(err_json)
}

async fn simple_book(
    db: &Db,
    res: &str,
    svc: &str,
    who: &str,
    date: NaiveDate,
    time: NaiveTime,
    ext: &str,
) -> Value {
    let (r, z, s) = ctx(db, res, svc).await;
    let c = customer(db, who).await;
    into_value(
        db.transaction(async |tx| -> Result<Value, Fail> {
            let b = book(tx, req(&r, z, &s, *c.id.get(), date, time, ext)).await?;
            Ok(shape(&b, z))
        })
        .await,
    )
}

async fn b21(db: &Db) -> Value {
    let (r, z, s) = ctx(db, "NY Chair 1", "Haircut 45").await;
    let c = customer(db, "alice@example.com").await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let b = book(
                tx,
                req(
                    &r,
                    z,
                    &s,
                    *c.id.get(),
                    d(2026, 3, 10),
                    hm(10, 0),
                    "step-b21",
                ),
            )
            .await?;
            Ok(json!({"booking": shape(&b, z), "slots": slot_instants_tx(tx, *b.id.get()).await}))
        })
        .await;
    into_value(out)
}

async fn slot_instants_tx(db: &impl Executor, booking_id: i64) -> Vec<String> {
    BookingSlot::filter(BookingSlot::booking_id.eq(booking_id))
        .order(BookingSlot::slot_start)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| out_ts(s.slot_start))
        .collect()
}

async fn b22(db: &Db) -> Value {
    simple_book(
        db,
        "NY Chair 1",
        "Quick 15",
        "bob@example.com",
        d(2026, 3, 9),
        hm(10, 30),
        "step-b22",
    )
    .await
}

async fn b23(db: &Db) -> Value {
    simple_book(
        db,
        "NY Chair 1",
        "Quick 15",
        "bob@example.com",
        d(2026, 3, 9),
        hm(11, 0),
        "step-b23",
    )
    .await
}

async fn b24(db: &Db) -> Value {
    simple_book(
        db,
        "NY Chair 1",
        "Haircut 45",
        "bob@example.com",
        d(2026, 3, 9),
        hm(11, 30),
        "step-b24",
    )
    .await
}

async fn b25(db: &Db) -> Value {
    simple_book(
        db,
        "NY Night Desk",
        "Consult 60",
        "bob@example.com",
        d(2026, 3, 8),
        hm(2, 30),
        "step-b25",
    )
    .await
}

async fn b26(db: &Db) -> Value {
    let (r, z, s) = ctx(db, "NY Night Desk", "Long 90").await;
    let c = customer(db, "alice@example.com").await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let b = book(
                tx,
                req(
                    &r,
                    z,
                    &s,
                    *c.id.get(),
                    d(2026, 11, 1),
                    hm(0, 15),
                    "step-b26",
                ),
            )
            .await?;
            Ok(json!({"booking": shape(&b, z), "ends_local": t10(z, secs(b.ends_at))}))
        })
        .await;
    into_value(out)
}

async fn b27(db: &Db) -> Value {
    let (r, z, s) = ctx(db, "NY Chair 1", "Quick 15").await;
    let c = customer(db, "alice@example.com").await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let b = book(
                tx,
                req(
                    &r,
                    z,
                    &s,
                    *c.id.get(),
                    d(2026, 3, 10),
                    hm(14, 0),
                    "step-b27",
                ),
            )
            .await?;
            let stale = by_ext(tx, "anchor:ny-stale-hold").await;
            Ok(json!({"booking": shape(&b, z), "stale_status": stale.status}))
        })
        .await;
    into_value(out)
}

async fn b28(db: &Db) -> Value {
    simple_book(
        db,
        "NY Chair 1",
        "Quick 15",
        "alice@example.com",
        d(2026, 3, 10),
        hm(15, 0),
        "step-b28",
    )
    .await
}

async fn b29(db: &Db) -> Value {
    let (r, z, s) = ctx(db, "NY Chair 1", "Quick 15").await;
    let c = customer(db, "bob@example.com").await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let mut rq = req(
                &r,
                z,
                &s,
                *c.id.get(),
                d(2026, 3, 12),
                hm(16, 0),
                "step-b29",
            );
            rq.status = "held";
            rq.hold = Some(NOW + 600);
            let b = book(tx, rq).await?;
            let first = shape(&b, z);
            let b = b
                .change()
                .set(Booking::status, "confirmed")
                .set(Booking::hold_expires_at, None::<Timestamp>)
                .update(tx)
                .await?;
            Ok(json!([first, shape(&b, z)]))
        })
        .await;
    into_value(out)
}

async fn b30(db: &Db) -> Value {
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let rows =
                Booking::filter(Booking::status.eq("held") & Booking::hold_expires_at.le(ts(NOW)))
                    .order(Booking::id)
                    .all(tx)
                    .await?;
            for b in &rows {
                expire(tx, b).await?;
            }
            let mut anchors: Vec<String> = rows
                .iter()
                .filter_map(|b| b.external_calendar_id.clone())
                .filter(|e| e.starts_with("anchor:"))
                .collect();
            anchors.sort();
            Ok(json!({"expired": rows.len(), "anchor_ids": anchors}))
        })
        .await;
    into_value(out)
}

async fn b31(db: &Db) -> Value {
    let (r, z, s) = ctx(db, "NY Chair 1", "Consult 60").await;
    let c = customer(db, "bob@example.com").await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let old = by_ext(tx, "anchor:ny-cancel-me").await;
            let at = local_of(z, secs(old.starts_at)).time();
            cancel(tx, &old).await?;
            let nb = book(
                tx,
                req(&r, z, &s, *c.id.get(), old.local_date, at, "step-b31"),
            )
            .await?;
            let old = Booking::find(*old.id.get(), tx).await?;
            Ok(json!({"cancelled": shape(&old, z), "rebooked": shape(&nb, z)}))
        })
        .await;
    into_value(out)
}

async fn reschedule<E: Executor + InTransaction + Primary>(
    e: &E,
    b: Booking,
    res: &Resource,
    zone: Tz,
    svc: &Service,
    date: NaiveDate,
    time: NaiveTime,
) -> Result<Booking, Fail> {
    let p = plan(e, res, zone, svc, date, time).await?;
    BookingSlot::filter(BookingSlot::booking_id.eq(*b.id.get()))
        .delete_all(e)
        .await?;
    claim(e, *res.id.get(), &p.slots).await?;
    let b = b
        .change()
        .set(Booking::starts_at, ts(p.start))
        .set(Booking::ends_at, ts(p.ends))
        .set(Booking::local_date, p.local_date)
        .update(e)
        .await?;
    put_slots(e, *res.id.get(), *b.id.get(), &p.slots).await?;
    Ok(b)
}

async fn ctx_of(db: &Db, b: &Booking) -> (Resource, Tz, Service) {
    let (r, z) = {
        let r = Resource::find(b.resource_id, db).await.unwrap();
        let l = Location::find(r.location_id, db).await.unwrap();
        (r, tz(&l.time_zone))
    };
    let s = Service::find(b.service_id, db).await.unwrap();
    (r, z, s)
}

async fn b32(db: &Db) -> Value {
    let b = by_ext(db, "anchor:ny-mon-10").await;
    let (r, z, s) = ctx_of(db, &b).await;
    let id = *b.id.get();
    let first: Result<Value, Fail> = db
        .transaction(async |tx| {
            let cur = Booking::find(id, tx).await?;
            Ok(shape(
                &reschedule(tx, cur, &r, z, &s, d(2026, 3, 9), hm(14, 0)).await?,
                z,
            ))
        })
        .await;
    let second: Result<Value, Fail> = db
        .transaction(async |tx| {
            let cur = Booking::find(id, tx).await?;
            Ok(shape(
                &reschedule(tx, cur, &r, z, &s, d(2026, 3, 10), hm(15, 0)).await?,
                z,
            ))
        })
        .await;
    let after = Booking::find(id, db).await.unwrap();
    json!({"first": into_value(first), "second": into_value(second), "after": shape(&after, z)})
}

async fn b33(db: &Db) -> Value {
    let b = by_ext(db, "anchor:ny-mon-10").await;
    let (r, z, s) = ctx_of(db, &b).await;
    let id = *b.id.get();
    let mine = Booking::find(id, db).await.unwrap();
    // someone else wrote the row after `mine` was read
    Booking::filter(Booking::id.eq(mine.id))
        .change()
        .set(Booking::status, mine.status.clone())
        .update_all(db)
        .await
        .unwrap();
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            Ok(shape(
                &reschedule(tx, mine, &r, z, &s, d(2026, 3, 9), hm(14, 0)).await?,
                z,
            ))
        })
        .await;
    into_value(out)
}

async fn materialise(db: &Db, label: &str) -> (Vec<(NaiveDate, Booking)>, Vec<NaiveDate>, Tz) {
    let s = series_by_label(db, label).await;
    let (r, z) = {
        let r = Resource::find(s.resource_id, db).await.unwrap();
        let l = Location::find(r.location_id, db).await.unwrap();
        (r, tz(&l.time_zone))
    };
    let svc = Service::find(s.service_id, db).await.unwrap();
    type Booked = (Vec<(NaiveDate, Booking)>, Vec<NaiveDate>);
    let out: Result<Booked, Fail> = db
        .transaction(async |tx| {
            let mut booked = Vec::new();
            let mut skipped = Vec::new();
            for date in expand(&s) {
                let mut rq = req(
                    &r,
                    z,
                    &svc,
                    s.customer_id,
                    date,
                    s.local_start_time,
                    &format!("series:{label}:{date}"),
                );
                rq.series_id = Some(*s.id.get());
                let one: Result<Booking, Fail> =
                    tx.transaction(async |sp| book(sp, rq).await).await;
                match one {
                    Ok(b) => booked.push((date, b)),
                    Err(Fail(l)) if l == "validation:slot_taken" => skipped.push(date),
                    Err(f) => return Err(f),
                }
            }
            Ok((booked, skipped))
        })
        .await;
    let (booked, skipped) = out.unwrap_or_else(|f| panic!("materialise {label}: {}", f.0));
    (booked, skipped, z)
}

async fn b34(db: &Db) -> Value {
    let (booked, skipped, _) = materialise(db, "anchor-weekly-london").await;
    json!({
        "booked": booked.iter().map(|(dt, _)| dt.to_string()).collect::<Vec<_>>(),
        "skipped": skipped.iter().map(|dt| dt.to_string()).collect::<Vec<_>>(),
    })
}

async fn b35(db: &Db) -> Value {
    let (booked, _, z) = materialise(db, "anchor-daily-lordhowe").await;
    let mut v: Vec<(i64, Value)> = booked
        .iter()
        .map(|(_, b)| (secs(b.starts_at), shape(b, z)))
        .collect();
    v.sort_by_key(|x| x.0);
    Value::Array(v.into_iter().map(|x| x.1).collect())
}

async fn b36(db: &Db) -> Value {
    let ldn = location(db, "London").await;
    let rids = location_resource_ids(db, *ldn.id.get()).await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            Closure::new()
                .set(Closure::location_id, *ldn.id.get())
                .set(Closure::local_date, d(2026, 4, 3))
                .set(Closure::reason, "Good Friday")
                .create(tx)
                .await?;
            let rows = Booking::filter(
                Booking::resource_id.in_list(rids.clone())
                    & Booking::local_date.eq(d(2026, 4, 3))
                    & Booking::status.in_list(live_statuses()),
            )
            .order(Booking::id)
            .all(tx)
            .await?;
            for b in &rows {
                cancel(tx, b).await?;
            }
            let mut exts: Vec<String> = rows
                .iter()
                .filter_map(|b| b.external_calendar_id.clone())
                .collect();
            exts.sort();
            Ok(json!({"closure_added": true, "cancelled": exts}))
        })
        .await;
    into_value(out)
}

async fn b37(db: &Db) -> Value {
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            let old = by_ext(tx, "anchor:ny-mon-10").await;
            let r = Resource::find(old.resource_id, tx).await?;
            let l = Location::find(r.location_id, tx).await?;
            let z = tz(&l.time_zone);
            let os = Service::find(old.service_id, tx).await?;
            let at = local_of(z, secs(old.starts_at)).time();
            let freed = os.duration_minutes + os.buffer_minutes;
            cancel(tx, &old).await?;
            let scope = || {
                WaitlistEntry::resource_id.eq(*r.id.get())
                    & WaitlistEntry::local_date.eq(old.local_date)
            };
            let entries = WaitlistEntry::filter(scope())
                .order(WaitlistEntry::position)
                .all(tx)
                .await?;
            let mut pick = None;
            for w in entries {
                let sv = Service::find(w.service_id, tx).await?;
                if w.earliest <= at
                    && at <= w.latest
                    && sv.duration_minutes + sv.buffer_minutes <= freed
                {
                    pick = Some((w, sv));
                    break;
                }
            }
            let mut booked_email = Value::Null;
            if let Some((w, sv)) = pick {
                let c = Customer::find(w.customer_id, tx).await?;
                book(
                    tx,
                    req(
                        &r,
                        z,
                        &sv,
                        *c.id.get(),
                        old.local_date,
                        at,
                        &format!("wait:{}", c.email),
                    ),
                )
                .await?;
                booked_email = json!(c.email);
                let pos = w.position;
                w.destroy(tx).await?;
                let later = WaitlistEntry::filter(scope() & WaitlistEntry::position.gt(pos))
                    .order(WaitlistEntry::position)
                    .all(tx)
                    .await?;
                for x in later {
                    let p = x.position - 1;
                    x.change()
                        .set(WaitlistEntry::position, p)
                        .update(tx)
                        .await?;
                }
            }
            let mut list = Vec::new();
            for w in WaitlistEntry::filter(scope())
                .order(WaitlistEntry::position)
                .all(tx)
                .await?
            {
                let c = Customer::find(w.customer_id, tx).await?;
                list.push(json!({"position": w.position, "email": c.email}));
            }
            Ok(json!({"booked_email": booked_email, "waitlist": list}))
        })
        .await;
    into_value(out)
}

async fn b38(db: &Db) -> Value {
    match Customer::new()
        .set(Customer::email, "Alice@Example.COM".to_lowercase())
        .set(Customer::name, "Alice Again")
        .create(db)
        .await
    {
        Ok(_) => json!({"error": "should_collide"}),
        Err(e) => json!({"error": e.label()}),
    }
}

async fn b39(db: &Db) -> Value {
    let rows = Customer::filter(Customer::name.eq("Zo\u{eb}"))
        .order(Customer::email)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|c| c.email.clone()).collect::<Vec<_>>())
}

// ------------------------------------------------------------------------------------------
// concurrency
// ------------------------------------------------------------------------------------------

/// The database URL the step runner opened; B43 opens a second pool on it.
pub static DB_URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// One racer: wait at the barrier, then book in its own transaction, retrying a busy database up
/// to three times. Returns the outcome label.
async fn racer(
    db: Db,
    gate: std::sync::Arc<tokio::sync::Barrier>,
    r: Resource,
    z: Tz,
    s: Service,
    (customer_id, ext): (i64, String),
    (date, time): (NaiveDate, NaiveTime),
) -> String {
    gate.wait().await;
    let mut tries = 0;
    let ext = format!("{ext}-{customer_id}");
    loop {
        let out: Result<(), Fail> = db
            .transaction(async |tx| {
                book(tx, req(&r, z, &s, customer_id, date, time, &ext)).await?;
                Ok(())
            })
            .await;
        match out {
            Ok(()) => return "booked".to_string(),
            Err(Fail(l)) if l == "busy" && tries < 3 => tries += 1,
            Err(Fail(l)) => return l.strip_prefix("validation:").unwrap_or(&l).to_string(),
        }
    }
}

/// Run `jobs` racers at once on one thread: `(customer email, date, time)` each.
async fn race(
    db: &Db,
    res: &str,
    svc: &str,
    ext: &str,
    jobs: Vec<(String, NaiveDate, NaiveTime)>,
) -> Vec<String> {
    let (r, z, s) = ctx(db, res, svc).await;
    let gate = std::sync::Arc::new(tokio::sync::Barrier::new(jobs.len()));
    let local = tokio::task::LocalSet::new();
    let mut handles = Vec::new();
    for (email, date, time) in jobs {
        let c = customer(db, &email).await;
        handles.push(local.spawn_local(racer(
            db.clone(),
            gate.clone(),
            r.clone(),
            z,
            s.clone(),
            (*c.id.get(), ext.to_string()),
            (date, time),
        )));
    }
    let mut out = local
        .run_until(async {
            let mut v = Vec::new();
            for h in handles {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    out.sort();
    out
}

async fn live_at(db: &Db, res: &str, z: Tz, from: i64, to: i64) -> Vec<Booking> {
    let (r, _) = resource(db, res).await;
    Booking::filter(
        Booking::resource_id.eq(*r.id.get())
            & Booking::starts_at.ge(ts(from))
            & Booking::starts_at.lt(ts(to))
            & Booking::status.in_list(live_statuses()),
    )
    .order(Booking::starts_at)
    .all(db)
    .await
    .unwrap()
    .into_iter()
    .inspect(|_| {
        let _ = z;
    })
    .collect()
}

/// Which racer wins is scheduling, so the rows a race leaves behind are removed once measured.
async fn purge(db: &Db, rows: Vec<Booking>) {
    let _: Result<(), Fail> = db
        .transaction(async |tx| {
            for b in rows {
                BookingSlot::filter(BookingSlot::booking_id.eq(*b.id.get()))
                    .delete_all(tx)
                    .await?;
                b.destroy(tx).await?;
            }
            Ok(())
        })
        .await;
}

fn no_ext(mut v: Value) -> Value {
    v.as_object_mut().unwrap().remove("external_calendar_id");
    v
}

async fn b40(db: &Db) -> Value {
    let (_, z) = resource(db, "NY Chair 1").await;
    let jobs = (1..=8)
        .map(|i| (format!("race{i:02}@example.com"), d(2026, 3, 12), hm(9, 0)))
        .collect();
    let outcomes = race(db, "NY Chair 1", "Quick 15", "step-b40", jobs).await;
    let t = t2(z, d(2026, 3, 12), hm(9, 0));
    let rows = live_at(db, "NY Chair 1", z, t, t + 1).await;
    let out = json!({"outcomes": outcomes, "bookings": rows.iter().map(|b| no_ext(shape(b, z))).collect::<Vec<_>>()});
    purge(db, rows).await;
    out
}

async fn b41(db: &Db) -> Value {
    let (r, z, long) = ctx(db, "NY Chair 1", "Long 90").await;
    let (_, _, short) = ctx(db, "NY Chair 1", "Haircut 45").await;
    let (ca, cb) = (
        customer(db, "race01@example.com").await,
        customer(db, "race02@example.com").await,
    );
    let gate = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let local = tokio::task::LocalSet::new();
    let a = local.spawn_local(racer(
        db.clone(),
        gate.clone(),
        r.clone(),
        z,
        long,
        (*ca.id.get(), "step-b41".into()),
        (d(2026, 3, 12), hm(13, 0)),
    ));
    let b = local.spawn_local(racer(
        db.clone(),
        gate.clone(),
        r.clone(),
        z,
        short,
        (*cb.id.get(), "step-b41".into()),
        (d(2026, 3, 12), hm(14, 0)),
    ));
    let mut outcomes = local
        .run_until(async { vec![a.await.unwrap(), b.await.unwrap()] })
        .await;
    outcomes.sort();
    let lo = t2(z, d(2026, 3, 12), hm(13, 0));
    let rows = live_at(db, "NY Chair 1", z, lo, lo + 2 * 3600).await;
    let out = json!({"outcomes": outcomes, "live": rows.len()});
    purge(db, rows).await;
    out
}

async fn b42(db: &Db) -> Value {
    let (r, z) = resource(db, "NY Chair 1").await;
    let mut jobs = Vec::new();
    let mut t = hm(9, 0);
    for i in 1..=32 {
        if t == hm(12, 0) {
            t = hm(13, 0);
        }
        jobs.push((format!("race{i:02}@example.com"), d(2026, 3, 13), t));
        t += Duration::minutes(15);
    }
    let outcomes = race(db, "NY Chair 1", "Quick 15", "step-b42", jobs).await;
    let lo = t2(z, d(2026, 3, 13), hm(0, 0));
    let slots = BookingSlot::filter(
        BookingSlot::resource_id.eq(*r.id.get())
            & BookingSlot::slot_start.ge(ts(lo))
            & BookingSlot::slot_start.lt(ts(lo + 86_400)),
    )
    .order(BookingSlot::slot_start)
    .all(db)
    .await
    .unwrap();
    let out = json!({"outcomes": outcomes, "slots": slots.iter().map(|s| t10(z, secs(s.slot_start))).collect::<Vec<_>>()});
    purge(db, live_at(db, "NY Chair 1", z, lo, lo + 86_400).await).await;
    out
}

async fn b43(db: &Db) -> Value {
    use loco_orm::{ConnectOptions, FixedClock};
    let (r, z, s) = ctx(db, "NY Chair 1", "Quick 15").await;
    let (ca, cb) = (
        customer(db, "race01@example.com").await,
        customer(db, "race02@example.com").await,
    );
    let url = DB_URL.get().expect("db url").clone();
    let now = chrono::DateTime::from_timestamp(NOW, 0).unwrap();
    let quick = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(2)
            .lock_timeout(Some(std::time::Duration::from_millis(200)))
            .clock(FixedClock(now)),
    )
    .await
    .expect("connect");
    let inserted = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let done = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let local = tokio::task::LocalSet::new();
    let a = {
        let (db, r, s, inserted, done) = (
            db.clone(),
            r.clone(),
            s.clone(),
            inserted.clone(),
            done.clone(),
        );
        local.spawn_local(async move {
            let out: Result<(), Fail> = db
                .transaction(async |tx| {
                    book(
                        tx,
                        req(
                            &r,
                            z,
                            &s,
                            *ca.id.get(),
                            d(2026, 3, 12),
                            hm(10, 0),
                            "step-b43-a",
                        ),
                    )
                    .await?;
                    inserted.wait().await;
                    done.wait().await;
                    Ok(())
                })
                .await;
            out.is_ok()
        })
    };
    let b = local.spawn_local(async move {
        inserted.wait().await;
        let out: Result<(), Fail> = quick
            .transaction(async |tx| {
                book(
                    tx,
                    req(
                        &r,
                        z,
                        &s,
                        *cb.id.get(),
                        d(2026, 3, 12),
                        hm(10, 0),
                        "step-b43-b",
                    ),
                )
                .await?;
                Ok(())
            })
            .await;
        done.wait().await;
        match out {
            Ok(()) => json!("booked"),
            Err(f) => err_json(f),
        }
    });
    let (bv, av) = local
        .run_until(async { (b.await.unwrap(), a.await.unwrap()) })
        .await;
    json!({"b": bv, "a_committed": av})
}

/// B44 window functions: per resource, live bookings in start order with row number, day rank,
/// dense day rank and the next booking's local date; the first three per resource are reported.
async fn b44(db: &Db) -> Value {
    use loco_orm::sql::*;
    use loco_orm::Window;
    let w = || {
        Window::new()
            .partition_by(Booking::resource_id)
            .order((Booking::starts_at, Booking::id))
    };
    let wd = || {
        Window::new()
            .partition_by(Booking::resource_id)
            .order(Booking::local_date)
    };
    let rows: Vec<(String, Date, i64, i64, i64, Option<Date>)> = Booking::query()
        .join_on::<Resource, _, _>(Booking::resource_id.eq(Resource::id.raw()))
        .filter(
            Resource::name.in_list(["NY Chair 1", "London Room A", "Lord Howe Studio"])
                & Booking::status.in_list(live_statuses()),
        )
        .order((Resource::name, Booking::starts_at, Booking::id))
        .select((
            Resource::name,
            Booking::local_date,
            row_number().over(w()),
            rank().over(wd()),
            dense_rank().over(wd()),
            lead(Booking::local_date).over(w()),
        ))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .filter(|r| r.2 <= 3)
            .map(|(name, date, n, rk, dr, next)| {
                json!({"resource": name, "date": date.to_string(), "n": n, "rank": rk,
                       "dense": dr, "next": next.map(|x| x.to_string())})
            })
            .collect(),
    )
}

/// B45 advisory locks (PostgreSQL): two pooled connections contend for one session-level key.
/// SQLite has no advisory locks: `{"unsupported":true}`.
async fn b45(db: &Db) -> Value {
    if db.dialect() != loco_orm::Dialect::Postgres {
        return json!({"unsupported": true});
    }
    const KEY: i64 = 7_300_045;
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    let a_first = a.advisory_lock(KEY).await.unwrap();
    let b_blocked = b.advisory_lock(KEY).await.unwrap();
    let a_release = a.release_advisory_lock(KEY).await.unwrap();
    let b_second = b.advisory_lock(KEY).await.unwrap();
    let b_release = b.release_advisory_lock(KEY).await.unwrap();
    let a_again = a.release_advisory_lock(KEY).await.unwrap();
    json!({"a_first": a_first, "b_blocked": b_blocked, "a_release": a_release,
           "b_second": b_second, "b_release": b_release, "a_release_again": a_again})
}

#[allow(dead_code)]
fn _unused(_: &BookingSlot) {}

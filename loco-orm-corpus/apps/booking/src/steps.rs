//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use chrono_tz::Tz;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::r#gen::{d, hm, local_of, t10, t2, tz, GRID, NOW};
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
async fn intervals(db: &Db, resource_id: i64, zone: Tz, date: NaiveDate) -> Vec<(i64, i64)> {
    let wd = date.weekday().number_from_monday() as i16;
    let rows =
        WeeklyHour::filter(WeeklyHour::resource_id.eq(resource_id) & WeeklyHour::weekday.eq(wd))
            .order_by(WeeklyHour::opens_at)
            .all(db)
            .await
            .unwrap();
    rows.iter()
        .map(|h| (t2(zone, date, h.opens_at), t2(zone, date, h.closes_at)))
        .collect()
}

async fn closed(db: &Db, res: &Resource, date: NaiveDate) -> bool {
    Closure::filter(
        Closure::location_id.eq(res.location_id)
            & Closure::local_date.eq(date)
            & (Closure::resource_id.is_null() | Closure::resource_id.eq(*res.id.get())),
    )
    .exists(db)
    .await
    .unwrap()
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
            .order_by(WeeklyHour::opens_at)
            .all(db)
            .await
            .unwrap();
    let ivs: Vec<(i64, i64)> = rows
        .iter()
        .filter(|h| only.map_or(true, |c| h.closes_at == c))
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
        .order_by(Location::name)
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
    .order_by(Booking::starts_at)
    .order_by(Booking::id)
    .all(db)
    .await
    .unwrap();
    let lo = chrono::DateTime::from_timestamp(t2(z, d(2026, 3, 8), hm(0, 0)), 0).unwrap();
    let hi = chrono::DateTime::from_timestamp(t2(z, d(2026, 3, 9), hm(0, 0)), 0).unwrap();
    let by_rng = Booking::filter(
        Booking::resource_id.in_list(rids) & Booking::starts_at.ge(lo) & Booking::starts_at.lt(hi),
    )
    .order_by(Booking::starts_at)
    .order_by(Booking::id)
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
        .order_by(Booking::starts_at)
        .order_by(Booking::id)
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
    .order_by(Booking::starts_at)
    .order_by(Booking::id)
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
        .order_by(Booking::starts_at)
        .order_by(Booking::id)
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
    .order_by(WaitlistEntry::position)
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

#[allow(dead_code)]
fn _unused(_: &BookingSlot) {}

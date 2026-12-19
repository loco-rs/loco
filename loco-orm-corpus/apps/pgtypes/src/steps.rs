//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::NaiveDate;
use loco_orm::pg::{Cidr, Inet, Money, NetOps, PgInterval, PgRange, RangeOps};
use loco_orm::prelude::*;
use loco_orm::{raw, Array, ArrayFuncs};
use serde_json::{json, Value};

use crate::schema::{Entry, Host, InetMask, Mood, Price, Stay, Timing};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("T01", |db| Box::pin(t01(db))),
    ("T02", |db| Box::pin(t02(db))),
    ("T03", |db| Box::pin(t03(db))),
    ("T04", |db| Box::pin(t04(db))),
    ("T05", |db| Box::pin(t05(db))),
    ("T06", |db| Box::pin(t06(db))),
    ("T07", |db| Box::pin(t07(db))),
    ("T08", |db| Box::pin(t08(db))),
    ("T09", |db| Box::pin(t09(db))),
    ("T10", |db| Box::pin(t10(db))),
];

fn pg() -> bool {
    PG.load(Ordering::Relaxed)
}

fn n_a() -> Value {
    json!({"n_a": "sqlite"})
}

fn label(e: Error) -> String {
    e.label().to_string()
}

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn tags(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

async fn texts(db: &Db, sql: &str) -> Vec<String> {
    raw::query::<(String,)>(sql)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(s,)| s)
        .collect()
}

fn mood_name(m: Mood) -> &'static str {
    match m {
        Mood::Sad => "sad",
        Mood::Fine => "fine",
        Mood::Happy => "happy",
        Mood::Ecstatic => "ecstatic",
    }
}

async fn entry(db: &Db, l: &str, mood: Option<Mood>, t: &[&str], s: &[i32], m: Vec<Mood>) {
    Entry::new()
        .set(Entry::label, l)
        .set(Entry::mood, mood)
        .set(Entry::tags, tags(t))
        .set(Entry::scores, s.to_vec())
        .set(Entry::moods, m)
        .create(db)
        .await
        .unwrap();
}

/// T01 the enum after both migrations: values in order, a round trip, order by the type's position.
async fn t01(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    let enums = db.schema().enums().await.unwrap();
    let values: Vec<Value> = enums.iter().map(|e| json!([e.name, e.values])).collect();
    entry(db, "e1", Some(Mood::Happy), &["a"], &[1], vec![]).await;
    entry(db, "e2", Some(Mood::Sad), &["b"], &[2], vec![]).await;
    entry(db, "e3", Some(Mood::Ecstatic), &["a", "b"], &[3, 4], vec![]).await;
    entry(db, "e4", Some(Mood::Fine), &["c"], &[], vec![]).await;
    entry(db, "e5", None, &[], &[], vec![]).await;
    let ordered: Vec<Value> = Entry::query()
        .filter(Entry::mood.is_not_null())
        .order(Entry::mood)
        .order(Entry::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|e| json!([e.label, e.mood.map(mood_name)]))
        .collect();
    let happy = Entry::filter(Entry::mood.eq(Mood::Happy))
        .count(db)
        .await
        .unwrap();
    let none = Entry::filter(Entry::mood.is_null())
        .count(db)
        .await
        .unwrap();
    json!({"enums": values, "ordered": ordered, "happy": happy, "none": none})
}

/// T02 array predicates.
async fn t02(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    let labels = |rows: Vec<Entry>| -> Vec<String> { rows.into_iter().map(|e| e.label).collect() };
    let q = |c: Cond<_>| Entry::filter(c).order(Entry::id);
    let any = labels(q(Entry::tags.any("a")).all(db).await.unwrap());
    let all = labels(q(Entry::scores.all(2)).all(db).await.unwrap());
    let contains = labels(
        q(Entry::tags.contains(tags(&["a", "b"])))
            .all(db)
            .await
            .unwrap(),
    );
    let overlaps = labels(
        q(Entry::tags.overlaps(tags(&["b", "c"])))
            .all(db)
            .await
            .unwrap(),
    );
    json!({"any_a": any, "all_2": all, "contains_ab": contains, "overlaps_bc": overlaps})
}

/// T03 array functions in an `update_all`.
async fn t03(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    Entry::filter(Entry::label.eq("e1"))
        .change()
        .set(Entry::tags, Entry::tags.array_append("z"))
        .set(Entry::scores, Entry::scores.array_prepend(0))
        .update_all(db)
        .await
        .unwrap();
    Entry::filter(Entry::label.eq("e3"))
        .change()
        .set(Entry::tags, Entry::tags.array_remove("a"))
        .set(Entry::scores, Entry::scores.array_cat(vec![9, 9]))
        .update_all(db)
        .await
        .unwrap();
    let rows = Entry::query().order(Entry::id).all(db).await.unwrap();
    let out: Vec<Value> = rows
        .iter()
        .map(|e| json!([e.label, e.tags, e.scores]))
        .collect();
    let sizes: Vec<i32> = Entry::query()
        .order(Entry::id)
        .select(Entry::tags.cardinality())
        .all(db)
        .await
        .unwrap();
    json!({"rows": out, "sizes": sizes})
}

/// T04 an array of enum values.
async fn t04(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    entry(db, "m1", None, &[], &[], vec![Mood::Sad, Mood::Happy]).await;
    entry(db, "m2", None, &[], &[], vec![Mood::Fine]).await;
    entry(db, "m3", None, &[], &[], vec![]).await;
    let names = |rows: Vec<Entry>| -> Vec<String> { rows.into_iter().map(|e| e.label).collect() };
    let rows = Entry::filter(Entry::label.like("m%"))
        .order(Entry::id)
        .all(db)
        .await
        .unwrap();
    let back: Vec<Value> = rows
        .iter()
        .map(|e| {
            json!([
                e.label,
                e.moods.iter().map(|m| mood_name(*m)).collect::<Vec<_>>()
            ])
        })
        .collect();
    let has_sad = names(
        Entry::filter(Entry::moods.contains(vec![Mood::Sad]))
            .order(Entry::id)
            .all(db)
            .await
            .unwrap(),
    );
    let any_fine = names(
        Entry::filter(Entry::moods.any(Mood::Fine))
            .order(Entry::id)
            .all(db)
            .await
            .unwrap(),
    );
    json!({"rows": back, "contains_sad": has_sad, "any_fine": any_fine})
}

/// T05 date and integer ranges under an exclusion constraint.
async fn t05(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    let mut results = Vec::new();
    for (room, a, b, lo, hi) in [
        (1, "2026-05-01", "2026-05-05", 1, 3),
        (1, "2026-05-05", "2026-05-09", 2, 5),
        (1, "2026-05-04", "2026-05-06", 1, 2),
        (2, "2026-05-04", "2026-05-06", 4, 8),
    ] {
        let r = Stay::new()
            .set(Stay::room, room)
            .set(Stay::during, PgRange::from(day(a)..day(b)))
            .set(Stay::guests, PgRange::from(lo..hi))
            .create(db)
            .await;
        results.push(match r {
            Ok(_) => json!("booked"),
            Err(e @ loco_orm::Error::ExclusionViolation(_)) => {
                json!({"error": "conflict", "constraint": e.constraint()})
            }
            Err(e) => json!({"error": label(e)}),
        });
    }
    let ids = |rows: Vec<Stay>| -> Vec<i64> { rows.into_iter().map(|s| s.id).collect() };
    let overlap = ids(Stay::filter(
        Stay::during.overlaps(PgRange::from(day("2026-05-04")..day("2026-05-06"))),
    )
    .order(Stay::id)
    .all(db)
    .await
    .unwrap());
    let holds = ids(Stay::filter(Stay::during.contains_value(day("2026-05-05")))
        .order(Stay::id)
        .all(db)
        .await
        .unwrap());
    let big = ids(Stay::filter(Stay::guests.contains_value(4))
        .order(Stay::id)
        .all(db)
        .await
        .unwrap());
    json!({"results": results, "overlap": overlap, "holds_05": holds, "guests_4": big})
}

/// T06 intervals: write as months/days/microseconds, read back, order and compare.
async fn t06(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    for (l, span) in [
        ("year", PgInterval::new(14, 0, 0)),
        ("days", PgInterval::days(3)),
        (
            "mixed",
            PgInterval::new(1, 2, 3 * 3_600_000_000 + 4_000_000),
        ),
        ("hour", PgInterval::hours(1)),
    ] {
        Timing::new()
            .set(Timing::label, l)
            .set(Timing::span, span)
            .create(db)
            .await
            .unwrap();
    }
    let back: Vec<Value> = Timing::query()
        .order(Timing::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|t| json!([t.label, t.span.months, t.span.days, t.span.micros]))
        .collect();
    let longer: Vec<String> = Timing::filter(Timing::span.gt(PgInterval::days(2)))
        .order(Timing::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.label)
        .collect();
    let text = texts(db, "SELECT span::text FROM timings ORDER BY id").await;
    json!({"rows": back, "over_2_days": longer, "text": text})
}

/// T07 money.
async fn t07(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    for (l, c) in [("a", "10.50"), ("b", "1234.99"), ("c", "0.05")] {
        Price::new()
            .set(Price::label, l)
            .set(Price::cost, Money(c.parse().unwrap()))
            .create(db)
            .await
            .unwrap();
    }
    let rows: Vec<Value> = Price::query()
        .order(Price::cost)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| json!([p.label, p.cost.0.to_string()]))
        .collect();
    let total = texts(db, "SELECT (SUM(cost::numeric))::text FROM prices").await;
    let text = texts(db, "SELECT cost::numeric::text FROM prices ORDER BY id").await;
    json!({"by_cost": rows, "total": total, "numeric": text})
}

/// T08 inet / cidr containment.
async fn t08(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    for (l, a, n) in [
        ("lan1", "192.168.1.10", "192.168.1.0/24"),
        ("lan2", "192.168.2.20", "192.168.2.0/24"),
        ("ten", "10.1.2.3", "10.0.0.0/8"),
        ("v6", "2001:db8::1", "2001:db8::/32"),
    ] {
        let addr: Inet = a.parse().unwrap();
        let net: Cidr = n.parse().unwrap();
        Host::new()
            .set(Host::label, l)
            .set(Host::addr, addr)
            .set(Host::net, net)
            .create(db)
            .await
            .unwrap();
    }
    let names = |rows: Vec<Host>| -> Vec<String> { rows.into_iter().map(|h| h.label).collect() };
    let lan: Cidr = "192.168.0.0/16".parse().unwrap();
    let within = names(
        Host::filter(Host::addr.within(lan))
            .order(Host::id)
            .all(db)
            .await
            .unwrap(),
    );
    let one: Inet = "192.168.1.99".parse().unwrap();
    let holds = names(
        Host::filter(Host::net.holds(one))
            .order(Host::id)
            .all(db)
            .await
            .unwrap(),
    );
    let v6 = names(
        Host::filter(Host::addr.family().eq(6))
            .order(Host::id)
            .all(db)
            .await
            .unwrap(),
    );
    let wide = names(
        Host::filter(Host::net.masklen().lt(24))
            .order(Host::id)
            .all(db)
            .await
            .unwrap(),
    );
    let order = texts(db, "SELECT label FROM hosts ORDER BY addr, id").await;
    json!({"within_192_168": within, "net_holds_one": holds, "family6": v6, "wide": wide, "by_addr": order})
}

/// T09 each type as the database prints it, after the writes above.
async fn t09(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    json!({
        "entries": texts(db, "SELECT concat_ws('|', label, mood::text, tags::text, scores::text, moods::text) FROM entries ORDER BY id").await,
        "stays": texts(db, "SELECT concat_ws('|', room, during::text, guests::text) FROM stays ORDER BY id").await,
        "timings": texts(db, "SELECT concat_ws('|', label, extract(epoch FROM span)::text) FROM timings ORDER BY id").await,
        "prices": texts(db, "SELECT concat_ws('|', label, cost::numeric::text) FROM prices ORDER BY id").await,
        "hosts": texts(db, "SELECT concat_ws('|', label, addr::text, net::text) FROM hosts ORDER BY id").await,
    })
}

/// T10 an inet with host bits and a prefix. EXPECTED_DIFF (D1881): ActiveRecord casts the string through
/// Ruby's `IPAddr`, which masks the host bits (`192.168.1.0/24`); the database stores, and loco-orm
/// returns, what was written (`192.168.1.10/24`).
async fn t10(db: &Db) -> Value {
    if !pg() {
        return n_a();
    }
    let addr: Inet = "192.168.1.10/24".parse().unwrap();
    InetMask::new()
        .set(InetMask::addr, addr)
        .create(db)
        .await
        .unwrap();
    json!(texts(db, "SELECT addr::text FROM inet_masks ORDER BY id").await)
}

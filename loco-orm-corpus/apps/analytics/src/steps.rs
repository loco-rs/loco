//! Analytics steps (SPEC section 6). Typed loco-orm API throughout (D587); `raw::query` only where
//! loco has no typed form, each use carrying a `GAP` line (counts as `deferred(<feature>)`).
//! Slice 1: analytics.01 02 07 08 09 24 25 (step ids A01 ..).

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Event, Goal, GoalConversion, Visit, Visitor};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A07", |db| Box::pin(a07(db))),
    ("A08", |db| Box::pin(a08(db))),
    ("A09", |db| Box::pin(a09(db))),
    ("A12", |db| Box::pin(a12(db))),
    ("A17", |db| Box::pin(a17(db))),
    ("A18", |db| Box::pin(a18(db))),
    ("A24", |db| Box::pin(a24(db))),
    ("A25", |db| Box::pin(a25(db))),
    ("A26", |db| Box::pin(a26(db))),
    ("A27", |db| Box::pin(a27(db))),
    ("A28", |db| Box::pin(a28(db))),
];

fn r_start() -> Timestamp {
    Utc.with_ymd_and_hms(2024, 12, 1, 0, 0, 0).unwrap()
}
fn now() -> Timestamp {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 30, 0).unwrap()
}

/// Property 1, non-bot events inside R.
fn events_in_r() -> Query<Event> {
    Event::filter(Event::property_id.eq(1))
        .filter(Event::is_bot.eq(false))
        .filter(Event::occurred_at.ge(r_start()))
        .filter(Event::occurred_at.lt(now()))
}

fn visits_in_r() -> Query<Visit> {
    Visit::filter(Visit::property_id.eq(1))
        .filter(Visit::started_at.ge(r_start()))
        .filter(Visit::started_at.lt(now()))
}

/// analytics.01 overview.
async fn a01(db: &Db) -> Value {
    let pageviews = events_in_r()
        .filter(Event::name.eq("pageview"))
        .count(db)
        .await
        .unwrap();
    let (visits, visitors): (i64, i64) = events_in_r()
        .select((
            count_distinct(Event::visit_id),
            count_distinct(Event::visitor_id),
        ))
        .one(db)
        .await
        .unwrap();
    let bounced = visits_in_r()
        .filter(Visit::bounced.eq(true))
        .count(db)
        .await
        .unwrap();
    let closed = visits_in_r()
        .filter(Visit::ended_at.is_not_null())
        .count(db)
        .await
        .unwrap();
    json!({"pageviews": pageviews, "visits": visits, "visitors": visitors,
           "bounced": bounced, "visits_closed": closed})
}

/// analytics.02 pageviews_by_day.
/// GAP deferred(date-functions): `date(col)` in group_by/select is not implemented (guide
/// querying.md section 7), so the UTC-day group-by is raw SQL.
async fn a02(db: &Db) -> Value {
    let rows: Vec<(String, i64, i64)> = loco_orm::raw::query(
        "SELECT date(occurred_at), COUNT(*), COUNT(DISTINCT visitor_id) FROM events \
         WHERE property_id = 1 AND is_bot = 0 AND name = 'pageview' \
         AND occurred_at >= ? AND occurred_at < ? \
         GROUP BY date(occurred_at) ORDER BY date(occurred_at)",
    )
    .bind(r_start())
    .bind(now())
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(day, pv, vis)| json!({"day": day, "pageviews": pv, "visitors": vis}))
            .collect(),
    )
}

/// analytics.07 top_pages.
async fn a07(db: &Db) -> Value {
    let rows: Vec<(String, i64, i64)> = events_in_r()
        .filter(Event::name.eq("pageview"))
        .group_by(Event::path)
        .select((Event::path, count(), count_distinct(Event::visitor_id)))
        .order_by((count().desc(), Event::path.asc()))
        .limit(10)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(p, pv, v)| json!({"path": p, "pageviews": pv, "visitors": v}))
            .collect(),
    )
}

/// analytics.08 top_referrers.
async fn a08(db: &Db) -> Value {
    let rows: Vec<(Option<String>, i64)> = visits_in_r()
        .group_by(Visit::referrer_host)
        .select((Visit::referrer_host, count()))
        .order_by((count().desc(), Visit::referrer_host.asc().nulls_first()))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(h, n)| json!({"source": h.unwrap_or_else(|| "(direct)".into()), "visits": n}))
            .collect(),
    )
}

/// analytics.09 utm_breakdown.
async fn a09(db: &Db) -> Value {
    let rows: Vec<(Option<String>, Option<String>, Option<String>, i64)> = visits_in_r()
        .group_by((Visit::utm_source, Visit::utm_medium, Visit::utm_campaign))
        .select((
            Visit::utm_source,
            Visit::utm_medium,
            Visit::utm_campaign,
            count(),
        ))
        .order_by((
            count().desc(),
            Visit::utm_source.asc().nulls_first(),
            Visit::utm_medium.asc().nulls_first(),
            Visit::utm_campaign.asc().nulls_first(),
        ))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(s, m, c, n)| json!({"source": s, "medium": m, "campaign": c, "visits": n}))
            .collect(),
    )
}

/// analytics.24 exists_and_count.
async fn a24(db: &Db) -> Value {
    async fn one(db: &Db, property: i64) -> Value {
        let any = Event::filter(Event::property_id.eq(property))
            .exists(db)
            .await
            .unwrap();
        let capped = Event::filter(Event::property_id.eq(property))
            .limit(1001)
            .count(db)
            .await
            .unwrap();
        json!({"any": any, "capped_count": capped})
    }
    json!({"p4": one(db, 4).await, "p1": one(db, 1).await})
}

/// analytics.25 distinct_paths_large.
async fn a25(db: &Db) -> Value {
    let distinct: i64 = Event::filter(Event::property_id.eq(1))
        .select(count_distinct(Event::path))
        .one(db)
        .await
        .unwrap();
    let first: Vec<String> = Event::filter(Event::property_id.eq(1))
        .select(Event::path)
        .distinct()
        .order_by(Event::path)
        .limit(5)
        .all(db)
        .await
        .unwrap();
    json!({"distinct": distinct, "first": first})
}

/// analytics.17 goal_conversion_rates.
async fn a17(db: &Db) -> Value {
    let goals: Vec<Goal> = Goal::filter(Goal::property_id.eq(1))
        .order_by(Goal::id)
        .all(db)
        .await
        .unwrap();
    let total = visits_in_r().count(db).await.unwrap();
    let mut out = Vec::new();
    for g in goals {
        let n = GoalConversion::filter(GoalConversion::goal_id.eq(*g.id.get()))
            .filter(GoalConversion::visit_id.in_query(visits_in_r().select(Visit::id)))
            .count(db)
            .await
            .unwrap();
        out.push(json!({"goal": g.display_name, "conversions": n, "visits": total}));
    }
    Value::Array(out)
}

/// analytics.18 promo_goal_like_escape: goal 4's pattern with `ESCAPE '\\'`.
async fn a18(db: &Db) -> Value {
    let pattern = Goal::filter(Goal::id.eq(Id::new(4)))
        .select(Goal::path_pattern)
        .first(db)
        .await
        .unwrap()
        .flatten()
        .unwrap();
    let q = || {
        Event::filter(Event::property_id.eq(1))
            .filter(Event::is_bot.eq(false))
            .filter(Event::name.eq("pageview"))
            .filter(Event::path.like(loco_orm::LikePattern::new(pattern.clone()).escape('\\')))
    };
    let n = q().count(db).await.unwrap();
    let paths: Vec<String> = q()
        .select(Event::path)
        .distinct()
        .order_by(Event::path)
        .all(db)
        .await
        .unwrap();
    json!({"pageviews": n, "paths": paths})
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

/// analytics.12 visit_gaps. The `LAG` is taken in the application (GAP deferred(window-functions)).
async fn a12(db: &Db) -> Value {
    let rows: Vec<(Id<Visit>, Timestamp)> = Visit::filter(Visit::visitor_id.eq(Id::new(1)))
        .select((Visit::id, Visit::started_at))
        .order_by((Visit::started_at.asc(), Visit::id.asc()))
        .all(db)
        .await
        .unwrap();
    let mut prev: Option<Timestamp> = None;
    let mut out = Vec::new();
    for (id, at) in rows {
        let gap = prev.map(|p| (at - p).num_microseconds().unwrap());
        out.push(json!({"visit_id": id.get(), "started_at": ts(at), "gap_us": gap}));
        prev = Some(at);
    }
    Value::Array(out)
}

/// analytics.26 float_roundtrip (visitors 1-6; the S.float.special shape rows are not seeded yet).
async fn a26(db: &Db) -> Value {
    let rows: Vec<(Id<Visitor>, Option<f64>)> = Visitor::filter(Visitor::id.lt(Id::new(7)))
        .select((Visitor::id, Visitor::screen_scale))
        .order_by(Visitor::id.asc())
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, f)| json!({"id": id.get(), "screen_scale": f}))
            .collect(),
    )
}

/// analytics.27 device_mix_with_nulls: visitors with a visit in R, by device and country known.
async fn a27(db: &Db) -> Value {
    let rows: Vec<(String, Option<String>, i64)> =
        Visitor::filter(Visitor::id.in_query(visits_in_r().select(Visit::visitor_id)))
            .group_by((Visitor::device, Visitor::country_code))
            .select((Visitor::device, Visitor::country_code, count()))
            .all(db)
            .await
            .unwrap();
    let order = ["desktop", "mobile", "tablet", "bot", "unknown"];
    let mut m: std::collections::BTreeMap<(usize, bool), i64> = Default::default();
    for (d, c, n) in rows {
        let di = order.iter().position(|x| *x == d).unwrap();
        *m.entry((di, c.is_some())).or_default() += n;
    }
    Value::Array(
        m.into_iter()
            .map(|((d, k), n)| json!({"device": order[d], "country_known": k, "visitors": n}))
            .collect(),
    )
}

/// analytics.28 latest_event_per_visitor. GAP deferred(window-functions): the
/// `ROW_NUMBER() OVER (PARTITION BY visitor_id ...)` pick is done in the application.
async fn a28(db: &Db) -> Value {
    let rows: Vec<(i64, Id<Event>, String)> = Event::filter(Event::property_id.eq(1))
        .select((Event::visitor_id, Event::id, Event::name))
        .order_by((
            Event::visitor_id.asc(),
            Event::occurred_at.desc(),
            Event::id.desc(),
        ))
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    let mut last = None;
    for (v, id, name) in rows {
        if last == Some(v) {
            continue;
        }
        last = Some(v);
        if out.len() < 20 {
            out.push(json!({"visitor_id": v, "event_id": id.get(), "name": name}));
        }
    }
    Value::Array(out)
}

//! Analytics steps (SPEC section 6). Typed loco-orm API throughout (D587); `raw::query` only where
//! loco has no typed form, each use carrying a `GAP` line (counts as `deferred(<feature>)`).
//! Slice 1: analytics.01 02 07 08 09 24 25 (step ids A01 ..).

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Event, Goal, GoalConversion, Rollup, Visit, Visitor};
use rust_decimal::{Decimal, RoundingStrategy};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A07", |db| Box::pin(a07(db))),
    ("A08", |db| Box::pin(a08(db))),
    ("A09", |db| Box::pin(a09(db))),
    ("A12", |db| Box::pin(a12(db))),
    ("A13", |db| Box::pin(a13(db))),
    ("A14", |db| Box::pin(a14(db))),
    ("A15", |db| Box::pin(a15(db))),
    ("A17", |db| Box::pin(a17(db))),
    ("A18", |db| Box::pin(a18(db))),
    ("A24", |db| Box::pin(a24(db))),
    ("A25", |db| Box::pin(a25(db))),
    ("A26", |db| Box::pin(a26(db))),
    ("A27", |db| Box::pin(a27(db))),
    ("A28", |db| Box::pin(a28(db))),
    ("A29", |db| Box::pin(a29(db))),
    ("A30", |db| Box::pin(a30(db))),
];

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

#[model(table = "ranked_paths")]
pub struct RankedPath {
    #[key]
    pub path: String,
    pub pageviews: i64,
    pub rnk: i64,
}

#[model(table = "latest_events")]
pub struct LatestEvent {
    #[key]
    pub event_id: Id<Event>,
    pub visitor_id: i64,
    pub name: String,
    pub rn: i64,
}

#[model(table = "dur_rows")]
pub struct DurRow {
    #[key]
    pub rn: i64,
    pub duration_s: i32,
}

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

/// analytics.02 pageviews_by_day: typed `date()` group-by (D941).
async fn a02(db: &Db) -> Value {
    let rows: Vec<(Date, i64, i64)> = events_in_r()
        .filter(Event::name.eq("pageview"))
        .group_by(date(Event::occurred_at))
        .select((
            date(Event::occurred_at),
            count(),
            count_distinct(Event::visitor_id),
        ))
        .order_by(date(Event::occurred_at))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(day, pv, vis)| json!({"day": day.to_string(), "pageviews": pv, "visitors": vis}))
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

/// analytics.12 visit_gaps: LAG over visitor 1's visits; the gap is computed in the application.
async fn a12(db: &Db) -> Value {
    let rows: Vec<(Id<Visit>, Timestamp, Option<Timestamp>)> = Visit::filter(Visit::visitor_id.eq(Id::new(1)))
        .select((
            Visit::id,
            Visit::started_at,
            lag(Visit::started_at).over(Window::new().order_by((Visit::started_at, Visit::id))),
        ))
        .order_by((Visit::started_at, Visit::id))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, at, prev)| {
                let gap = prev.map(|p| (at - p).num_microseconds().unwrap());
                json!({"visit_id": id.get(), "started_at": ts(&at), "gap_us": gap})
            })
            .collect(),
    )
}

/// analytics.13 running_revenue: `SUM(SUM(revenue)) OVER (ORDER BY day)`.
async fn a13(db: &Db) -> Value {
    let rows: Vec<(Date, Option<Decimal>, Option<Decimal>)> = events_in_r()
        .filter(Event::revenue.is_not_null())
        .group_by(date(Event::occurred_at))
        .select((
            date(Event::occurred_at),
            sum(Event::revenue),
            sum(sum(Event::revenue)).over(Window::new().order_by(date(Event::occurred_at))),
        ))
        .order_by(date(Event::occurred_at))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(d, r, run)| {
                json!({"day": d.to_string(),
                       "revenue": dec(r.unwrap_or_default(), 4),
                       "running": dec(run.unwrap_or_default(), 4)})
            })
            .collect(),
    )
}

/// analytics.14 page_rank_dense: DENSE_RANK over page counts, ranks <= 5 kept by a derived table.
async fn a14(db: &Db) -> Value {
    let ranked = Query::<RankedPath>::derived(
        events_in_r()
            .filter(Event::name.eq("pageview"))
            .group_by(Event::path)
            .select((
                Event::path.as_(RankedPath::path),
                count().as_(RankedPath::pageviews),
                dense_rank()
                    .over(Window::new().order_by(count().desc()))
                    .as_(RankedPath::rnk),
            )),
    );
    let rows: Vec<(String, i64, i64)> = ranked
        .filter(RankedPath::rnk.le(5))
        .order_by((RankedPath::rnk, RankedPath::path))
        .select((RankedPath::path, RankedPath::pageviews, RankedPath::rnk))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(p, n, r)| json!({"path": p, "pageviews": n, "rank": r}))
            .collect(),
    )
}

/// analytics.15 median_duration: ROW_NUMBER picks the middle row(s); the mean is in the app.
async fn a15(db: &Db) -> Value {
    let closed = || visits_in_r().filter(Visit::ended_at.is_not_null());
    let n = closed().count(db).await.unwrap() as i64;
    if n == 0 {
        return json!({"visits": 0, "median": null});
    }
    let mids = if n % 2 == 1 {
        vec![(n + 1) / 2]
    } else {
        vec![n / 2, n / 2 + 1]
    };
    let rows = Query::<DurRow>::derived(closed().select((
        row_number()
            .over(Window::new().order_by((Visit::duration_s, Visit::id)))
            .as_(DurRow::rn),
        coalesce(Visit::duration_s, 0).as_(DurRow::duration_s),
    )));
    let picked: Vec<i32> = rows
        .filter(DurRow::rn.in_list(mids.clone()))
        .order_by(DurRow::rn)
        .select(DurRow::duration_s)
        .all(db)
        .await
        .unwrap();
    let total: Decimal = picked.iter().map(|d| Decimal::from(*d)).sum();
    let median = total / Decimal::from(picked.len() as i64);
    json!({"visits": n, "median": dec(median, 1)})
}

/// analytics.26 float_roundtrip.
async fn a26(db: &Db) -> Value {
    let rows: Vec<(Id<Visitor>, Option<f64>)> = Visitor::filter(Visitor::id.le(Id::new(6)))
        .order_by(Visitor::id)
        .select((Visitor::id, Visitor::screen_scale))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, f)| json!({"id": id.get(), "screen_scale": f}))
            .collect(),
    )
}

/// analytics.27 device_mix_with_nulls: visitors with a visit in R by device and country known.
async fn a27(db: &Db) -> Value {
    let rows: Vec<(String, Option<bool>, i64)> = Visitor::filter(
        Visitor::id.in_query(visits_in_r().select(Visit::visitor_id)),
    )
    .group_by((Visitor::device, Visitor::country_code.is_not_null()))
    .select((
        Visitor::device,
        Visitor::country_code.is_not_null(),
        count(),
    ))
    .all(db)
    .await
    .unwrap();
    let order = ["desktop", "mobile", "tablet", "bot", "other"];
    let mut rows = rows;
    rows.sort_by_key(|(d, known, _)| (order.iter().position(|o| o == d).unwrap_or(99), known.unwrap_or(false)));
    Value::Array(
        rows.into_iter()
            .map(|(d, k, n)| json!({"device": d, "country_known": k.unwrap_or(false), "visitors": n}))
            .collect(),
    )
}

/// analytics.28 latest_event_per_visitor: ROW_NUMBER = 1 through a derived table.
async fn a28(db: &Db) -> Value {
    let latest = Query::<LatestEvent>::derived(Event::filter(Event::property_id.eq(1)).select((
        Event::id.as_(LatestEvent::event_id),
        Event::visitor_id.as_(LatestEvent::visitor_id),
        Event::name.as_(LatestEvent::name),
        row_number()
            .over(
                Window::new()
                    .partition_by(Event::visitor_id)
                    .order_by((Event::occurred_at.desc(), Event::id.desc())),
            )
            .as_(LatestEvent::rn),
    )));
    let rows: Vec<(i64, Id<Event>, String)> = latest
        .filter(LatestEvent::rn.eq(1))
        .order_by(LatestEvent::visitor_id)
        .limit(20)
        .select((LatestEvent::visitor_id, LatestEvent::event_id, LatestEvent::name))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(v, e, n)| json!({"visitor_id": v, "event_id": e.get(), "name": n}))
            .collect(),
    )
}

/// analytics.29 rollup_vs_raw: the 7 UTC days before NOW's day.
async fn a29(db: &Db) -> Value {
    let mut out = Vec::new();
    for back in (1..=7).rev() {
        let day = now().date_naive() - chrono::Duration::days(back);
        let rollup: Option<i64> = Rollup::filter(Rollup::property_id.eq(1))
            .filter(Rollup::day.eq(day))
            .filter(Rollup::metric.eq("pageviews"))
            .filter(Rollup::dimension.eq(""))
            .select(Rollup::value)
            .first(db)
            .await
            .unwrap();
        let raw = Event::filter(Event::property_id.eq(1))
            .filter(Event::is_bot.eq(false))
            .filter(Event::name.eq("pageview"))
            .filter(Event::occurred_on.eq(day))
            .count(db)
            .await
            .unwrap();
        out.push(json!({"day": day.to_string(), "rollup": rollup, "raw": raw}));
    }
    Value::Array(out)
}

/// analytics.30 visitors_by_ids_in_list: empty, single, over the bind limit, and uuid strings.
async fn a30(db: &Db) -> Value {
    let by_ids = |ids: Vec<i64>| async move {
        Visitor::filter(Visitor::id.in_list(ids.into_iter().map(Id::new).collect::<Vec<_>>()))
            .count(db)
            .await
            .unwrap()
    };
    let empty = by_ids(vec![]).await;
    let one = by_ids(vec![1]).await;
    let huge = by_ids((1..=100_000).collect()).await;
    let uuids: Vec<String> = (1..=300)
        .map(|k| format!("00000000-0000-4000-8000-{:012}", k))
        .collect();
    let by_uuid = Visitor::filter(Visitor::anonymous_id.in_list(uuids))
        .count(db)
        .await
        .unwrap();
    json!({"empty": empty, "one": one, "huge": huge, "by_uuid": by_uuid})
}

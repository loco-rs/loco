//! Analytics steps (SPEC section 6). Typed loco-orm API throughout (D587); `raw::query` only where
//! loco has no typed form, each use carrying a `GAP` line (counts as `deferred(<feature>)`).
//! Slice 1: analytics.01 02 07 08 09 24 25 (step ids A01 ..).

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{
    Event, FunnelStep, Goal, GoalConversion, ImportJob, Property, Rollup, Visit, Visitor,
};
use rust_decimal::{Decimal, RoundingStrategy};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A03", |db| Box::pin(a03(db))),
    ("A04", |db| Box::pin(a04(db))),
    ("A05", |db| Box::pin(a05(db))),
    ("A06", |db| Box::pin(a06(db))),
    ("A10", |db| Box::pin(a10(db))),
    ("A11", |db| Box::pin(a11(db))),
    ("A16", |db| Box::pin(a16(db))),
    ("A19", |db| Box::pin(a19(db))),
    ("A20", |db| Box::pin(a20(db))),
    ("A21", |db| Box::pin(a21(db))),
    ("A22", |db| Box::pin(a22(db))),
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
    ("A23", |db| Box::pin(a23(db))),
    ("A24", |db| Box::pin(a24(db))),
    ("A25", |db| Box::pin(a25(db))),
    ("A26", |db| Box::pin(a26(db))),
    ("A27", |db| Box::pin(a27(db))),
    ("A28", |db| Box::pin(a28(db))),
    ("A29", |db| Box::pin(a29(db))),
    ("A30", |db| Box::pin(a30(db))),
    ("A32", |db| Box::pin(a32(db))),
    ("A33", |db| Box::pin(a33(db))),
    ("A34", |db| Box::pin(a34(db))),
    ("A35", |db| Box::pin(a35(db))),
    ("A38", |db| Box::pin(a38(db))),
    ("A39", |db| Box::pin(a39(db))),
    ("A36", |db| Box::pin(a36(db))),
    ("A37", |db| Box::pin(a37(db))),
    ("A40", |db| Box::pin(a40(db))),
    ("A41", |db| Box::pin(a41(db))),
    ("A42", |db| Box::pin(a42(db))),
    ("A31", |db| Box::pin(a31(db))),
    ("A43", |db| Box::pin(a43(db))),
    ("A44", |db| Box::pin(a44(db))),
    ("A45", |db| Box::pin(a45(db))),
    ("A46", |db| Box::pin(a46(db))),
    ("A47", |db| Box::pin(a47(db))),
    ("A48", |db| Box::pin(a48(db))),
    ("A49", |db| Box::pin(a49(db))),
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

#[model(table_name = "ranked_paths")]
pub struct RankedPath {
    #[primary_key]
    pub path: String,
    pub pageviews: i64,
    pub rnk: i64,
}

#[model(table_name = "latest_events")]
pub struct LatestEvent {
    #[primary_key]
    pub event_id: Id<Event>,
    pub visitor_id: Id<Visitor>,
    pub name: String,
    pub rn: i64,
}

#[model(table_name = "dup_rows")]
pub struct DupRow {
    #[primary_key]
    pub event_id: Id<Event>,
    pub visit_id: Id<Visit>,
    pub occurred_on: Date,
    pub rn: i64,
}

#[model(table_name = "dur_rows")]
pub struct DurRow {
    #[primary_key]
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
async fn a01(_db: &impl Executor) -> Value {
    let pageviews = events_in_r()
        .filter(Event::name.eq("pageview"))
        .count()
        .await
        .unwrap();
    let (visits, visitors): (i64, i64) = events_in_r()
        .select((
            count_distinct(Event::visit_id),
            count_distinct(Event::visitor_id),
        ))
        .one()
        .await
        .unwrap();
    let bounced = visits_in_r()
        .filter(Visit::bounced.eq(true))
        .count()
        .await
        .unwrap();
    let closed = visits_in_r()
        .filter(Visit::ended_at.is_not_null())
        .count()
        .await
        .unwrap();
    json!({"pageviews": pageviews, "visits": visits, "visitors": visitors,
           "bounced": bounced, "visits_closed": closed})
}

/// analytics.02 pageviews_by_day: typed `date()` group-by (D941).
async fn a02(_db: &Db) -> Value {
    let rows: Vec<(Date, i64, i64)> = events_in_r()
        .filter(Event::name.eq("pageview"))
        .group(date(Event::occurred_at))
        .select((
            date(Event::occurred_at),
            count(),
            count_distinct(Event::visitor_id),
        ))
        .order(date(Event::occurred_at))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(day, pv, vis)| json!({"day": day.to_string(), "pageviews": pv, "visitors": vis}))
            .collect(),
    )
}

/// analytics.07 top_pages.
async fn a07(_db: &Db) -> Value {
    let rows: Vec<(String, i64, i64)> = events_in_r()
        .filter(Event::name.eq("pageview"))
        .group(Event::path)
        .select((Event::path, count(), count_distinct(Event::visitor_id)))
        .order((count().desc(), Event::path.asc()))
        .limit(10)
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(p, pv, v)| json!({"path": p, "pageviews": pv, "visitors": v}))
            .collect(),
    )
}

/// analytics.08 top_referrers.
async fn a08(_db: &Db) -> Value {
    let rows: Vec<(Option<String>, i64)> = visits_in_r()
        .group(Visit::referrer_host)
        .select((Visit::referrer_host, count()))
        .order((count().desc(), Visit::referrer_host.asc().nulls_first()))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(h, n)| json!({"source": h.unwrap_or_else(|| "(direct)".into()), "visits": n}))
            .collect(),
    )
}

/// analytics.09 utm_breakdown.
async fn a09(_db: &Db) -> Value {
    type UtmRow = (Option<String>, Option<String>, Option<String>, i64);
    let rows: Vec<UtmRow> = visits_in_r()
        .group((Visit::utm_source, Visit::utm_medium, Visit::utm_campaign))
        .select((
            Visit::utm_source,
            Visit::utm_medium,
            Visit::utm_campaign,
            count(),
        ))
        .order((
            count().desc(),
            Visit::utm_source.asc().nulls_first(),
            Visit::utm_medium.asc().nulls_first(),
            Visit::utm_campaign.asc().nulls_first(),
        ))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(s, m, c, n)| json!({"source": s, "medium": m, "campaign": c, "visits": n}))
            .collect(),
    )
}

/// analytics.23 json_property_filter: events whose `properties` has a string value for a key;
/// the dotted key `a.b` is one key (D945 `json_text`).
async fn a23(_db: &Db) -> Value {
    let plan = Event::filter(json_text(Event::properties, "plan").eq("pro"))
        .count()
        .await
        .unwrap();
    let dotted = Event::filter(json_text(Event::properties, "a.b").eq("pro"))
        .count()
        .await
        .unwrap();
    json!({"plan": plan, "dotted": dotted})
}

/// analytics.24 exists_and_count.
async fn a24(db: &Db) -> Value {
    async fn one(_db: &Db, property: i64) -> Value {
        let any = Event::filter(Event::property_id.eq(property))
            .exists()
            .await
            .unwrap();
        let capped = Event::filter(Event::property_id.eq(property))
            .limit(1001)
            .count()
            .await
            .unwrap();
        json!({"any": any, "capped_count": capped})
    }
    json!({"p4": one(db, 4).await, "p1": one(db, 1).await})
}

/// analytics.25 distinct_paths_large.
async fn a25(_db: &Db) -> Value {
    let distinct: i64 = Event::filter(Event::property_id.eq(1))
        .select(count_distinct(Event::path))
        .one()
        .await
        .unwrap();
    let first: Vec<String> = Event::filter(Event::property_id.eq(1))
        .select(Event::path)
        .distinct()
        .order(Event::path)
        .limit(5)
        .all()
        .await
        .unwrap();
    json!({"distinct": distinct, "first": first})
}

/// analytics.17 goal_conversion_rates.
async fn a17(_db: &Db) -> Value {
    let goals: Vec<Goal> = Goal::filter(Goal::property_id.eq(1))
        .order(Goal::id)
        .all()
        .await
        .unwrap();
    let total = visits_in_r().count().await.unwrap();
    let mut out = Vec::new();
    for g in goals {
        let n = GoalConversion::filter(GoalConversion::goal_id.eq(*g.id.get()))
            .filter(GoalConversion::visit_id.in_query(visits_in_r().select(Visit::id)))
            .count()
            .await
            .unwrap();
        out.push(json!({"goal": g.display_name, "conversions": n, "visits": total}));
    }
    Value::Array(out)
}

/// analytics.18 promo_goal_like_escape: goal 4's pattern with `ESCAPE '\\'`.
async fn a18(_db: &Db) -> Value {
    let pattern = Goal::filter(Goal::id.eq(Id::new(4)))
        .select(Goal::path_pattern)
        .first()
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
    let n = q().count().await.unwrap();
    let paths: Vec<String> = q()
        .select(Event::path)
        .distinct()
        .order(Event::path)
        .all()
        .await
        .unwrap();
    json!({"pageviews": n, "paths": paths})
}

/// analytics.12 visit_gaps: LAG over visitor 1's visits; the gap is computed in the application.
async fn a12(_db: &Db) -> Value {
    let rows: Vec<(Id<Visit>, Timestamp, Option<Timestamp>)> =
        Visit::filter(Visit::visitor_id.eq(Id::new(1)))
            .select((
                Visit::id,
                Visit::started_at,
                lag(Visit::started_at).over(Window::new().order((Visit::started_at, Visit::id))),
            ))
            .order((Visit::started_at, Visit::id))
            .all()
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
async fn a13(_db: &Db) -> Value {
    let rows: Vec<(Date, Option<Decimal>, Option<Decimal>)> = events_in_r()
        .filter(Event::revenue.is_not_null())
        .group(date(Event::occurred_at))
        .select((
            date(Event::occurred_at),
            sum(Event::revenue),
            sum(sum(Event::revenue)).over(Window::new().order(date(Event::occurred_at))),
        ))
        .order(date(Event::occurred_at))
        .all()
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
async fn a14(_db: &Db) -> Value {
    let ranked = Query::<RankedPath>::derived(
        events_in_r()
            .filter(Event::name.eq("pageview"))
            .group(Event::path)
            .select((
                Event::path.as_(RankedPath::path),
                count().as_(RankedPath::pageviews),
                dense_rank()
                    .over(Window::new().order(count().desc()))
                    .as_(RankedPath::rnk),
            )),
    );
    let rows: Vec<(String, i64, i64)> = ranked
        .filter(RankedPath::rnk.le(5))
        .order((RankedPath::rnk, RankedPath::path))
        .select((RankedPath::path, RankedPath::pageviews, RankedPath::rnk))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(p, n, r)| json!({"path": p, "pageviews": n, "rank": r}))
            .collect(),
    )
}

/// analytics.15 median_duration: ROW_NUMBER picks the middle row(s); the mean is in the app.
async fn a15(_db: &Db) -> Value {
    let closed = || visits_in_r().filter(Visit::ended_at.is_not_null());
    let n = closed().count().await.unwrap() as i64;
    if n == 0 {
        return json!({"visits": 0, "median": null});
    }
    let mids = if n % 2 == 1 {
        vec![(n + 1) / 2]
    } else {
        vec![n / 2, n / 2 + 1]
    };
    let rows = Query::<DurRow>::derived(
        closed().select((
            row_number()
                .over(Window::new().order((Visit::duration_s, Visit::id)))
                .as_(DurRow::rn),
            coalesce(Visit::duration_s, 0).as_(DurRow::duration_s),
        )),
    );
    let picked: Vec<i32> = rows
        .filter(DurRow::rn.in_list(mids.clone()))
        .order(DurRow::rn)
        .select(DurRow::duration_s)
        .all()
        .await
        .unwrap();
    let total: Decimal = picked.iter().map(|d| Decimal::from(*d)).sum();
    let median = total / Decimal::from(picked.len() as i64);
    json!({"visits": n, "median": dec(median, 1)})
}

/// analytics.26 float_roundtrip.
async fn a26(_db: &Db) -> Value {
    let rows: Vec<(Id<Visitor>, Option<f64>)> = Visitor::filter(Visitor::id.le(Id::new(6)))
        .order(Visitor::id)
        .select((Visitor::id, Visitor::screen_scale))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, f)| json!({"id": id.get(), "screen_scale": f}))
            .collect(),
    )
}

/// analytics.27 device_mix_with_nulls: visitors with a visit in R by device and country known.
async fn a27(_db: &Db) -> Value {
    let rows: Vec<(String, Option<bool>, i64)> =
        Visitor::filter(Visitor::id.in_query(visits_in_r().select(Visit::visitor_id)))
            .group((Visitor::device, Visitor::country_code.is_not_null()))
            .select((
                Visitor::device,
                Visitor::country_code.is_not_null(),
                count(),
            ))
            .all()
            .await
            .unwrap();
    let order = ["desktop", "mobile", "tablet", "bot", "other"];
    let mut rows = rows;
    rows.sort_by_key(|(d, known, _)| {
        (
            order.iter().position(|o| o == d).unwrap_or(99),
            known.unwrap_or(false),
        )
    });
    Value::Array(
        rows.into_iter()
            .map(|(d, k, n)| json!({"device": d, "country_known": k.unwrap_or(false), "visitors": n}))
            .collect(),
    )
}

/// analytics.28 latest_event_per_visitor: ROW_NUMBER = 1 through a derived table.
async fn a28(_db: &Db) -> Value {
    let latest = Query::<LatestEvent>::derived(
        Event::filter(Event::property_id.eq(1)).select((
            Event::id.as_(LatestEvent::event_id),
            Event::visitor_id.as_(LatestEvent::visitor_id),
            Event::name.as_(LatestEvent::name),
            row_number()
                .over(
                    Window::new()
                        .partition_by(Event::visitor_id)
                        .order((Event::occurred_at.desc(), Event::id.desc())),
                )
                .as_(LatestEvent::rn),
        )),
    );
    let rows: Vec<(Id<Visitor>, Id<Event>, String)> = latest
        .filter(LatestEvent::rn.eq(1))
        .order(LatestEvent::visitor_id)
        .limit(20)
        .select((
            LatestEvent::visitor_id,
            LatestEvent::event_id,
            LatestEvent::name,
        ))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(v, e, n)| json!({"visitor_id": v.get(), "event_id": e.get(), "name": n}))
            .collect(),
    )
}

/// analytics.29 rollup_vs_raw: the 7 UTC days before NOW's day.
async fn a29(_db: &Db) -> Value {
    let mut out = Vec::new();
    for back in (1..=7).rev() {
        let day = now().date_naive() - chrono::Duration::days(back);
        let rollup: Option<i64> = Rollup::filter(Rollup::property_id.eq(1))
            .filter(Rollup::day.eq(day))
            .filter(Rollup::metric.eq("pageviews"))
            .filter(Rollup::dimension.eq(""))
            .select(Rollup::value)
            .first()
            .await
            .unwrap();
        let raw = Event::filter(Event::property_id.eq(1))
            .filter(Event::is_bot.eq(false))
            .filter(Event::name.eq("pageview"))
            .filter(Event::occurred_on.eq(day))
            .count()
            .await
            .unwrap();
        out.push(json!({"day": day.to_string(), "rollup": rollup, "raw": raw}));
    }
    Value::Array(out)
}

/// analytics.30 visitors_by_ids_in_list: empty, single, over the bind limit, and uuid strings.
async fn a30(_db: &Db) -> Value {
    let by_ids = |ids: Vec<i64>| async move {
        Visitor::filter(Visitor::id.in_list(ids.into_iter().map(Id::new).collect::<Vec<_>>()))
            .count()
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
        .count()
        .await
        .unwrap();
    json!({"empty": empty, "one": one, "huge": huge, "by_uuid": by_uuid})
}

/// analytics.05 local_day_buckets. America/Los_Angeles bounds are fixed in UTC (no tz crate):
/// 2024-11-02 and 11-03 start at 07:00Z (PDT, -7); 2024-11-03 ends at 08:00Z next day (PST, -8),
/// so it lasts 25 hours.
async fn a05(_db: &Db) -> Value {
    let days = [
        ("2024-11-02", (2024, 11, 2, 7), (2024, 11, 3, 7)),
        ("2024-11-03", (2024, 11, 3, 7), (2024, 11, 4, 8)),
        ("2024-11-04", (2024, 11, 4, 8), (2024, 11, 5, 8)),
    ];
    let at = |(y, m, d, h): (i32, u32, u32, u32)| Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap();
    let mut out = Vec::new();
    for (day, start, end) in days {
        let (start, end) = (at(start), at(end));
        let n = Event::filter(Event::property_id.eq(1))
            .filter(Event::is_bot.eq(false))
            .filter(Event::name.eq("pageview"))
            .filter(Event::occurred_at.ge(start))
            .filter(Event::occurred_at.lt(end))
            .count()
            .await
            .unwrap();
        out.push(
            json!({"local_day": day, "utc_start": ts(&start), "utc_end": ts(&end), "pageviews": n}),
        );
    }
    Value::Array(out)
}

/// analytics.10 first_touch_attribution.
async fn a10(_db: &Db) -> Value {
    let convs: Vec<(Id<Visit>, Option<Decimal>)> =
        GoalConversion::filter(GoalConversion::goal_id.eq(2))
            .filter(GoalConversion::converted_at.ge(r_start()))
            .filter(GoalConversion::converted_at.lt(now()))
            .select((GoalConversion::visit_id, GoalConversion::revenue))
            .all()
            .await
            .unwrap();
    let ids: Vec<Id<Visit>> = convs.iter().map(|c| c.0).collect();
    let visitor_of: Vec<(Id<Visit>, Id<Visitor>)> = Visit::filter(Visit::id.in_list(ids))
        .select((Visit::id, Visit::visitor_id))
        .all()
        .await
        .unwrap();
    let visitors: Vec<Id<Visitor>> = visitor_of.iter().map(|v| v.1).collect();
    let firsts: Vec<(Id<Visitor>, Option<String>)> =
        Visit::filter(Visit::visitor_id.in_list(visitors))
            .select((Visit::visitor_id, Visit::referrer_host))
            .order((Visit::started_at, Visit::id))
            .all()
            .await
            .unwrap();
    let mut first: std::collections::HashMap<i64, Option<String>> = Default::default();
    for (v, host) in firsts {
        first.entry(*v.get()).or_insert(host);
    }
    let mut groups: std::collections::BTreeMap<Option<String>, (i64, Decimal)> = Default::default();
    for (visit, revenue) in convs {
        let visitor = *visitor_of.iter().find(|v| v.0 == visit).unwrap().1.get();
        let g = groups.entry(first[&visitor].clone()).or_default();
        g.0 += 1;
        g.1 += revenue.unwrap_or_default();
    }
    let mut rows: Vec<_> = groups.into_iter().collect();
    rows.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then_with(|| a.0.cmp(&b.0)));
    Value::Array(
        rows.into_iter()
            .map(|(source, (n, rev))| json!({"source": source, "conversions": n, "revenue": dec(rev, 4)}))
            .collect(),
    )
}

/// analytics.11 retention_cohorts.
async fn a11(_db: &Db) -> Value {
    let month = |y: i32, m: u32| {
        Utc.with_ymd_and_hms(y + (m as i32 - 1) / 12, (m - 1) % 12 + 1, 1, 0, 0, 0)
            .unwrap()
    };
    let mut out = Vec::new();
    for m in [10u32, 11, 12] {
        let (start, end) = (month(2024, m), month(2024, m + 1));
        let cohort = || {
            Visitor::filter(Visitor::property_id.eq(1))
                .filter(Visitor::first_seen_at.ge(start))
                .filter(Visitor::first_seen_at.lt(end))
        };
        let size = cohort().count().await.unwrap();
        let mut ret = Vec::new();
        for k in [1u32, 2] {
            let (a, b) = (month(2024, m + k), month(2024, m + k + 1));
            if b > now() {
                ret.push(Value::Null);
                continue;
            }
            let later = Visit::filter(Visit::property_id.eq(1))
                .filter(Visit::started_at.ge(a))
                .filter(Visit::started_at.lt(b))
                .select(Visit::visitor_id);
            ret.push(json!(cohort()
                .filter(Visitor::id.in_query(later))
                .count()
                .await
                .unwrap()));
        }
        out.push(
            json!({"cohort": format!("2024-{m:02}"), "size": size, "m1": ret[0], "m2": ret[1]}),
        );
    }
    Value::Array(out)
}

/// analytics.16 funnel_conversion.
async fn a16(_db: &Db) -> Value {
    use crate::schema::{Funnel, FunnelStep};
    let window = Funnel::filter(Funnel::id.eq(Id::new(1)))
        .select(Funnel::window_minutes)
        .first()
        .await
        .unwrap()
        .unwrap();
    let steps: Vec<(i32, i64)> = FunnelStep::filter(FunnelStep::funnel_id.eq(1))
        .select((FunnelStep::position, FunnelStep::goal_id))
        .order(FunnelStep::position)
        .all()
        .await
        .unwrap();
    let mut prev: Option<std::collections::HashMap<i64, Timestamp>> = None;
    let mut first: std::collections::HashMap<i64, Timestamp> = Default::default();
    let mut out = Vec::new();
    for (position, goal_id) in steps {
        let (kind, pattern, name, display): (String, Option<String>, Option<String>, String) =
            Goal::filter(Goal::id.eq(Id::new(goal_id)))
                .select((
                    Goal::kind,
                    Goal::path_pattern,
                    Goal::event_name,
                    Goal::display_name,
                ))
                .one()
                .await
                .unwrap();
        let q = if kind == "pageview" {
            events_in_r()
                .filter(Event::name.eq("pageview"))
                .filter(Event::path.like(loco_orm::LikePattern::new(pattern.unwrap()).escape('\\')))
        } else {
            events_in_r().filter(Event::name.eq(name.unwrap()))
        };
        let times: Vec<(Id<Visit>, Option<Timestamp>)> = q
            .group(Event::visit_id)
            .select((Event::visit_id, min(Event::occurred_at)))
            .all()
            .await
            .unwrap();
        let times: std::collections::HashMap<i64, Timestamp> = times
            .into_iter()
            .filter_map(|(v, t)| t.map(|t| (*v.get(), t)))
            .collect();
        let reached: std::collections::HashMap<i64, Timestamp> = match &prev {
            None => {
                first = times.clone();
                times
            }
            Some(p) => times
                .into_iter()
                .filter(|(v, t)| {
                    p.get(v).is_some_and(|pt| {
                        t >= pt
                            && (*t - first[v]).num_microseconds().unwrap()
                                <= window as i64 * 60_000_000
                    })
                })
                .collect(),
        };
        out.push(json!({"position": position, "goal": display, "visits": reached.len()}));
        prev = Some(reached);
    }
    Value::Array(out)
}

/// analytics.19 batch_scan_revenue. The 5 s per-statement timeout is typed in loco-orm
/// (`ConnectOptions::statement_timeout` / `TxOptions::statement_timeout`, `Error::StatementTimeout`,
/// tests in kpi15_faults.rs); it is PostgreSQL only and `Error::Unsupported` on SQLite, which has
/// no per-statement timeout (Rails' SQLite adapter has none either), so this SQLite run sets none.
/// The scan is batched by `in_batches`.
async fn a19(db: &Db) -> Value {
    let mut rows = 0i64;
    let mut revenue = Decimal::ZERO;
    let mut value_int = 0i128;
    Event::filter(Event::property_id.eq(1))
        .batch_size(10_000)
        .in_batches()
        .each_record(|e| {
            rows += 1;
            revenue += e.revenue.unwrap_or_default();
            value_int += e.value_int.unwrap_or(0) as i128;
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    json!({"rows": rows, "revenue_sum": dec(revenue, 4), "value_int_sum": value_int.to_string()})
}

/// analytics.20 stream_export_digest.
/// Object keys sorted at every depth: the export digest is defined over sorted JSON (CONVENTIONS section 3),
/// while `Json<Value>` keeps insertion order (D1036).
fn deep_sort(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<_> = m.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), deep_sort(&m[k])))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(deep_sort).collect()),
        other => other.clone(),
    }
}

async fn a20(db: &Db) -> Value {
    use sha2::{Digest, Sha256};
    fn o<T>(v: &Option<T>, f: impl Fn(&T) -> String) -> String {
        v.as_ref().map_or("\\N".to_string(), f)
    }
    let mut hasher = Sha256::new();
    let mut rows = 0i64;
    Event::filter(Event::property_id.eq(1))
        .batch_size(10_000)
        .in_batches()
        .each_record(|e| {
            rows += 1;
            let s = |v: &String| v.clone();
            let n = |v: &i16| v.to_string();
            let cols = [
                e.id.get().to_string(),
                e.property_id.to_string(),
                e.visit_id.get().to_string(),
                e.visitor_id.get().to_string(),
                e.name.clone(),
                ts(&e.occurred_at),
                e.occurred_on.format("%Y-%m-%d").to_string(),
                ts(&e.received_at),
                e.path.clone(),
                o(&e.query_string, s),
                o(&e.title, s),
                o(&e.referrer_url, s),
                o(&e.referrer_host, s),
                o(&e.utm_source, s),
                o(&e.utm_medium, s),
                o(&e.utm_campaign, s),
                o(&e.country_code, s),
                e.device.clone(),
                o(&e.browser, s),
                o(&e.browser_version, s),
                o(&e.os, s),
                o(&e.os_version, s),
                o(&e.screen_width, n),
                o(&e.screen_height, n),
                o(&e.viewport_width, n),
                o(&e.duration_ms, |v| v.to_string()),
                o(&e.scroll_depth, n),
                o(&e.revenue, |v| dec(*v, 4)),
                o(&e.value_int, |v| v.to_string()),
                o(&e.properties, |v| {
                    serde_json::to_string(&deep_sort(&v.0)).unwrap()
                }),
                e.is_bot.to_string(),
            ];
            hasher.update(cols.join("\t").as_bytes());
            hasher.update(b"\n");
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    json!({"rows": rows, "sha256": digest})
}

/// analytics.21 replica_dashboard: analytics.01 on the replica executor.
async fn a21(db: &Db) -> Value {
    a01(&db.replica()).await
}

/// Path of the SQLite file under test, set by `main` (steps take only a `&Db`).
pub static DB_PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// analytics.22 replica_write_rejected. SPEC: a typed write on the replica is refused with
/// `read_only`. The Ruby step uses `while_preventing_writes`, so this does too (a SQLite file
/// opened `mode=ro` is `StatementInvalid` in Rails, not `ReadOnlyError`).
async fn a22(db: &Db) -> Value {
    let t = now();
    let r = Event::new()
        .set(Event::property_id, 1)
        .set(Event::visit_id, Id::new(1))
        .set(Event::visitor_id, Id::new(1))
        .set(Event::name, "pageview")
        .set(Event::occurred_at, t)
        .set(Event::occurred_on, t.date_naive())
        .set(Event::received_at, t)
        .set(Event::path, "/replica")
        .set(Event::device, "desktop")
        .set(Event::is_bot, false);
    let r = r.create().on(&db.preventing_writes()).await;
    json!({"error": r.unwrap_err().label()})
}

/// One row of the generated day series (a recursive CTE shape).
#[model(table_name = "day_series", primary_key = none)]
pub struct DaySeries {
    pub day: Date,
}

/// analytics.03 gap_filled_series: a typed recursive CTE generates the days (`add_days`, D948),
/// LEFT JOINed to the events with the filters in the ON clause; empty days give 0.
async fn a03(_db: &Db) -> Value {
    let days = Query::<DaySeries>::recursive_cte(select(val(r_start().date_naive())), |d| {
        d.filter(DaySeries::day.lt(now().date_naive()))
            .select(add_days(DaySeries::day, 1))
    });
    let rows: Vec<(Date, i64, i64)> = days
        .left_join_on::<Event, _, _>(
            date(Event::occurred_at).eq(DaySeries::day)
                & Event::property_id.eq(1)
                & Event::is_bot.eq(false)
                & Event::name.eq("pageview")
                & Event::occurred_at.ge(r_start())
                & Event::occurred_at.lt(now()),
        )
        .order(DaySeries::day)
        .group(DaySeries::day)
        .select((
            DaySeries::day,
            count_of(Event::id),
            count_distinct(Event::visitor_id),
        ))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(d, pv, v)| json!({"day": d.to_string(), "pageviews": pv, "visitors": v}))
            .collect(),
    )
}

/// analytics.04 hourly_buckets: grouped by UTC day and hour (`date_trunc` hour bucket).
async fn a04(_db: &Db) -> Value {
    let from = Utc.with_ymd_and_hms(2024, 12, 31, 0, 0, 0).unwrap();
    let rows: Vec<(Timestamp, i64)> = Event::filter(Event::property_id.eq(1))
        .filter(Event::is_bot.eq(false))
        .filter(Event::occurred_at.ge(from))
        .filter(Event::occurred_at.lt(now()))
        .group(date_trunc(TruncUnit::Hour, Event::occurred_at))
        .select((date_trunc(TruncUnit::Hour, Event::occurred_at), count()))
        .order(date_trunc(TruncUnit::Hour, Event::occurred_at))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(h, n)| json!({"hour": ts(&h), "events": n}))
            .collect(),
    )
}

/// analytics.06 iso_week_buckets. The week is computed in the application (the SPEC allows it):
/// pageviews are counted per UTC day in SQL, then folded into ISO weeks.
async fn a06(_db: &Db) -> Value {
    let from = Utc.with_ymd_and_hms(2024, 12, 16, 0, 0, 0).unwrap();
    let to = Utc.with_ymd_and_hms(2025, 1, 6, 0, 0, 0).unwrap();
    let rows: Vec<(Date, i64)> = Event::filter(Event::property_id.eq(1))
        .filter(Event::is_bot.eq(false))
        .filter(Event::name.eq("pageview"))
        .filter(Event::occurred_at.ge(from))
        .filter(Event::occurred_at.lt(to))
        .group(date(Event::occurred_at))
        .select((date(Event::occurred_at), count()))
        .all()
        .await
        .unwrap();
    let mut weeks: std::collections::BTreeMap<String, i64> = Default::default();
    for (d, n) in rows {
        *weeks.entry(d.format("%G-W%V").to_string()).or_default() += n;
    }
    Value::Array(
        weeks
            .into_iter()
            .map(|(w, n)| json!({"week": w, "pageviews": n}))
            .collect(),
    )
}

// ------------------------------------------------------------------ writes

type E = loco_orm::Error;

fn anon(k: i64) -> String {
    format!("00000000-0000-4000-8000-{:012}", k)
}

fn day_of(s: &str) -> Date {
    s.parse().unwrap()
}

/// Run `f(0..n)` as `n` tasks released together by a barrier, each retried on contention.
/// Tasks share one thread (`LocalSet`); the database work still overlaps on the pool.
async fn concurrently<T, F, Fut>(n: usize, f: F) -> Vec<Result<T, E>>
where
    T: 'static,
    F: Fn(usize) -> Fut + Clone + 'static,
    Fut: Future<Output = Result<T, E>> + 'static,
{
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async move {
            let barrier = std::rc::Rc::new(tokio::sync::Barrier::new(n));
            let handles: Vec<_> = (0..n)
                .map(|k| {
                    let b = barrier.clone();
                    let f = f.clone();
                    tokio::task::spawn_local(async move {
                        b.wait().await;
                        let mut tries = 0;
                        loop {
                            match f(k).await {
                                Err(e)
                                    if tries < 3
                                        && matches!(
                                            e.label(),
                                            "deadlock"
                                                | "serialization_failure"
                                                | "lock_timeout"
                                                | "statement_timeout"
                                        ) =>
                                {
                                    tries += 1;
                                }
                                r => return r,
                            }
                        }
                    })
                })
                .collect();
            let mut out = Vec::new();
            for h in handles {
                out.push(h.await.expect("task"));
            }
            out
        })
        .await
}

/// Rebuild property 1's rollups of one UTC day (A33, A48, A49): delete the day, then
/// `INSERT .. SELECT` the metrics from its non-bot events. Returns (deleted, inserted).
async fn rebuild_day(tx: &Transaction<'_>, day: Date) -> Result<(u64, u64), E> {
    let deleted = Rollup::filter(Rollup::property_id.eq(1))
        .filter(Rollup::day.eq(day))
        .delete_all()
        .on(tx)
        .await?;
    let base = || {
        Event::filter(Event::property_id.eq(1))
            .filter(Event::is_bot.eq(false))
            .filter(Event::occurred_on.eq(day))
    };
    let cols = (
        Rollup::property_id,
        Rollup::day,
        Rollup::metric,
        Rollup::dimension,
        Rollup::value,
    );
    let mut inserted = 0;
    // An aggregate with no GROUP BY returns one row even over nothing: only insert a total that exists.
    if base()
        .filter(Event::name.eq("pageview"))
        .exists()
        .on(tx)
        .await?
    {
        inserted += Rollup::insert_select(
            cols,
            base().filter(Event::name.eq("pageview")).select((
                val(1i64),
                val(day),
                val("pageviews".to_string()),
                val(String::new()),
                count(),
            )),
        )
        .run()
        .on(tx)
        .await?;
    }
    inserted += Rollup::insert_select(
        cols,
        base()
            .filter(Event::name.eq("pageview"))
            .group(Event::path)
            .select((
                val(1i64),
                val(day),
                val("pageviews".to_string()),
                concat(("path:", Event::path)),
                count(),
            )),
    )
    .run()
    .on(tx)
    .await?;
    // Revenue is scaled by 10^4 into an integer exactly, so it is summed as decimals here.
    let rev: Vec<(String, Option<Decimal>)> = base()
        .filter(Event::revenue.is_not_null())
        .select((Event::path, Event::revenue))
        .all()
        .on(tx)
        .await?;
    if !rev.is_empty() {
        let scaled = |d: Decimal| {
            (d * Decimal::from(10_000))
                .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
                .to_string()
                .parse::<i64>()
                .unwrap()
        };
        let mut by_path: std::collections::BTreeMap<String, Decimal> = Default::default();
        let mut total = Decimal::ZERO;
        for (path, r) in rev {
            let r = r.unwrap_or_default();
            total += r;
            *by_path.entry(format!("path:{path}")).or_default() += r;
        }
        let mut rows = vec![Rollup::new()
            .set(Rollup::property_id, 1)
            .set(Rollup::day, day)
            .set(Rollup::metric, "revenue")
            .set(Rollup::dimension, "")
            .set(Rollup::value, scaled(total))];
        for (dim, r) in by_path {
            rows.push(
                Rollup::new()
                    .set(Rollup::property_id, 1)
                    .set(Rollup::day, day)
                    .set(Rollup::metric, "revenue")
                    .set(Rollup::dimension, dim)
                    .set(Rollup::value, scaled(r)),
            );
        }
        inserted += Rollup::insert_all(rows).run().on(tx).await?;
    }
    if base().exists().on(tx).await? {
        inserted += Rollup::insert_select(
            cols,
            base().select((
                val(1i64),
                val(day),
                val("visits".to_string()),
                val(String::new()),
                count_distinct(Event::visit_id),
            )),
        )
        .run()
        .on(tx)
        .await?;
        inserted += Rollup::insert_select(
            cols,
            base().select((
                val(1i64),
                val(day),
                val("visitors".to_string()),
                val(String::new()),
                count_distinct(Event::visitor_id),
            )),
        )
        .run()
        .on(tx)
        .await?;
    }
    Ok((deleted, inserted))
}

async fn bump(_db: &Db, day: Date, metric: &str, dim: &str, by: i64) -> Result<(), E> {
    Rollup::upsert(
        Rollup::new()
            .set(Rollup::property_id, 1)
            .set(Rollup::day, day)
            .set(Rollup::metric, metric)
            .set(Rollup::dimension, dim)
            .set(Rollup::value, by),
    )
    .on_conflict((
        Rollup::property_id,
        Rollup::day,
        Rollup::metric,
        Rollup::dimension,
    ))
    .set(Rollup::value, Rollup::value + excluded(Rollup::value))
    .run()
    .await?;
    Ok(())
}

async fn rollup_value(_db: &Db, day: Date, metric: &str, dim: &str) -> Option<i64> {
    Rollup::filter(Rollup::property_id.eq(1))
        .filter(Rollup::day.eq(day))
        .filter(Rollup::metric.eq(metric))
        .filter(Rollup::dimension.eq(dim))
        .select(Rollup::value)
        .first()
        .await
        .unwrap()
}

/// analytics.32 visitor_upsert.
async fn a32(_db: &Db) -> Value {
    let ids: Vec<String> = (1..=20).map(anon).collect();
    let existing = Visitor::filter(Visitor::property_id.eq(1))
        .filter(Visitor::anonymous_id.in_list(ids.clone()))
        .count()
        .await
        .unwrap() as i64;
    let rows: Vec<_> = ids
        .into_iter()
        .map(|a| {
            Visitor::new()
                .set(Visitor::property_id, 1)
                .set(Visitor::anonymous_id, a)
                .set(Visitor::first_seen_at, now())
                .set(Visitor::last_seen_at, now())
                .set(Visitor::device, "unknown")
                .set(Visitor::visits_count, 0)
        })
        .collect();
    Visitor::upsert_all(rows)
        .on_conflict((Visitor::property_id, Visitor::anonymous_id))
        .set(
            Visitor::last_seen_at,
            greatest(Visitor::last_seen_at, now()),
        )
        .run()
        .await
        .unwrap();
    json!({"inserted": 20 - existing, "updated": existing})
}

/// analytics.33 rollup_rebuild_day.
async fn a33(db: &Db) -> Value {
    let (d, i) = db
        .transaction(async |tx| rebuild_day(tx, day_of("2024-12-31")).await)
        .await
        .unwrap();
    json!({"deleted": d, "inserted": i})
}

/// analytics.34 rollup_incremental_upsert.
async fn a34(db: &Db) -> Value {
    let d = day_of("2024-12-31");
    bump(db, d, "pageviews", "", 5).await.unwrap();
    json!({"value": rollup_value(db, d, "pageviews", "").await})
}

/// analytics.35 concurrent_rollup_upsert.
async fn a35(db: &Db) -> Value {
    let d = day_of("2025-01-01");
    let dbc = db.clone();
    let results = concurrently(8, move |_| {
        let db = dbc.clone();
        async move { bump(&db, d, "pageviews", "path:/new", 1).await }
    })
    .await;
    for r in results {
        r.unwrap();
    }
    json!({"value": rollup_value(db, d, "pageviews", "path:/new").await})
}

/// Backfill goal `goal_id`'s conversions (A38, A39): delete is the caller's; `INSERT .. SELECT` the
/// first matching non-bot event per visit that has no conversion of the goal yet (`NOT EXISTS`).
async fn backfill_goal(tx: &Transaction<'_>, goal_id: i64) -> Result<u64, E> {
    let (pattern,): (Option<String>,) = Goal::filter(Goal::id.eq(Id::new(goal_id)))
        .select((Goal::path_pattern,))
        .one()
        .on(tx)
        .await?;
    let pattern = pattern.expect("pageview goal");
    let missing = not_exists(
        GoalConversion::filter(GoalConversion::goal_id.eq(goal_id))
            .correlate::<Event>()
            .filter(GoalConversion::visit_id.eq(Event::visit_id)),
    );
    GoalConversion::insert_select(
        (
            GoalConversion::goal_id,
            GoalConversion::visit_id,
            GoalConversion::converted_at,
            GoalConversion::revenue,
        ),
        Event::filter(Event::property_id.eq(1))
            .filter(Event::is_bot.eq(false))
            .filter(Event::name.eq("pageview"))
            .filter(Event::path.like(loco_orm::LikePattern::new(pattern).escape('\\')))
            .filter(missing)
            .order(Event::visit_id)
            .group(Event::visit_id)
            .select((
                val(goal_id),
                Event::visit_id,
                coalesce(min(Event::occurred_at), now()),
                null::<Decimal>(),
            )),
    )
    .run()
    .on(tx)
    .await
}

/// analytics.38 goal_backfill.
async fn a38(db: &Db) -> Value {
    let n = db
        .transaction(async |tx| {
            GoalConversion::filter(GoalConversion::goal_id.eq(3))
                .delete_all()
                .await?;
            backfill_goal(tx, 3).await
        })
        .await
        .unwrap();
    json!({"inserted": n})
}

/// analytics.39 concurrent_goal_backfill: two tasks; a `unique_violation` retries once.
async fn a39(db: &Db) -> Value {
    GoalConversion::filter(GoalConversion::goal_id.eq(3))
        .delete_all()
        .await
        .unwrap();
    let dbc = db.clone();
    let results = concurrently(2, move |_| {
        let db = dbc.clone();
        async move {
            let mut tries = 0;
            loop {
                match db.transaction(async |tx| backfill_goal(tx, 3).await).await {
                    Err(e) if e.label() == "unique_violation" && tries < 1 => tries += 1,
                    r => return r,
                }
            }
        }
    })
    .await;
    for r in results {
        r.unwrap();
    }
    let rows = GoalConversion::filter(GoalConversion::goal_id.eq(3))
        .count()
        .await
        .unwrap();
    json!({"rows": rows})
}

/// analytics.43 merge_visitor_identity: visitor 3 into visitor 2.
async fn a43(db: &Db) -> Value {
    let (visits, events, count) = db
        .transaction(async |_tx| {
            let seen: Vec<(Timestamp, Timestamp)> =
                Visitor::filter(Visitor::id.in_list([Id::new(2), Id::new(3)]))
                    .select((Visitor::first_seen_at, Visitor::last_seen_at))
                    .all()
                    .await?;
            let first = seen.iter().map(|s| s.0).min().unwrap();
            let last = seen.iter().map(|s| s.1).max().unwrap();
            let visits = Visit::filter(Visit::visitor_id.eq(Id::new(3)))
                .change()
                .set(Visit::visitor_id, Id::new(2))
                .update_all()
                .await?;
            let events = Event::filter(Event::visitor_id.eq(Id::new(3)))
                .change()
                .set(Event::visitor_id, Id::new(2))
                .update_all()
                .await?;
            let count = Visit::filter(Visit::visitor_id.eq(Id::new(2)))
                .count()
                .await? as i64;
            Visitor::filter(Visitor::id.eq(Id::new(2)))
                .change()
                .set(Visitor::first_seen_at, first)
                .set(Visitor::last_seen_at, last)
                .set(Visitor::visits_count, count as i32)
                .update_all()
                .await?;
            Visitor::filter(Visitor::id.eq(Id::new(3)))
                .delete_all()
                .await?;
            Ok::<_, E>((visits, events, count))
        })
        .await
        .unwrap();
    json!({"visits_moved": visits, "events_moved": events, "visits_count": count})
}

/// analytics.44 delete_property_manual_cascade: property 3.
async fn a44(db: &Db) -> Value {
    let (events, visitors) = db
        .transaction(async |_tx| {
            let events = Event::filter(Event::property_id.eq(3)).count().await? as i64;
            let visitors = Visitor::filter(Visitor::property_id.eq(3)).count().await? as i64;
            loop {
                let ids: Vec<Id<Event>> = Event::filter(Event::property_id.eq(3))
                    .order(Event::id)
                    .limit(5000)
                    .select(Event::id)
                    .all()
                    .await?;
                if ids.is_empty() {
                    break;
                }
                Event::filter(Event::id.in_list(ids)).delete_all().await?;
            }
            Property::filter(Property::id.eq(Id::new(3)))
                .delete_all()
                .await?;
            Ok::<_, E>((events, visitors))
        })
        .await
        .unwrap();
    json!({"events_deleted": events, "visitors_deleted": visitors})
}

async fn funnel_steps(_db: &Db) -> Value {
    let rows: Vec<(i32, i64)> = FunnelStep::filter(FunnelStep::funnel_id.eq(1))
        .order(FunnelStep::position)
        .select((FunnelStep::position, FunnelStep::goal_id))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(p, g)| json!({"position": p, "goal_id": g}))
            .collect(),
    )
}

/// analytics.45 funnel_reorder: step ids `[3, 1, 2]` through negative positions.
async fn a45(db: &Db) -> Value {
    db.transaction(async |_tx| {
        FunnelStep::filter(FunnelStep::funnel_id.eq(1))
            .change()
            .set(FunnelStep::position, val(0i32) - FunnelStep::position)
            .update_all()
            .await?;
        for (i, id) in [3i64, 1, 2].into_iter().enumerate() {
            FunnelStep::filter(FunnelStep::id.eq(Id::new(id)))
                .change()
                .set(FunnelStep::position, i as i32 + 1)
                .update_all()
                .await?;
        }
        Ok::<_, E>(())
    })
    .await
    .unwrap();
    funnel_steps(db).await
}

/// analytics.46 funnel_insert_step: goal 5 at position 2, shifting from the highest position.
async fn a46(db: &Db) -> Value {
    db.transaction(async |_tx| {
        let steps: Vec<(Id<FunnelStep>, i32)> = FunnelStep::filter(FunnelStep::funnel_id.eq(1))
            .filter(FunnelStep::position.ge(2))
            .order(FunnelStep::position.desc())
            .select((FunnelStep::id, FunnelStep::position))
            .all()
            .await?;
        for (id, position) in steps {
            FunnelStep::filter(FunnelStep::id.eq(id))
                .change()
                .set(FunnelStep::position, position + 1)
                .update_all()
                .await?;
        }
        FunnelStep::new()
            .set(FunnelStep::funnel_id, 1)
            .set(FunnelStep::position, 2)
            .set(FunnelStep::goal_id, 5)
            .create()
            .await?;
        Ok::<_, E>(())
    })
    .await
    .unwrap();
    funnel_steps(db).await
}

/// analytics.47 ingest_float_specials: NaN and +inf are rejected before the database.
async fn a47(_db: &Db) -> Value {
    let mut out = Vec::new();
    for v in [f64::NAN, f64::INFINITY, 1e-320] {
        // The application's own rule (SPEC): non-finite floats never reach the database.
        if !v.is_finite() {
            out.push(json!({"error": "validation"}));
            continue;
        }
        let r = Visitor::filter(Visitor::id.eq(Id::new(1)))
            .change()
            .set(Visitor::screen_scale, Some(v))
            .update_all()
            .await;
        out.push(match r {
            Err(e) => json!({"error": e.label()}),
            Ok(_) => {
                let stored: Option<f64> = Visitor::filter(Visitor::id.eq(Id::new(1)))
                    .select(Visitor::screen_scale)
                    .one()
                    .await
                    .unwrap();
                json!({"screen_scale": stored})
            }
        });
    }
    Value::Array(out)
}

/// analytics.36 close_stale_visits: one UPDATE closes open visits whose last event is over 30 minutes
/// before NOW; `ended_at` is the correlated MAX, `duration_s` the whole seconds since the start.
async fn a36(_db: &Db) -> Value {
    let last_event = || {
        Event::query()
            .correlate::<Visit>()
            .filter(Event::visit_id.eq(Visit::id))
            .scalar(max(Event::occurred_at))
    };
    let cutoff = now() - chrono::Duration::minutes(30);
    let closed = Visit::filter(Visit::ended_at.is_null())
        .filter(last_event().lt(cutoff))
        .change()
        .set(Visit::ended_at, last_event())
        .set(
            Visit::duration_s,
            cast::<i32, _>(seconds_between(last_event(), Visit::started_at)),
        )
        .set(
            Visit::bounced,
            case()
                .when(
                    Visit::pageviews.eq(1) & Visit::events_count.eq(1),
                    val(true),
                )
                .otherwise(false),
        )
        .update_all()
        .await
        .unwrap();
    json!({"closed": closed})
}

/// analytics.37 retention_purge: per property with retention, batches of 5,000 events by id (one
/// transaction each), then visits left without events, their visitors' counters, and old rollups.
async fn a37(db: &Db) -> Value {
    let (mut events, mut visits, mut rollups, mut batches) = (0u64, 0u64, 0u64, 0i64);
    for (property, days) in [(2i64, 365i64), (3, 30)] {
        let cutoff = now() - chrono::Duration::days(days);
        loop {
            let ids: Vec<Id<Event>> = Event::filter(Event::property_id.eq(property))
                .filter(Event::occurred_at.lt(cutoff))
                .order(Event::id)
                .limit(5000)
                .select(Event::id)
                .all()
                .await
                .unwrap();
            if ids.is_empty() {
                break;
            }
            events += db
                .transaction(async |_tx| {
                    let n = Event::filter(Event::id.in_list(ids)).delete_all().await?;
                    Ok::<_, E>(n)
                })
                .await
                .unwrap();
            batches += 1;
        }
        visits += Visit::filter(Visit::property_id.eq(property))
            .filter(not_exists(
                Event::query()
                    .correlate::<Visit>()
                    .filter(Event::visit_id.eq(Visit::id)),
            ))
            .delete_all()
            .await
            .unwrap();
        Visitor::filter(Visitor::property_id.eq(property))
            .change()
            .set(
                Visitor::visits_count,
                coalesce_of(
                    cast::<i32, _>(
                        Visit::query()
                            .correlate::<Visitor>()
                            .filter(Visit::visitor_id.eq(Visitor::id))
                            .scalar(count()),
                    ),
                    val(0i32),
                ),
            )
            .update_all()
            .await
            .unwrap();
        rollups += Rollup::filter(Rollup::property_id.eq(property))
            .filter(Rollup::day.lt(cutoff.date_naive()))
            .delete_all()
            .await
            .unwrap();
    }
    json!({"events_deleted": events, "visits_deleted": visits, "rollups_deleted": rollups, "batches": batches})
}

/// analytics.48 bulk_device_update: 300 anonymous ids become bots, their events are flagged and the
/// affected past days' rollups rebuilt.
/// One import chunk (rows `from..=to`): a visit and a pageview per row, then the job's cursor and
/// row count, all in the caller's transaction. A `screen_width` that does not fit `smallint` is
/// the client's `out_of_range` (CONVENTIONS section 7).
enum ImportErr {
    Db(E),
    OutOfRange,
}

impl From<E> for ImportErr {
    fn from(e: E) -> Self {
        Self::Db(e)
    }
}

async fn import_chunk(
    tx: &Transaction<'_>,
    from: i64,
    to: i64,
    bad_row: Option<i64>,
) -> Result<(), ImportErr> {
    for r in from..=to {
        let at = Utc.with_ymd_and_hms(2024, 11, 1, 0, 0, 0).unwrap() + chrono::Duration::minutes(r);
        let width = if bad_row == Some(r) { 40000i64 } else { 1280 };
        let width = i16::try_from(width).map_err(|_| ImportErr::OutOfRange)?;
        let path = format!("/imp/{r}");
        let visit = Visit::new()
            .set(Visit::property_id, 2)
            .set(Visit::visitor_id, Id::<Visitor>::new(5))
            .set(Visit::started_at, at)
            .set(Visit::landing_path, path.clone())
            .set(Visit::pageviews, 1)
            .set(Visit::events_count, 1)
            .set(Visit::revenue, Decimal::ZERO)
            .create()
            .on(tx)
            .await?;
        Event::new()
            .set(Event::property_id, 2)
            .set(Event::visit_id, visit.id)
            .set(Event::visitor_id, Id::<Visitor>::new(5))
            .set(Event::name, "pageview")
            .set(Event::occurred_at, at)
            .set(Event::occurred_on, at.date_naive())
            .set(Event::received_at, at)
            .set(Event::path, path)
            .set(Event::device, "desktop")
            .set(Event::screen_width, Some(width))
            .set(Event::is_bot, false)
            .create()
            .on(tx)
            .await?;
    }
    ImportJob::filter(ImportJob::id.eq(Id::new(2)))
        .change()
        .set(ImportJob::cursor, Some(to.to_string()))
        .set(
            ImportJob::imported_rows,
            ImportJob::imported_rows + (to - from + 1) as i32,
        )
        .update_all()
        .on(tx)
        .await?;
    Ok(())
}

async fn import_run(db: &Db, bad_row: Option<i64>) -> Result<i64, (i64, String)> {
    let mut chunks = 0;
    for from in (4001..10000).step_by(1000) {
        let to = from + 999;
        let n = to / 1000;
        let r = db
            .transaction(async |tx| import_chunk(tx, from, to, bad_row).await)
            .await;
        match r {
            Ok(()) => chunks += 1,
            Err(ImportErr::OutOfRange) => return Err((n, "out_of_range".to_string())),
            Err(ImportErr::Db(e)) => panic!("{e}"),
        }
    }
    Ok(chunks)
}

async fn a40(db: &Db) -> Value {
    let chunks = import_run(db, None).await.unwrap();
    ImportJob::filter(ImportJob::id.eq(Id::new(2)))
        .change()
        .set(ImportJob::status, "completed")
        .set(ImportJob::finished_at, Some(now()))
        .update_all()
        .await
        .unwrap();
    let job = ImportJob::find(Id::new(2)).await.unwrap();
    json!({"chunks": chunks, "imported_rows": job.imported_rows, "status": job.status})
}

async fn a41(db: &Db) -> Value {
    if let Err((n, label)) = import_run(db, Some(7500)).await {
        ImportJob::filter(ImportJob::id.eq(Id::new(2)))
            .change()
            .set(ImportJob::status, "failed")
            .set(ImportJob::error, Some(format!("chunk {n}: {label}")))
            .update_all()
            .await
            .unwrap();
    }
    let job = ImportJob::find(Id::new(2)).await.unwrap();
    json!({"status": job.status, "cursor": job.cursor, "imported_rows": job.imported_rows, "error": job.error})
}

/// analytics.42: five events in one transaction, each in its own savepoint. Event 3 (index 2)
/// carries `value_int = 2^63` and event 4 (index 3) `scroll_depth = 32768`; the client range
/// check rejects both and the savepoint rolls the attempt back.
async fn a42(db: &Db) -> Value {
    let (inserted, errors) = db
        .transaction(async |tx| {
            let at = now();
            let visit = Visit::new()
                .set(Visit::property_id, 2)
                .set(Visit::visitor_id, Id::<Visitor>::new(5))
                .set(Visit::started_at, at)
                .set(Visit::landing_path, "/sp/0")
                .set(Visit::pageviews, 0)
                .set(Visit::events_count, 0)
                .set(Visit::revenue, Decimal::ZERO)
                .create()
                .await?;
            let (mut inserted, mut errors) = (0i64, Vec::new());
            for i in 0..5usize {
                let r = tx
                    .transaction(async |_sp| {
                        let value_int = if i == 2 {
                            i64::try_from(1i128 << 63)
                        } else {
                            Ok(i as i64)
                        };
                        let scroll = if i == 3 {
                            i16::try_from(32768i32)
                        } else {
                            Ok(10 * i as i16)
                        };
                        let (Ok(value_int), Ok(scroll)) = (value_int, scroll) else {
                            return Err(ImportErr::OutOfRange);
                        };
                        Event::new()
                            .set(Event::property_id, 2)
                            .set(Event::visit_id, visit.id)
                            .set(Event::visitor_id, Id::<Visitor>::new(5))
                            .set(Event::name, "pageview")
                            .set(Event::occurred_at, at)
                            .set(Event::occurred_on, at.date_naive())
                            .set(Event::received_at, at)
                            .set(Event::path, format!("/sp/{i}"))
                            .set(Event::device, "desktop")
                            .set(Event::value_int, Some(value_int))
                            .set(Event::scroll_depth, Some(scroll))
                            .set(Event::is_bot, false)
                            .create()
                            .await?;
                        Ok::<_, ImportErr>(())
                    })
                    .await;
                match r {
                    Ok(()) => inserted += 1,
                    Err(ImportErr::OutOfRange) => {
                        errors.push(json!({"index": i, "error": "out_of_range"}))
                    }
                    Err(ImportErr::Db(e)) => return Err(e),
                }
            }
            Visit::filter(Visit::id.eq(visit.id))
                .change()
                .set(Visit::events_count, inserted as i32)
                .set(Visit::pageviews, inserted as i32)
                .update_all()
                .await?;
            Ok::<_, E>((inserted, errors))
        })
        .await
        .unwrap();
    json!({"inserted": inserted, "errors": errors})
}

/// analytics.31 ingest_batch: 1,000 events for property 1 sessionised per SPEC 2.11, inserted in
/// chunks of 500, counters moved with SQL increments, all in one transaction.
async fn a31(db: &Db) -> Value {
    struct Ev {
        visit: Id<Visit>,
        visitor: i64,
        at: Timestamp,
        purchase: bool,
        path: String,
        revenue: Option<Decimal>,
    }
    let out = db
        .transaction(async |_tx| {
            let end = now();
            // per visitor: the open visit its next event may join, and that visit's last event
            let mut open: std::collections::BTreeMap<i64, Option<(Id<Visit>, Timestamp)>> =
                Default::default();
            for v in 1..=3i64 {
                let latest = Visit::filter(Visit::visitor_id.eq(Id::<Visitor>::new(v)))
                    .order((Visit::started_at.desc(), Visit::id.desc()))
                    .first()
                    .await?;
                let state = match latest {
                    Some(visit) if visit.ended_at.is_none() => {
                        let last: Option<Timestamp> = Event::filter(Event::visit_id.eq(visit.id))
                            .select(max(Event::occurred_at))
                            .first()
                            .await?
                            .flatten();
                        last.map(|t| (visit.id, t))
                    }
                    _ => None,
                };
                open.insert(v, state);
            }
            let mut evs: Vec<Ev> = Vec::new();
            let mut new_visits: std::collections::BTreeMap<i64, i32> = Default::default();
            for k in 0..1000i64 {
                let visitor = 1 + k % 3;
                let at = end - chrono::Duration::seconds(1000 - k);
                let purchase = k % 50 == 0;
                let path = format!("/p/{}", k % 37);
                let joined = match open[&visitor] {
                    Some((id, last)) if at - last <= chrono::Duration::minutes(30) => Some(id),
                    _ => None,
                };
                let visit = if let Some(id) = joined {
                    id
                } else {
                    let v = Visit::new()
                        .set(Visit::property_id, 1)
                        .set(Visit::visitor_id, Id::<Visitor>::new(visitor))
                        .set(Visit::started_at, at)
                        .set(Visit::landing_path, path.clone())
                        .set(Visit::pageviews, 0)
                        .set(Visit::events_count, 0)
                        .set(Visit::revenue, Decimal::ZERO)
                        .create()
                        .await?;
                    *new_visits.entry(visitor).or_default() += 1;
                    v.id
                };
                open.insert(visitor, Some((visit, at)));
                evs.push(Ev {
                    visit,
                    visitor,
                    at,
                    purchase,
                    path,
                    revenue: purchase.then(|| Decimal::new(k, 4)),
                });
            }
            let mut inserted = 0u64;
            for chunk in evs.chunks(500) {
                let rows: Vec<_> = chunk
                    .iter()
                    .map(|e| {
                        Event::new()
                            .set(Event::property_id, 1)
                            .set(Event::visit_id, e.visit)
                            .set(Event::visitor_id, Id::<Visitor>::new(e.visitor))
                            .set(
                                Event::name,
                                if e.purchase { "purchase" } else { "pageview" },
                            )
                            .set(Event::occurred_at, e.at)
                            .set(Event::occurred_on, e.at.date_naive())
                            .set(Event::received_at, e.at)
                            .set(Event::path, e.path.clone())
                            .set(Event::device, "desktop")
                            .set(Event::revenue, e.revenue)
                            .set(Event::is_bot, false)
                    })
                    .collect();
                inserted += Event::insert_all(rows).run().await?;
            }
            // visit counters, revenue: SQL increments per touched visit
            let mut per_visit: std::collections::BTreeMap<i64, (i32, i32, Decimal)> =
                Default::default();
            for e in &evs {
                let c = per_visit.entry(*e.visit.get()).or_default();
                c.0 += i32::from(!e.purchase);
                c.1 += 1;
                c.2 += e.revenue.unwrap_or_default();
            }
            for (id, (pv, n, rev)) in &per_visit {
                Visit::filter(Visit::id.eq(Id::<Visit>::new(*id)))
                    .change()
                    .set(Visit::pageviews, Visit::pageviews + *pv)
                    .set(Visit::events_count, Visit::events_count + *n)
                    .set(Visit::revenue, Visit::revenue + *rev)
                    .update_all()
                    .await?;
            }
            for v in 1..=3i64 {
                let latest = evs
                    .iter()
                    .filter(|e| e.visitor == v)
                    .map(|e| e.at)
                    .max()
                    .unwrap();
                Visitor::filter(Visitor::id.eq(Id::<Visitor>::new(v)))
                    .change()
                    .set(
                        Visitor::visits_count,
                        Visitor::visits_count + new_visits.get(&v).copied().unwrap_or(0),
                    )
                    .set(Visitor::last_seen_at, latest)
                    .update_all()
                    .await?;
            }
            Ok::<_, E>(json!({
                "inserted": inserted,
                "new_visits": new_visits.values().sum::<i32>(),
                "touched_visits": per_visit.len(),
            }))
        })
        .await;
    out.unwrap()
}

async fn a48(db: &Db) -> Value {
    let ids: Vec<String> = (1..=300).map(anon).collect();
    let (visitors, events, days) = db
        .transaction(async |tx| {
            let chosen = || {
                Visitor::filter(Visitor::property_id.eq(1))
                    .filter(Visitor::anonymous_id.in_list(ids.clone()))
            };
            let theirs = || {
                Event::filter(Event::property_id.eq(1))
                    .filter(Event::visitor_id.in_query(chosen().select(Visitor::id)))
            };
            let days: Vec<Date> = theirs()
                .filter(Event::is_bot.eq(false))
                .filter(Event::occurred_on.lt(day_of("2025-01-01")))
                .order(Event::occurred_on)
                .group(Event::occurred_on)
                .select(Event::occurred_on)
                .all()
                .await?;
            let visitors = chosen()
                .change()
                .set(Visitor::device, "bot")
                .update_all()
                .await?;
            let events = theirs()
                .change()
                .set(Event::is_bot, true)
                .update_all()
                .await?;
            for d in &days {
                rebuild_day(tx, *d).await?;
            }
            Ok::<_, E>((visitors, events, days.len()))
        })
        .await
        .unwrap();
    json!({"visitors": visitors, "events": events, "days_rebuilt": days})
}

/// analytics.49 dedupe_events: a retrying client inserted four events twice; keep the lowest id.
async fn a49(db: &Db) -> Value {
    let (deleted, fixed, days) = db
        .transaction(async |tx| {
            let originals: Vec<Event> = Event::filter(Event::property_id.eq(1))
                .filter(Event::is_bot.eq(false))
                .filter(Event::occurred_on.lt(day_of("2025-01-01")))
                .order(Event::id)
                .limit(4)
                .all()
                .await?;
            for e in &originals {
                Event::new()
                    .set(Event::property_id, e.property_id)
                    .set(Event::visit_id, e.visit_id)
                    .set(Event::visitor_id, e.visitor_id)
                    .set(Event::name, e.name.clone())
                    .set(Event::occurred_at, e.occurred_at)
                    .set(Event::occurred_on, e.occurred_on)
                    .set(Event::received_at, e.received_at)
                    .set(Event::path, e.path.clone())
                    .set(Event::device, e.device.clone())
                    .set(Event::is_bot, false)
                    .create()
                    .await?;
                // the retrying client also counted the duplicate on its visit
                Visit::filter(Visit::id.eq(e.visit_id))
                    .change()
                    .set(Visit::events_count, Visit::events_count + 1)
                    .set(
                        Visit::pageviews,
                        Visit::pageviews + i32::from(e.name == "pageview"),
                    )
                    .update_all()
                    .await?;
            }
            let ranked = Query::<DupRow>::derived(
                Event::filter(Event::property_id.eq(1)).select((
                    Event::id.as_(DupRow::event_id),
                    Event::visit_id.as_(DupRow::visit_id),
                    Event::occurred_on.as_(DupRow::occurred_on),
                    row_number()
                        .over(
                            Window::new()
                                .partition_by((
                                    Event::visit_id,
                                    Event::name,
                                    Event::path,
                                    Event::occurred_at,
                                ))
                                .order(Event::id.asc()),
                        )
                        .as_(DupRow::rn),
                )),
            );
            let dups: Vec<(Id<Event>, Id<Visit>, Date)> = ranked
                .filter(DupRow::rn.gt(1))
                .order(DupRow::event_id)
                .select((DupRow::event_id, DupRow::visit_id, DupRow::occurred_on))
                .all()
                .await?;
            let deleted =
                Event::filter(Event::id.in_list(dups.iter().map(|d| d.0).collect::<Vec<_>>()))
                    .delete_all()
                    .await?;
            let visits: std::collections::BTreeSet<i64> = dups.iter().map(|d| *d.1.get()).collect();
            for v in &visits {
                let events_count = Event::filter(Event::visit_id.eq(Id::new(*v)))
                    .count()
                    .await? as i32;
                let pageviews = Event::filter(Event::visit_id.eq(Id::new(*v)))
                    .filter(Event::name.eq("pageview"))
                    .count()
                    .await? as i32;
                Visit::filter(Visit::id.eq(Id::new(*v)))
                    .change()
                    .set(Visit::events_count, events_count)
                    .set(Visit::pageviews, pageviews)
                    .update_all()
                    .await?;
            }
            let days: std::collections::BTreeSet<Date> = dups
                .iter()
                .map(|d| d.2)
                .filter(|d| *d < day_of("2025-01-01"))
                .collect();
            for d in &days {
                rebuild_day(tx, *d).await?;
            }
            Ok::<_, E>((deleted, visits.len(), days.len()))
        })
        .await
        .unwrap();
    json!({"deleted": deleted, "visits_fixed": fixed, "days_rebuilt": days})
}

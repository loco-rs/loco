//! Geodata steps GD01..GD17. Portable steps run on both dialects; the `sites` steps need PostgreSQL and
//! print `{"n_a":"sqlite"}` on SQLite.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::JsonPath;
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::{Kind, Mood, Region, Site};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("GD01", |db| Box::pin(gd01(db))),
    ("GD02", |db| Box::pin(gd02(db))),
    ("GD03", |db| Box::pin(gd03(db))),
    ("GD04", |db| Box::pin(gd04(db))),
    ("GD05", |db| Box::pin(gd05(db))),
    ("GD06", |db| Box::pin(gd06(db))),
    ("GD07", |db| Box::pin(gd07(db))),
    ("GD08", |db| Box::pin(gd08(db))),
    ("GD09", |db| Box::pin(gd09(db))),
    ("GD10", |db| Box::pin(gd10(db))),
    ("GD11", |db| Box::pin(gd11(db))),
    ("GD12", |db| Box::pin(gd12(db))),
    ("GD13", |db| Box::pin(gd13(db))),
    ("GD14", |db| Box::pin(gd14(db))),
    ("GD15", |db| Box::pin(gd15(db))),
    ("GD16", |db| Box::pin(gd16(db))),
    ("GD17", |db| Box::pin(gd17(db))),
];

pub fn now() -> Timestamp {
    "2026-12-10T00:00:00Z".parse().unwrap()
}

fn is_pg(db: &Db) -> bool {
    db.dialect() == Dialect::Postgres
}

fn n_a() -> Value {
    json!({"n_a": "sqlite"})
}

fn kind_s(k: &Kind) -> &'static str {
    match k {
        Kind::City => "city",
        Kind::Park => "park",
        Kind::Lake => "lake",
        Kind::Peak => "peak",
    }
}

fn mood_s(m: &Mood) -> &'static str {
    match m {
        Mood::Calm => "calm",
        Mood::Busy => "busy",
        Mood::Closed => "closed",
    }
}

fn net_s(i: &Inet) -> String {
    format!("{}/{}", i.addr, i.prefix)
}

fn inet(s: &str) -> Inet {
    s.parse().unwrap()
}

fn cidr(s: &str) -> Cidr {
    s.parse().unwrap()
}

fn uuid(s: &str) -> Uuid {
    s.parse().unwrap()
}

fn ids<T>(v: &[Id<T>]) -> Vec<i64> {
    v.iter().map(|i| i.into_inner()).collect()
}

async fn site_ids(db: &Db, c: Cond<Site>) -> Vec<i64> {
    let v: Vec<Id<Site>> = Site::filter(c)
        .order(Site::id)
        .select(Site::id)
        .all(db)
        .await
        .unwrap();
    ids(&v)
}

/// GD01: add four regions; count per kind.
async fn gd01(db: &Db) -> Value {
    for (name, kind, pop, meta) in [
        (
            "Greenmoor",
            Kind::Park,
            0,
            json!({"tier": "silver", "rank": 3}),
        ),
        (
            "Hollow Lake",
            Kind::Lake,
            40,
            json!({"tier": "gold", "rank": 4}),
        ),
        ("Iron Hill", Kind::Peak, 5, json!({"tier": "bronze"})),
        (
            "Jadeport",
            Kind::City,
            210000,
            json!({"tier": "gold", "rank": 1}),
        ),
    ] {
        Region::new()
            .set(Region::name, name)
            .set(Region::kind, kind)
            .set(Region::pop, pop)
            .set(Region::meta, Some(Json(meta)))
            .create(db)
            .await
            .unwrap();
    }
    let rows: Vec<(Kind, i64)> = Region::query()
        .group(Region::kind)
        .select((Region::kind, count()))
        .order(Region::kind)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(k, n)| json!([kind_s(k), n]))
        .collect::<Vec<_>>())
}

/// GD02: group by kind having count > 1.
async fn gd02(db: &Db) -> Value {
    let rows: Vec<(Kind, i64, Option<i64>)> = Region::query()
        .group(Region::kind)
        .having(count().gt(1))
        .select((Region::kind, count(), sum(Region::pop)))
        .order(Region::kind)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(k, n, s)| json!([kind_s(k), n, s]))
        .collect::<Vec<_>>())
}

/// GD03: pluck name and population for a band; distinct kinds.
async fn gd03(db: &Db) -> Value {
    let band: Vec<(String, i32)> = Region::filter(Region::pop.between(10, 100000))
        .order((Region::pop.desc(), Region::name.asc()))
        .select((Region::name, Region::pop))
        .all(db)
        .await
        .unwrap();
    let kinds: Vec<Kind> = Region::query()
        .distinct()
        .select(Region::kind)
        .order(Region::kind)
        .all(db)
        .await
        .unwrap();
    json!({"band": band.iter().map(|(n, p)| json!([n, p])).collect::<Vec<_>>(),
           "kinds": kinds.iter().map(kind_s).collect::<Vec<_>>()})
}

/// GD04: calculations.
async fn gd04(db: &Db) -> Value {
    let q = || Region::query();
    let total: Option<i64> = q().sum(Region::pop, db).await.unwrap();
    let lo: Option<i32> = q().minimum(Region::pop, db).await.unwrap();
    let hi: Option<i32> = q().maximum(Region::pop, db).await.unwrap();
    let (avg, kinds): (Option<Decimal>, i64) = q()
        .select((
            loco_orm::expr::avg_decimal(Region::pop),
            loco_orm::expr::count_distinct(Region::kind),
        ))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"sum": total, "min": lo, "max": hi, "avg": avg.map(|a| format!("{:.2}", a.round_dp(2))), "kinds": kinds})
}

/// GD05: JSON text and number at a key.
async fn gd05(db: &Db) -> Value {
    let names = |c: Cond<Region>| async move {
        let v: Vec<String> = Region::filter(c)
            .order(Region::id)
            .select(Region::name)
            .all(db)
            .await
            .unwrap();
        v
    };
    let gold = names(Region::meta.text_at(&["tier"]).eq("gold")).await;
    let ranked = names(Region::meta.number_at(&["rank"]).ge(3.0)).await;
    let untiered = names(Region::meta.text_at(&["tier"]).is_null()).await;
    json!({"gold": gold, "rank_ge_3": ranked, "untiered": untiered})
}

fn site_row(s: &Site) -> Value {
    json!({"id": s.id.into_inner(), "region": s.region_id.into_inner(), "label": s.label,
           "tags": s.tags, "scores": s.scores, "addr": net_s(&s.addr), "net": s.net.to_string(),
           "token": s.token.to_string(), "attrs": s.attrs.0, "mood": mood_s(&s.mood)})
}

/// GD06: PG: insert six sites; read back.
async fn gd06(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    type GeoRow = (
        i64,
        &'static str,
        &'static [&'static str],
        &'static [i32],
        &'static str,
        &'static str,
        &'static str,
        Value,
        Mood,
    );
    let rows: [GeoRow; 6] = [
        (
            1,
            "gate",
            &["entry", "ticket"],
            &[3, 5],
            "10.1.2.7",
            "10.1.2.0/24",
            "00000000-0000-4000-8000-000000000003",
            json!({"tier": "gold", "open": true}),
            Mood::Calm,
        ),
        (
            1,
            "plaza",
            &["square", "wifi"],
            &[4],
            "10.1.3.9",
            "10.1.3.0/24",
            "00000000-0000-4000-8000-000000000001",
            json!({"tier": "gold", "open": false}),
            Mood::Busy,
        ),
        (
            2,
            "dock",
            &["water", "wifi"],
            &[5, 5, 1],
            "192.168.0.20",
            "192.168.0.0/16",
            "00000000-0000-4000-8000-000000000002",
            json!({"tier": "silver"}),
            Mood::Busy,
        ),
        (
            3,
            "trail",
            &["hike"],
            &[2],
            "172.16.5.1",
            "172.16.0.0/12",
            "00000000-0000-4000-8000-000000000006",
            json!({"tier": "bronze", "open": true}),
            Mood::Closed,
        ),
        (
            4,
            "pier",
            &["water", "ticket"],
            &[],
            "10.1.2.200",
            "10.1.2.0/24",
            "00000000-0000-4000-8000-000000000005",
            json!({"tier": "silver", "open": true}),
            Mood::Calm,
        ),
        (
            5,
            "hut",
            &["hike", "entry"],
            &[1, 2, 3],
            "2001:db8::5",
            "2001:db8::/32",
            "00000000-0000-4000-8000-000000000004",
            json!({"tier": "gold"}),
            Mood::Busy,
        ),
    ];
    for (region, label, tags, scores, addr, net, token, attrs, mood) in rows {
        Site::new()
            .set(Site::region_id, Id::<Region>::new(region))
            .set(Site::label, label)
            .set(
                Site::tags,
                tags.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
            .set(Site::scores, scores.to_vec())
            .set(Site::addr, inet(addr))
            .set(Site::net, cidr(net))
            .set(Site::token, uuid(token))
            .set(Site::attrs, Json(attrs))
            .set(Site::mood, mood)
            .create(db)
            .await
            .unwrap();
    }
    let all = Site::query().order(Site::id).all(db).await.unwrap();
    json!(all.iter().map(site_row).collect::<Vec<_>>())
}

/// GD07: PG: array contains, overlaps, any.
async fn gd07(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    json!({
        "wifi": site_ids(db, Site::tags.contains(["wifi"])).await,
        "water_wifi": site_ids(db, Site::tags.contains(["water", "wifi"])).await,
        "any_hike_entry": site_ids(db, Site::tags.overlaps(["hike", "entry"])).await,
        "score_5": site_ids(db, Site::scores.any(5)).await,
        "no_scores": site_ids(db, Site::scores.eq(Vec::<i32>::new())).await,
    })
}

/// GD08: PG: inet within / holds a cidr.
async fn gd08(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let masks: Vec<(Id<Site>, i32)> = Site::query()
        .order(Site::id)
        .select((Site::id, Site::net.masklen()))
        .all(db)
        .await
        .unwrap();
    json!({
        "in_10_1_2": site_ids(db, Site::addr.within(cidr("10.1.2.0/24"))).await,
        "in_10": site_ids(db, Site::addr.within(cidr("10.0.0.0/8"))).await,
        "net_holds": site_ids(db, Site::net.holds(inet("10.1.3.9"))).await,
        "masklen": masks.iter().map(|(i, m)| json!([i.into_inner(), m])).collect::<Vec<_>>(),
    })
}

/// GD09: PG: jsonb contains, `->>`, group by tier having.
async fn gd09(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let tiers: Vec<(Option<String>, i64)> = Site::query()
        .group(Site::attrs.text_at(&["tier"]))
        .having(count().ge(2))
        .select((Site::attrs.text_at(&["tier"]), count()))
        .order(Site::attrs.text_at(&["tier"]))
        .all(db)
        .await
        .unwrap();
    // `attrs` is a `json` column, which has no `@>`: cast it as the Rails app does (`attrs::jsonb`).
    json!({
        "open": site_ids(db, cast::<Json<Value>, _>(Site::attrs).contains(Json(json!({"open": true})))).await,
        "gold_open": site_ids(db, cast::<Json<Value>, _>(Site::attrs).contains(Json(json!({"tier": "gold", "open": true})))).await,
        "tiers": tiers.iter().map(|(t, n)| json!([t, n])).collect::<Vec<_>>(),
    })
}

/// GD10: PG: group by enum having, count distinct region.
async fn gd10(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let rows: Vec<(Mood, i64, i64)> = Site::query()
        .group(Site::mood)
        .having(count().ge(2))
        .select((
            Site::mood,
            count(),
            loco_orm::expr::count_distinct(Site::region_id),
        ))
        .order(Site::mood)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(m, n, r)| json!([mood_s(m), n, r]))
        .collect::<Vec<_>>())
}

/// GD11: PG: pluck uuid, inet, arrays ordered by uuid.
async fn gd11(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let rows: Vec<(Uuid, Inet, Vec<String>, Vec<i32>)> = Site::query()
        .order(Site::token)
        .select((Site::token, Site::addr, Site::tags, Site::scores))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(t, a, g, s)| json!([t.to_string(), net_s(a), g, s]))
        .collect::<Vec<_>>())
}

/// GD12: PG: replace an array, change an enum, update_all by array predicate.
async fn gd12(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let s = Site::find(Id::<Site>::new(1), db).await.unwrap();
    s.change()
        .set(Site::scores, vec![9, 9])
        .set(Site::mood, Mood::Closed)
        .update(db)
        .await
        .unwrap();
    let n = Site::filter(Site::tags.overlaps(["water"]))
        .change()
        .set(Site::mood, Mood::Closed)
        .update_all(db)
        .await
        .unwrap();
    let all = Site::query().order(Site::id).all(db).await.unwrap();
    json!({"updated": n, "moods": all.iter().map(|s| json!([s.id.into_inner(), mood_s(&s.mood), s.scores])).collect::<Vec<_>>()})
}

/// GD13: PG: pluck across a join.
async fn gd13(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let rows: Vec<(String, String, Mood)> = Site::query()
        .joins(Site::region)
        .order(Region::name)
        .order(Site::label)
        .select((Region::name, Site::label, Site::mood))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(r, l, m)| json!([r, l, mood_s(m)]))
        .collect::<Vec<_>>())
}

/// GD14: PG: population sum grouped by enum through a join.
async fn gd14(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let rows: Vec<(Mood, Option<i64>, i64)> = Site::query()
        .joins(Site::region)
        .group(Site::mood)
        .select((Site::mood, sum(Region::pop), count()))
        .order(Site::mood)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(m, p, n)| json!([mood_s(m), p, n]))
        .collect::<Vec<_>>())
}

/// GD15: PG: delete by array overlap.
async fn gd15(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let before = Site::query().count(db).await.unwrap();
    let gone = Site::filter(Site::tags.overlaps(["hike"]))
        .delete_all(db)
        .await
        .unwrap();
    let after = Site::query().count(db).await.unwrap();
    json!({"before": before, "deleted": gone, "after": after})
}

/// GD16: final tallies.
async fn gd16(db: &Db) -> Value {
    let by_kind: Vec<(Kind, i64)> = Region::query()
        .group(Region::kind)
        .select((Region::kind, count()))
        .order(Region::kind)
        .all(db)
        .await
        .unwrap();
    json!({
        "regions": Region::query().count(db).await.unwrap(),
        "by_kind": by_kind.iter().map(|(k, n)| json!([kind_s(k), n])).collect::<Vec<_>>(),
        "sites": if is_pg(db) { json!(Site::query().count(db).await.unwrap()) } else { n_a() },
    })
}

/// GD17: scalars out of a json column: a number written `1e2` and a duplicate key.
async fn gd17(db: &Db) -> Value {
    let number: Vec<Option<f64>> = Region::filter(Region::name.eq("Gull Bay"))
        .select(Region::meta.number_at(&["n"]))
        .all(db)
        .await
        .unwrap();
    let dup: Vec<Option<String>> = Region::filter(Region::name.eq("Heron Bay"))
        .select(Region::meta.text_at(&["dup"]))
        .all(db)
        .await
        .unwrap();
    json!({"number": number.first().copied().flatten(), "dup": dup.into_iter().next().flatten()})
}

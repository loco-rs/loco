//! Listings workload steps (R01-R14). Each returns the JSON `value` the SPEC defines.
//! R09-R13 need PostgreSQL ranges and geometry; on SQLite they print `{"n_a":"sqlite"}`.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::JsonPath;
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::{Availability, Listing, ListingGeo, PriceChange, SavedSearch};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("R01", |db| Box::pin(r01(db))),
    ("R02", |db| Box::pin(r02(db))),
    ("R03", |db| Box::pin(r03(db))),
    ("R04", |db| Box::pin(r04(db))),
    ("R05", |db| Box::pin(r05(db))),
    ("R06", |db| Box::pin(r06(db))),
    ("R07", |db| Box::pin(r07(db))),
    ("R08", |db| Box::pin(r08(db))),
    ("R09", |db| Box::pin(r09(db))),
    ("R10", |db| Box::pin(r10(db))),
    ("R11", |db| Box::pin(r11(db))),
    ("R12", |db| Box::pin(r12(db))),
    ("R13", |db| Box::pin(r13(db))),
    ("R14", |db| Box::pin(r14(db))),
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

fn lid(n: i64) -> Id<Listing> {
    Id::new(n)
}

fn ids(v: &[Id<Listing>]) -> Vec<i64> {
    v.iter().map(|i| i.into_inner()).collect()
}

fn is_pg(db: &Db) -> bool {
    db.dialect() == Dialect::Postgres
}

fn n_a() -> Value {
    json!({"n_a": "sqlite"})
}

/// R01 city stats over the active listings.
async fn r01(db: &Db) -> Value {
    type Row = (String, i64, Option<i64>, Option<i64>, Option<i64>);
    let rows: Vec<Row> = Listing::filter(Listing::status.eq("active"))
        .group(Listing::city)
        .select((
            Listing::city,
            count(),
            sum(Listing::price_cents),
            min(Listing::price_cents),
            max(Listing::price_cents),
        ))
        .order(Listing::city)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!({"city": r.0, "n": r.1, "total": r.2, "min": r.3, "max": r.4}))
        .collect::<Vec<_>>())
}

/// R02 search: filters, ordering, a page, and the unpaged total.
async fn r02(db: &Db) -> Value {
    let cond = || {
        Listing::status.eq("active")
            & Listing::city.eq("Lisbon")
            & Listing::beds.ge(1)
            & Listing::price_cents.le(50_000_000_i64)
    };
    let total = Listing::filter(cond()).count(db).await.unwrap();
    let page: Vec<(Id<Listing>, String, i64)> = Listing::filter(cond())
        .order((Listing::price_cents, Listing::id))
        .limit(2)
        .offset(1)
        .select((Listing::id, Listing::title, Listing::price_cents))
        .all(db)
        .await
        .unwrap();
    json!({
        "total": total,
        "page": page.iter().map(|p| json!([p.0.into_inner(), p.1, p.2])).collect::<Vec<_>>(),
    })
}

/// R03 map viewport: a lat/lon bounding box (portable, plain double columns).
async fn r03(db: &Db) -> Value {
    let got: Vec<Id<Listing>> = Listing::filter(
        Listing::lat.between(38.69, 38.72)
            & Listing::lon.between(-9.21, -9.12)
            & Listing::status.eq("active"),
    )
    .order(Listing::id)
    .select(Listing::id)
    .all(db)
    .await
    .unwrap();
    json!(ids(&got))
}

/// R04 reprice in one transaction with its history row; a sold listing is refused.
async fn r04(db: &Db) -> Value {
    async fn reprice(db: &Db, id: i64, price: i64) -> Result<bool, loco_orm::Error> {
        db.transaction(async |tx| {
            let l = Listing::find(lid(id), tx).await?;
            if l.status != "active" {
                return Ok(false);
            }
            l.change()
                .set(Listing::price_cents, price)
                .update(tx)
                .await?;
            PriceChange::new()
                .set(PriceChange::listing_id, lid(id))
                .set(PriceChange::price_cents, price)
                .set(PriceChange::changed_at, now())
                .create(tx)
                .await?;
            Ok(true)
        })
        .await
    }
    let ok = reprice(db, 5, 59_000_000).await;
    let sold = reprice(db, 6, 140_000_000).await;
    let hist: Vec<(Id<PriceChange>, i64)> = PriceChange::filter(PriceChange::listing_id.eq(lid(5)))
        .order(PriceChange::id)
        .select((PriceChange::id, PriceChange::price_cents))
        .all(db)
        .await
        .unwrap();
    let cur = Listing::find(lid(5), db).await.unwrap().price_cents;
    json!({
        "ok": ok.unwrap(),
        "sold": if sold.unwrap() { "repriced" } else { "conflict" },
        "price": cur,
        "history": hist.iter().map(|h| json!([h.0.into_inner(), h.1])).collect::<Vec<_>>(),
    })
}

/// R05 price drops: each change against the previous one (`lag` per listing).
async fn r05(db: &Db) -> Value {
    let rows: Vec<(Id<Listing>, i64, Option<i64>)> = PriceChange::query()
        .select((
            PriceChange::listing_id,
            PriceChange::price_cents,
            lag(PriceChange::price_cents).over(
                Window::new()
                    .partition_by(PriceChange::listing_id)
                    .order((PriceChange::changed_at, PriceChange::id)),
            ),
        ))
        .order((
            PriceChange::listing_id,
            PriceChange::changed_at,
            PriceChange::id,
        ))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .filter_map(|r| r.2.filter(|prev| *prev > r.1).map(|prev| json!([
            r.0.into_inner(),
            prev,
            r.1
        ])))
        .collect::<Vec<_>>())
}

/// R06 saved searches: create (jsonb criteria), a duplicate name, read back.
async fn r06(db: &Db) -> Value {
    let make = |name: &str| {
        SavedSearch::new()
            .set(SavedSearch::owner, "ines")
            .set(SavedSearch::name, name.to_owned())
            .set(
                SavedSearch::criteria,
                Json(json!({"city": "Lisbon", "min_beds": 2, "tags": ["terrace"]})),
            )
            .set(SavedSearch::created_at, now())
            .create(db)
    };
    let first = make("lisbon-big").await;
    let dup = make("lisbon-big").await;
    let mine: Vec<SavedSearch> = SavedSearch::filter(SavedSearch::owner.eq("ines"))
        .order(SavedSearch::id)
        .all(db)
        .await
        .unwrap();
    json!({
        "first": first.map(|s| s.id.into_inner()).map_err(|e| e.label()).map_or_else(|e| json!({"error": e}), |i| json!(i)),
        "dup": dup.map(|_| "created").map_err(|e| e.label()).map_or_else(|e| json!({"error": e}), |s| json!(s)),
        "mine": mine.iter().map(|s| json!([s.id.into_inner(), s.name, s.criteria.0])).collect::<Vec<_>>(),
    })
}

/// R07 run every saved search: its criteria become typed filters.
async fn r07(db: &Db) -> Value {
    let all: Vec<SavedSearch> = SavedSearch::query()
        .order(SavedSearch::id)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for s in &all {
        let c = &s.criteria.0;
        let mut cond = Listing::status.eq("active");
        if let Some(city) = c["city"].as_str() {
            cond = cond & Listing::city.eq(city);
        }
        if let Some(kind) = c["kind"].as_str() {
            cond = cond & Listing::kind.eq(kind);
        }
        if let Some(p) = c["max_price"].as_i64() {
            cond = cond & Listing::price_cents.le(p);
        }
        if let Some(b) = c["min_beds"].as_i64() {
            cond = cond & Listing::beds.ge(b as i32);
        }
        let hits: Vec<Id<Listing>> = Listing::filter(cond)
            .order(Listing::id)
            .select(Listing::id)
            .all(db)
            .await
            .unwrap();
        out.push(json!({"search": s.name, "listings": ids(&hits)}));
    }
    json!(out)
}

/// R08 searching the saved criteria: a portable path read, and jsonb `@>` (PG only).
async fn r08(db: &Db) -> Value {
    let by_city: Vec<Id<SavedSearch>> =
        SavedSearch::filter(SavedSearch::criteria.text_at(&["city"]).eq("Barcelona"))
            .order(SavedSearch::id)
            .select(SavedSearch::id)
            .all(db)
            .await
            .unwrap();
    let cap: Vec<Id<SavedSearch>> = SavedSearch::filter(
        SavedSearch::criteria
            .number_at(&["max_price"])
            .le(30_000_000.0),
    )
    .order(SavedSearch::id)
    .select(SavedSearch::id)
    .all(db)
    .await
    .unwrap();
    let contains = SavedSearch::filter(
        SavedSearch::criteria.contains(Json(json!({"city": "Porto", "tags": ["lift"]}))),
    )
    .order(SavedSearch::id)
    .select(SavedSearch::id)
    .all(db)
    .await;
    json!({
        "barcelona": by_city.iter().map(|i| i.into_inner()).collect::<Vec<_>>(),
        "cheap": cap.iter().map(|i| i.into_inner()).collect::<Vec<_>>(),
        "contains": match contains {
            Ok(v) => json!(v.iter().map(|i| i.into_inner()).collect::<Vec<_>>()),
            Err(e) => json!({"error": e.label()}),
        },
    })
}

fn span(a: &str, b: &str) -> PgRange<Timestamp> {
    PgRange::from(t(a)..t(b))
}

async fn avail_rows(db: &Db) -> Value {
    type Row = (
        Id<Availability>,
        Id<Listing>,
        String,
        Option<Timestamp>,
        Option<Timestamp>,
    );
    let rows: Vec<Row> = Availability::query()
        .order(Availability::id)
        .select((
            Availability::id,
            Availability::listing_id,
            Availability::kind,
            Availability::period.lower_bound(),
            Availability::period.upper_bound(),
        ))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([
            r.0.into_inner(),
            r.1.into_inner(),
            r.2,
            r.3.map(ts),
            r.4.map(ts)
        ]))
        .collect::<Vec<_>>())
}

/// R09 availability: booked and blocked `tstzrange`s, back-to-back ranges allowed.
async fn r09(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    for (l, k, a, b) in [
        (1, "booked", "2026-05-01T00:00:00Z", "2026-05-10T00:00:00Z"),
        (1, "booked", "2026-05-10T00:00:00Z", "2026-05-20T00:00:00Z"),
        (2, "blocked", "2026-05-05T00:00:00Z", "2026-05-15T00:00:00Z"),
        (3, "booked", "2026-06-01T00:00:00Z", "2026-06-08T00:00:00Z"),
    ] {
        Availability::new()
            .set(Availability::listing_id, lid(l))
            .set(Availability::kind, k)
            .set(Availability::period, span(a, b))
            .create(db)
            .await
            .unwrap();
    }
    avail_rows(db).await
}

/// R10 `&&`: what clashes with a requested stay, and which Lisbon listings are free for it.
async fn r10(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let want = || span("2026-05-08T00:00:00Z", "2026-05-12T00:00:00Z");
    let clash: Vec<(Id<Availability>, Id<Listing>)> =
        Availability::filter(Availability::period.overlaps(want()))
            .order(Availability::id)
            .select((Availability::id, Availability::listing_id))
            .all(db)
            .await
            .unwrap();
    let busy: Vec<Id<Listing>> = clash.iter().map(|c| c.1).collect();
    let free: Vec<Id<Listing>> = Listing::filter(
        Listing::city.eq("Lisbon") & Listing::status.eq("active") & Listing::id.not_in_list(busy),
    )
    .order(Listing::id)
    .select(Listing::id)
    .all(db)
    .await
    .unwrap();
    json!({
        "clashes": clash.iter().map(|c| json!([c.0.into_inner(), c.1.into_inner()])).collect::<Vec<_>>(),
        "free": ids(&free),
    })
}

/// R11 exclusion constraint: an overlapping booking is refused, an adjacent one accepted.
async fn r11(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let clash = Availability::new()
        .set(Availability::listing_id, lid(1))
        .set(Availability::kind, "booked")
        .set(
            Availability::period,
            span("2026-05-08T00:00:00Z", "2026-05-12T00:00:00Z"),
        )
        .create(db)
        .await;
    let adjacent = Availability::new()
        .set(Availability::listing_id, lid(1))
        .set(Availability::kind, "booked")
        .set(
            Availability::period,
            span("2026-05-20T00:00:00Z", "2026-05-25T00:00:00Z"),
        )
        .create(db)
        .await;
    let other = Availability::new()
        .set(Availability::listing_id, lid(4))
        .set(Availability::kind, "booked")
        .set(
            Availability::period,
            span("2026-05-08T00:00:00Z", "2026-05-12T00:00:00Z"),
        )
        .create(db)
        .await;
    let label = |r: Result<Availability, loco_orm::Error>| match r {
        Ok(a) => json!(a.id.into_inner()),
        Err(e) => {
            json!({"error": if matches!(e, loco_orm::Error::ExclusionViolation(_)) { "conflict" } else { e.label() }})
        }
    };
    json!({
        "clash": label(clash),
        "adjacent": label(adjacent),
        "other_listing": label(other),
        "total": Availability::query().count(db).await.unwrap(),
    })
}

/// R12 range operators: a point in a range, ranges touching, one range inside another.
async fn r12(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let pick = |c: Cond<Availability>| async move {
        let v: Vec<Id<Availability>> = Availability::filter(c)
            .order(Availability::id)
            .select(Availability::id)
            .all(db)
            .await
            .unwrap();
        v.iter().map(|i| i.into_inner()).collect::<Vec<_>>()
    };
    json!({
        "at_may_10": pick(Availability::period.contains_value(t("2026-05-10T00:00:00Z"))).await,
        "touching_may_20": pick(Availability::period.adjacent_to(span("2026-05-20T00:00:00Z", "2026-05-30T00:00:00Z"))).await,
        "inside_may": pick(Availability::period.contained_by(span("2026-05-01T00:00:00Z", "2026-06-01T00:00:00Z"))).await,
        "before_june": pick(Availability::period.strictly_left_of(span("2026-06-01T00:00:00Z", "2026-07-01T00:00:00Z"))).await,
    })
}

/// R13 geo: points and boxes, a point inside an area, a box search, nearest first.
async fn r13(db: &Db) -> Value {
    if !is_pg(db) {
        return n_a();
    }
    let all: Vec<Listing> = Listing::query().order(Listing::id).all(db).await.unwrap();
    for l in &all {
        ListingGeo::new()
            .set(ListingGeo::listing_id, l.id)
            .set(ListingGeo::loc, Point::new(l.lon, l.lat))
            .set(
                ListingGeo::area,
                Box2D {
                    upper_right: Point::new(l.lon + 0.02, l.lat + 0.02),
                    lower_left: Point::new(l.lon - 0.02, l.lat - 0.02),
                },
            )
            .create(db)
            .await
            .unwrap();
    }
    let ids_of = |v: Vec<Id<Listing>>| ids(&v);
    let around: Vec<Id<Listing>> =
        ListingGeo::filter(ListingGeo::area.contains_point(Point::new(-9.14, 38.70)))
            .order(ListingGeo::listing_id)
            .select(ListingGeo::listing_id)
            .all(db)
            .await
            .unwrap();
    let viewport = Box2D {
        upper_right: Point::new(-9.10, 38.72),
        lower_left: Point::new(-9.25, 38.68),
    };
    let inside: Vec<Id<Listing>> = ListingGeo::filter(ListingGeo::loc.lies_in(viewport))
        .order(ListingGeo::listing_id)
        .select(ListingGeo::listing_id)
        .all(db)
        .await
        .unwrap();
    let touching: Vec<Id<Listing>> = ListingGeo::filter(ListingGeo::area.overlaps(viewport))
        .order(ListingGeo::listing_id)
        .select(ListingGeo::listing_id)
        .all(db)
        .await
        .unwrap();
    let nearest: Vec<Id<Listing>> = ListingGeo::query()
        .order((
            ListingGeo::loc.distance(Point::new(-9.14, 38.71)),
            ListingGeo::listing_id,
        ))
        .limit(3)
        .select(ListingGeo::listing_id)
        .all(db)
        .await
        .unwrap();
    json!({
        "area_has_point": ids_of(around),
        "loc_in_viewport": ids_of(inside),
        "area_overlaps_viewport": ids_of(touching),
        "nearest3": ids_of(nearest),
    })
}

/// R14 final tallies.
async fn r14(db: &Db) -> Value {
    let by_status: Vec<(String, i64)> = Listing::query()
        .group(Listing::status)
        .select((Listing::status, count()))
        .order(Listing::status)
        .all(db)
        .await
        .unwrap();
    json!({
        "listings": by_status.iter().map(|s| json!([s.0, s.1])).collect::<Vec<_>>(),
        "history": PriceChange::query().count(db).await.unwrap(),
        "searches": SavedSearch::query().count(db).await.unwrap(),
        "availabilities": if is_pg(db) { json!(Availability::query().count(db).await.unwrap()) } else { n_a() },
        "geo": if is_pg(db) { json!(ListingGeo::query().count(db).await.unwrap()) } else { n_a() },
    })
}

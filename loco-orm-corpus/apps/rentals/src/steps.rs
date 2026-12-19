//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{types::DbEnum, AsDbError};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("rentals.01", |db| Box::pin(s01(db))),
    ("rentals.02", |db| Box::pin(s02(db))),
    ("rentals.03", |db| Box::pin(s03(db))),
    ("rentals.04", |db| Box::pin(s04(db))),
    ("rentals.05", |db| Box::pin(s05(db))),
    ("rentals.06", |db| Box::pin(s06(db))),
    ("rentals.07", |db| Box::pin(s07(db))),
    ("rentals.08", |db| Box::pin(s08(db))),
    ("rentals.09", |db| Box::pin(s09(db))),
    ("rentals.10", |db| Box::pin(s10(db))),
    ("rentals.11", |db| Box::pin(s11(db))),
    ("rentals.12", |db| Box::pin(s12(db))),
    ("rentals.13", |db| Box::pin(s13(db))),
    ("rentals.14", |db| Box::pin(s14(db))),
    ("rentals.15", |db| Box::pin(s15(db))),
];

enum E {
    Db(Error),
    Conflict,
}

impl From<Error> for E {
    fn from(e: Error) -> Self {
        Self::Db(e)
    }
}

impl AsDbError for E {
    fn as_db_error(&self) -> Option<&Error> {
        match self {
            Self::Db(e) => Some(e),
            Self::Conflict => None,
        }
    }
}

impl E {
    fn label(&self) -> &'static str {
        match self {
            Self::Db(e) => e.label(),
            Self::Conflict => "conflict",
        }
    }
}

fn err_value(e: &E) -> Value {
    json!({"error": e.label()})
}

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// Round half away from zero to `scale` places, printed at exactly that scale.
fn dec(v: Decimal, scale: u32) -> String {
    let r = v.round_dp_with_strategy(scale, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
    format!("{:.*}", scale as usize, r)
}

fn like_ids(rows: &[Listing]) -> Value {
    Value::Array(rows.iter().map(|l| json!(l.id.get())).collect())
}

// rentals.01 ILIKE search, multi-column order (city asc, rate desc, id asc)
async fn s01(db: &Db) -> Value {
    let rows = Listing::filter(Listing::active.eq(true) & Listing::title.ilike("%loft%"))
        .order((
            Listing::city.asc(),
            Listing::nightly_rate.desc(),
            Listing::id.asc(),
        ))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|l| json!({"id": l.id.get(), "city": l.city, "rate": dec(l.nightly_rate, 2)}))
            .collect(),
    )
}

// rentals.02 LIKE is case-sensitive, ILIKE is not; prefix and suffix forms
async fn s02(db: &Db) -> Value {
    let like = Listing::filter(Listing::title.like("%LOFT%"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    let ilike = Listing::filter(Listing::title.ilike("%LOFT%"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    let starts = Listing::filter(Listing::city.starts_with("San"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    let ends = Listing::filter(Listing::title.ends_with("view"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    json!({"like": like_ids(&like), "ilike": like_ids(&ilike),
           "starts_san": like_ids(&starts), "ends_view": like_ids(&ends)})
}

// rentals.03 literal % and _ in the search term
async fn s03(db: &Db) -> Value {
    let pct = Listing::filter(Listing::title.contains("100%"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    let pct50 = Listing::filter(Listing::title.contains("50%"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    let under = Listing::filter(Listing::title.contains("_"))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    json!({"pct100": like_ids(&pct), "pct50": like_ids(&pct50), "underscore": like_ids(&under)})
}

// rentals.04 pagination over a multi-column order
async fn s04(db: &Db) -> Value {
    let mut out = Vec::new();
    for page in [1u64, 2, 0, 3, 9] {
        let p = Listing::filter(Listing::active.eq(true))
            .order((
                Listing::bedrooms.desc(),
                Listing::nightly_rate.asc(),
                Listing::id.asc(),
            ))
            .paginate(page, 4, db)
            .await
            .unwrap();
        out.push(json!({
            "asked": page, "page": p.page, "page_size": p.page_size,
            "total_items": p.total_items, "total_pages": p.total_pages,
            "ids": p.items.iter().map(|l| *l.id.get()).collect::<Vec<_>>()}));
    }
    Value::Array(out)
}

// rentals.05 listings having wifi AND pool (two relation predicates)
async fn s05(db: &Db) -> Value {
    let both = Listing::filter(
        Listing::amenities.any(Amenity::id.eq(Id::new(1)))
            & Listing::amenities.any(Amenity::id.eq(Id::new(2))),
    )
    .order(Listing::id)
    .all(db)
    .await
    .unwrap();
    let either = Listing::filter(
        Listing::amenities.any(Amenity::id.eq(Id::new(3)))
            | Listing::amenities.any(Amenity::id.eq(Id::new(6))),
    )
    .order(Listing::id)
    .all(db)
    .await
    .unwrap();
    json!({"wifi_and_pool": like_ids(&both), "parking_or_hot_tub": like_ids(&either)})
}

// rentals.06 has_many through, and per-amenity counts including the empty one
async fn s06(db: &Db) -> Value {
    let of4 = Amenity::filter(Amenity::listings.any(Listing::id.eq(Id::new(4))))
        .order(Amenity::name)
        .all(db)
        .await
        .unwrap();
    let mut counts: Vec<(Id<Amenity>, String, i64)> = Amenity::query()
        .left_joins(Amenity::listing_amenities)
        .group((Amenity::id, Amenity::name))
        .select((
            Amenity::id,
            Amenity::name,
            count_of(ListingAmenity::listing_id),
        ))
        .all(db)
        .await
        .unwrap();
    // The guide shows no ordering of a grouped query by an aggregate: sort in the app.
    counts.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.get().cmp(b.0.get())));
    json!({"listing_4": of4.iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
           "counts": counts.iter().map(|(i, n, c)| json!([i.get(), n, c])).collect::<Vec<_>>()})
}

/// Dates are half-open [from, to). A listing is unavailable when a block or a live booking
/// overlaps: `starts < to AND ends > from`. Back-to-back stays are allowed.
async fn unavailable(
    ex: &impl Executor,
    listing: i64,
    from: Date,
    to: Date,
) -> Result<(Vec<i64>, Vec<i64>), Error> {
    let blocks = AvailabilityBlock::filter(
        AvailabilityBlock::listing_id.eq(Id::new(listing))
            & AvailabilityBlock::starts_on.lt(to)
            & AvailabilityBlock::ends_on.gt(from),
    )
    .order(AvailabilityBlock::id)
    .all(ex)
    .await?;
    let bookings = Booking::filter(
        Booking::listing_id.eq(Id::new(listing))
            & Booking::status.in_list([BookingStatus::Pending, BookingStatus::Confirmed])
            & Booking::check_in.lt(to)
            & Booking::check_out.gt(from),
    )
    .order(Booking::id)
    .all(ex)
    .await?;
    Ok((
        blocks.iter().map(|b| *b.id.get()).collect(),
        bookings.iter().map(|b| *b.id.get()).collect(),
    ))
}

// rentals.07 availability overlap queries
async fn s07(db: &Db) -> Value {
    let mut out = Vec::new();
    for (l, from, to) in [
        (1, "2025-08-03", "2025-08-12"),
        (1, "2025-08-05", "2025-08-10"),
        (1, "2025-07-06", "2025-07-07"),
        (1, "2025-07-08", "2025-07-09"),
        (4, "2025-07-15", "2025-07-16"),
        (4, "2025-07-16", "2025-07-17"),
        (5, "2025-09-30", "2025-10-02"),
    ] {
        let (b, k) = unavailable(db, l, d(from), d(to)).await.unwrap();
        out.push(
            json!({"listing": l, "from": from, "to": to, "blocks": b, "bookings": k,
                        "available": b.is_empty() && k.is_empty()}),
        );
    }
    Value::Array(out)
}

async fn book(db: &Db, listing: i64, guest: i64, from: &str, to: &str) -> Result<Value, E> {
    db.transaction(async |tx| {
        let (ci, co) = (d(from), d(to));
        let l = Listing::find(Id::new(listing), tx).await?;
        let (b, k) = unavailable(tx, listing, ci, co).await?;
        if !b.is_empty() || !k.is_empty() {
            return Err(E::Conflict);
        }
        let nights = (co - ci).num_days() as i32;
        let deposit = l.nightly_rate * Decimal::from(nights) * Decimal::new(15, 2);
        let deposit = deposit
            .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
        let bk = Booking::new()
            .set(Booking::listing_id, Id::new(listing))
            .set(Booking::guest_id, Id::new(guest))
            .set(Booking::check_in, ci)
            .set(Booking::check_out, co)
            .set(Booking::nights, nights)
            .set(Booking::nightly_rate, l.nightly_rate)
            .set(Booking::deposit, deposit)
            .set(Booking::status, BookingStatus::Confirmed)
            .create(tx)
            .await?;
        Ok(json!({"nights": bk.nights, "deposit": dec(bk.deposit, 2), "rate": dec(bk.nightly_rate, 2),
                  "status": bk.status.as_db()}))
    })
    .await
}

// rentals.08 booking with a decimal deposit (15%, half away from zero)
async fn s08(db: &Db) -> Value {
    let mut out = Vec::new();
    for (l, g, f, t) in [
        (7, 1, "2025-09-10", "2025-09-13"),
        (3, 2, "2025-09-10", "2025-09-14"),
        (6, 4, "2025-12-30", "2026-01-03"),
    ] {
        out.push(book(db, l, g, f, t).await.unwrap_or_else(|e| err_value(&e)));
    }
    let n = Booking::count(db).await.unwrap();
    json!({"results": out, "bookings": n})
}

// rentals.09 conflicting, back-to-back and block-clashing bookings
async fn s09(db: &Db) -> Value {
    let mut out = Vec::new();
    for (l, g, f, t) in [
        (1, 4, "2025-07-07", "2025-07-10"),
        (1, 4, "2025-07-08", "2025-07-10"),
        (1, 4, "2025-07-04", "2025-07-05"),
        (1, 4, "2025-08-04", "2025-08-06"),
        (1, 4, "2025-07-12", "2025-07-14"),
    ] {
        out.push(book(db, l, g, f, t).await.unwrap_or_else(|e| err_value(&e)));
    }
    Value::Array(out)
}

// rentals.10 cancelling frees the dates
async fn s10(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            let before = unavailable(tx, 4, d("2025-07-01"), d("2025-07-04")).await?;
            let b = Booking::find(Id::new(6), tx).await?;
            let b = b
                .change()
                .set(Booking::status, BookingStatus::Cancelled)
                .update(tx)
                .await?;
            let after = unavailable(tx, 4, d("2025-07-01"), d("2025-07-04")).await?;
            Ok(json!({"status": b.status.as_db(), "before": before.1, "after": after.1}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

// rentals.11 review plus listing aggregate in one transaction
async fn s11(db: &Db) -> Value {
    let r: Result<Value, E> = db
        .transaction(async |tx| {
            Review::new()
                .set(Review::booking_id, Id::new(11))
                .set(Review::listing_id, Id::new(1))
                .set(Review::guest_id, Id::new(3))
                .set(Review::rating, 4)
                .set(Review::body, Some("Solid".to_string()))
                .create(tx)
                .await?;
            let l = Listing::find(Id::new(1), tx).await?;
            let (cnt, tot) = (l.rating_count + 1, l.rating_sum + 4);
            l.change()
                .set(Listing::rating_count, cnt)
                .set(Listing::rating_sum, tot)
                .update(tx)
                .await?;
            let n = Review::filter(Review::listing_id.eq(Id::new(1)))
                .count(tx)
                .await?;
            let total = Review::filter(Review::listing_id.eq(Id::new(1)))
                .select(sum(Review::rating))
                .one(tx)
                .await?;
            let avg = Decimal::from(sum_of(total)) / Decimal::from(n);
            Ok(json!({"count": n, "sum": sum_of(total), "avg": dec(avg, 2),
                      "cached": [cnt, tot]}))
        })
        .await;
    r.unwrap_or_else(|e| err_value(&e))
}

fn sum_of(v: Option<i64>) -> i64 {
    v.unwrap_or(0)
}

// rentals.12 review constraint errors
async fn s12(db: &Db) -> Value {
    let mut out = Vec::new();
    for (bk, l, g, rating) in [(1i64, 1i64, 1i64, 5i16), (11, 1, 3, 6), (999, 1, 3, 3)] {
        let r = Review::new()
            .set(Review::booking_id, Id::new(bk))
            .set(Review::listing_id, Id::new(l))
            .set(Review::guest_id, Id::new(g))
            .set(Review::rating, rating)
            .create(db)
            .await;
        out.push(match r {
            Ok(_) => json!("ok"),
            Err(e) => json!(e.label()),
        });
    }
    let n = Review::count(db).await.unwrap();
    json!({"results": out, "reviews": n})
}

// rentals.13 revenue by city: join + group + decimal sum, ordered in the app
async fn s13(db: &Db) -> Value {
    let mut rows: Vec<(String, Option<Decimal>, i64)> = Booking::query()
        .joins(Booking::listing)
        .filter(Booking::status.in_list([BookingStatus::Confirmed, BookingStatus::Completed]))
        .group(Listing::city)
        .select((Listing::city, sum(Booking::deposit), count()))
        .all(db)
        .await
        .unwrap();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(
        rows.iter()
            .map(|(c, s, n)| json!({"city": c, "deposits": dec(s.unwrap_or_default(), 2), "bookings": n}))
            .collect(),
    )
}

// rentals.14 month buckets computed in Rust, and plain aggregates
async fn s14(db: &Db) -> Value {
    let rows: Vec<(Date, Decimal)> = Booking::filter(Booking::status.ne(BookingStatus::Cancelled))
        .select((Booking::check_in, Booking::deposit))
        .all(db)
        .await
        .unwrap();
    let mut months: std::collections::BTreeMap<String, (i64, Decimal)> = Default::default();
    for (ci, dep) in rows {
        let key = ci.to_string()[..7].to_string();
        let e = months.entry(key).or_insert((0, Decimal::ZERO));
        e.0 += 1;
        e.1 += dep;
    }
    let min = Listing::query()
        .minimum(Listing::nightly_rate, db)
        .await
        .unwrap();
    let max = Listing::query()
        .maximum(Listing::nightly_rate, db)
        .await
        .unwrap();
    let total = Listing::query()
        .sum(Listing::cleaning_fee, db)
        .await
        .unwrap();
    let n = Listing::filter(Listing::active.eq(true))
        .count(db)
        .await
        .unwrap();
    json!({"months": months.iter().map(|(k, (n, s))| json!([k, n, dec(*s, 2)])).collect::<Vec<_>>(),
           "min_rate": min.map(|v| dec(v, 2)), "max_rate": max.map(|v| dec(v, 2)),
           "cleaning_total": total.map(|v| dec(v, 2)), "active": n})
}

// rentals.15 average rating per listing from grouped review counts (no floats)
async fn s15(db: &Db) -> Value {
    let rows: Vec<(Id<Listing>, i64, Option<i64>)> = Review::query()
        .group(Review::listing_id)
        .select((Review::listing_id, count(), sum(Review::rating)))
        .all(db)
        .await
        .unwrap();
    let mut out: Vec<(i64, i64, i64, Decimal)> = rows
        .iter()
        .map(|(l, n, s)| {
            let s = s.unwrap_or(0);
            (*l.get(), *n, s, Decimal::from(s) / Decimal::from(*n))
        })
        .collect();
    out.sort_by(|a, b| b.3.cmp(&a.3).then(a.0.cmp(&b.0)));
    Value::Array(
        out.iter()
            .map(|(l, n, s, a)| json!({"listing": l, "count": n, "sum": s, "avg": dec(*a, 2)}))
            .collect(),
    )
}

# rentals: property-rental marketplace

Corpus app spec, unit EA (KPI16 round). ORM-neutral: no Ruby, no Rust, no ORM API names. **Read [CONVENTIONS.md](../CONVENTIONS.md) (shared conventions) before anything else.**

`NOW = 2025-07-01T00:00:00.000000Z`.

## 0. Conventions

All shared rules are in [`../CONVENTIONS.md`](../CONVENTIONS.md); this spec cites them as "CONVENTIONS section N". App-specific additions: none beyond `NOW`, the seed of section 5, and the date-range rule below.

**Date ranges are half-open.** `[from, to)` overlaps `[starts, ends)` iff `starts < to AND ends > from`. A stay may start on the day another ends (back-to-back). Exclusion constraints are PostgreSQL-only, so the overlap check is an application query on both dialects.

**Case rules.** `LIKE` is case-sensitive on both dialects (SQLite needs the case-sensitive-LIKE pragma on the reference side); `ILIKE` is case-insensitive for ASCII.

## 1. Domain

Hosts own listings. Listings carry amenities (many-to-many through `listing_amenities`), availability blocks (owner stays, maintenance) and bookings by guests. A booking records its nightly rate, a nights count and a deposit of 15% of the stay rounded half away from zero to cents. Reviews belong to one booking (unique) and feed two denormalised aggregates on the listing.

**What it stresses**: date-range overlap checks, decimal arithmetic and rounding, `LIKE`/`ILIKE` with meta characters, pagination over a multi-column order with ties, a has_many-through relation with an empty side, relation predicates (two on one query), CHECK/UNIQUE/FK errors, group aggregates over joins.

## 2. Schema

Eight tables. Logical types per CONVENTIONS section 7.

| Table | Columns |
|---|---|
| hosts | id, name string(100), superhost bool default false, created_at, updated_at |
| amenities | id, name string(60) unique, category string(30) |
| guests | id, name string(100), email string(255) unique, created_at, updated_at |
| listings | id, host_id FK, title string(120), city string(60), description text null, bedrooms smallint, nightly_rate decimal(10,2), cleaning_fee decimal(8,2), rating_count int default 0, rating_sum int default 0, active bool default true, created_at, updated_at; index city |
| listing_amenities | listing_id FK cascade, amenity_id FK cascade, created_at; PK (listing_id, amenity_id) |
| availability_blocks | id, listing_id FK cascade, starts_on date, ends_on date (exclusive), kind string(20), note string(200) null, created_at, updated_at; CHECK ends_on > starts_on |
| bookings | id, listing_id FK, guest_id FK, check_in date, check_out date (exclusive), nights int, nightly_rate decimal(10,2), deposit decimal(10,2), status text enum pending/confirmed/cancelled/completed default pending, created_at, updated_at; CHECK check_out > check_in |
| reviews | id, booking_id FK unique, listing_id FK, guest_id FK, rating smallint CHECK 1..5, body text null, created_at, updated_at |

## 3. Relations

hosts 1-n listings; listings n-n amenities through listing_amenities; listings 1-n availability_blocks, bookings, reviews; guests 1-n bookings; bookings 1-n reviews (at most one by the unique index).

## 4. Invariants

See `invariants.sql`: listing aggregates equal their reviews (rentals.inv01); no two live bookings of one listing overlap (rentals.inv02); every stay has check_out after check_in (rentals.inv03).

## 5. Seed data (`gen.rs`)

Anchors only (ids 1-99), identical at every scale: 3 hosts, 6 amenities (amenity 6 has no listing), 4 guests, 10 listings (listing 10 inactive; titles include `Sunny Loft`, `Harbor LOFT with view`, `Cozy cabin, 100% off-grid`, `Lakeside cottage (50% deposit)`, `san juan bungalow`; cities include a lower-case `santa cruz`; several tied rates), 5 availability blocks, 11 bookings in all four statuses, 5 reviews whose listing aggregates are consistent.

## 6. Workload steps

Every write step starts from the seeded snapshot.

**rentals.01 search_ilike**. Active listings whose title contains `loft` ignoring case, ordered city asc, nightly_rate desc, id asc. Out: `[{"id","city","rate"}]`. Cov: S.str.like_meta.

**rentals.02 like_vs_ilike**. `title LIKE '%LOFT%'` (case-sensitive), `title ILIKE '%LOFT%'`, city starts with `San`, title ends with `view`. Out: `{"like","ilike","starts_san","ends_view"}` id lists ordered by id.

**rentals.03 like_meta**. Title contains the literal `100%`, `50%`, `_`. Out: `{"pct100","pct50","underscore"}` id lists.

**rentals.04 paginate_multi_order**. Active listings ordered bedrooms desc, nightly_rate asc, id asc, page size 4, pages asked 1, 2, 0 (treated as 1), 3, 9 (past the end). Out: per page `{"asked","page","page_size","total_items","total_pages","ids"}`. Cov: S.sort.ties.

**rentals.05 relation_predicates**. Listings having amenity 1 AND amenity 2; listings having amenity 3 OR 6. Out: `{"wifi_and_pool","parking_or_hot_tub"}`.

**rentals.06 through_and_counts**. Amenity names of listing 4 ordered by name; every amenity with its listing count (zero included) ordered count desc, id asc. Out: `{"listing_4":[..],"counts":[[id,name,count]]}`. Cov: S.key.composite2.

**rentals.07 availability_overlap**. Seven `(listing, from, to)` probes. Out: `[{"listing","from","to","blocks":[ids],"bookings":[ids],"available"}]`; only pending/confirmed bookings count.

**rentals.08 book_with_deposit**. Three bookings, each in a transaction: overlap check, nights = to - from, deposit = rate * nights * 0.15 rounded half away from zero to 2 places. Out: `{"results":[{"nights","deposit","rate","status"}|{"error"}],"bookings"}`. Cov: S.dec.precision.

**rentals.09 conflicts**. Five bookings on listing 1: overlap with a booking, back-to-back after it, ends where a block starts, spans a block, overlaps only a cancelled booking. Out: per attempt the booking JSON or `{"error":"conflict"}`.

**rentals.10 cancel_frees_dates**. Cancel booking 6 and probe listing 4 before and after. Out: `{"status","before":[ids],"after":[ids]}`.

**rentals.11 review_aggregate**. In one transaction create a review for booking 11 and bump listing 1's aggregates. Out: `{"count","sum","avg":"4.33","cached":[count,sum]}`; avg is sum/count half-away-from-zero to 2 places.

**rentals.12 review_errors**. Duplicate review for booking 1, rating 6, booking 999. Out: `{"results":["unique_violation","check_violation","foreign_key_violation"],"reviews"}`.

**rentals.13 city_revenue**. Confirmed and completed bookings joined to listings, grouped by city: sum of deposits and count; sorted by city bytewise in the application. Out: `[{"city","deposits","bookings"}]`.

**rentals.14 month_buckets**. Non-cancelled bookings bucketed by check_in month (done in the application), plus min/max nightly_rate, sum of cleaning_fee, count of active listings. Out: `{"months":[[ym,n,sum]],"min_rate","max_rate","cleaning_total","active"}`.

**rentals.15 average_rating**. Reviews grouped by listing: count and sum; avg as an exact decimal ordered avg desc, listing asc. Out: `[{"listing","count","sum","avg"}]`.

## 7. Coverage summary

- **S:** S.str.like_meta (01-03), S.sort.ties (04), S.dec.precision (08, 11, 15), S.key.composite2 (06).
- **E:** `unique_violation`, `check_violation`, `foreign_key_violation` (12); domain `conflict` (08, 09).

## 8. Dialect flags and open questions

- `santa cruz` is lower-case on purpose: any ordering by city that mixes it with capitalised cities depends on collation, so steps sort such results bytewise in the application (13) or avoid it (01, 04).
- SQLite `LIKE` ignores ASCII case unless the pragma is set; PostgreSQL's does not.

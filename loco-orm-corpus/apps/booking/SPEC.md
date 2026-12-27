# Corpus app: booking — ORM-neutral specification

Unit M-O1b. Status: draft v1 (2026-12-02). Read with PLAN §5A.3. Expected values are never written here; they come from the recorded ActiveRecord run (AGENT-RULES rule 5).

## 0. Conventions

All shared rules (run model, clock, output encoding, closed error labels, ordering and NULL placement, id ranges, dialect type mapping, concurrency, `invariants.sql` format) are in [`../CONVENTIONS.md`](../CONVENTIONS.md); this spec cites them as "CONVENTIONS section N". Coverage ids are the ids of `maturity/taxonomy.toml`; the provisional ids earlier drafts used are mapped in [`../ID-MAP.md`](../ID-MAP.md).

App-specific additions: none beyond `NOW` (section 1), the anchor rows and shape table of section 5, and the **[D]** dialect notes in the sections that use them.


## 1. Domain

Appointment booking for a chain of clinics, studios and meeting rooms in six time zones. Each resource (a room, a staff member) has weekly opening hours in local wall-clock time, closures on local dates, and bookings stored as UTC instants. Customers book services of fixed duration on a 15-minute grid, hold a slot while paying, book recurring series, and join waitlists. Two booking channels (web and a calendar sync) race for the same slots all day. Data covers 2023 to 2028.

**What it stresses:** time zones and daylight-saving gaps and overlaps (including the 30-minute shift at Lord Howe and the +12:45/+13:45 offsets of Chatham); conversion between local dates/times and UTC instants in both directions; date arithmetic (ISO weeks, leap days, months without day 31); half-open interval overlap queries; double-booking prevention by a unique key on slot rows and the race it creates; holds that expire; rescheduling in a transaction; renumbering under a unique constraint; case-normalised unique e-mail; Unicode names in NFC and NFD.

`NOW` = `2026-03-06T15:00:00.000000Z` (Friday 10:00 in New York, two days before the US spring-forward).

### 1.1 Time rules

These rules are part of the spec (cited as T1–T12); both implementations apply them in application code. The database stores only UTC instants, local dates and local wall-clock times; no dialect's time-zone functions are used (**[D]** SQLite has none).

- **T1 Zone data.** IANA rules as in tzdata `2026e` for the six zones below, 2023–2028. Ruby uses `tzinfo` with `tzinfo-data` pinned to a release carrying those rules; Rust uses a tz library with bundled data of the same rules. The transitions in this range were checked with Python `zoneinfo` against tzdata 2026e on the planning host; any implementation whose data differs in this range is misconfigured.

  | Location | Zone | Standard / DST | 2026 transitions (local) |
  |---|---|---|---|
  | New York | `America/New_York` | −05:00 / −04:00 | 03-08 02:00→03:00 (gap); 11-01 02:00→01:00 (overlap) |
  | London | `Europe/London` | +00:00 / +01:00 | 03-29 01:00→02:00; 10-25 02:00→01:00 |
  | Lord Howe | `Australia/Lord_Howe` | +10:30 / +11:00 | 04-05 02:00→01:30 (30-min overlap); 10-04 02:00→02:30 (30-min gap) |
  | Chatham | `Pacific/Chatham` | +12:45 / +13:45 | 04-05 03:45→02:45; 09-27 02:45→03:45 |
  | Kolkata | `Asia/Kolkata` | +05:30, no DST | — |
  | São Paulo | `America/Sao_Paulo` | −03:00, no DST since 2019 | — |

- **T2 Local → instant.** A local date and wall-clock time is resolved with the UTC offset in effect **immediately before** the nearest transition: a time inside a gap therefore moves forward by the gap's length (New York 2026-03-08 02:30 → 03:30 EDT), and a time inside an overlap takes the **earlier** of its two instants (New York 2026-11-01 01:30 → the EDT one). Outside transitions the resolution is unique.
- **T3 Instant → local.** An instant's local date and time are those of its zone at that instant. `local_date` columns hold the local date of `starts_at`.
- **T4 Grid.** Slots are 15 minutes long and start at UTC instants whose minutes are 00, 15, 30 or 45 with zero seconds. All six zones have offsets that are multiples of 15 minutes, so the grid is also the local quarter-hour grid.
- **T5 Opening intervals.** For a resource and a local date *d*, each `weekly_hours` row with `weekday` = ISO weekday of *d* (Monday 1 … Sunday 7) gives the half-open instant interval [T2(*d*, `opens_at`), T2(*d*, `closes_at`)). Its length in minutes may differ from `closes_at − opens_at` on transition days.
- **T6 Occupancy.** A booking occupies [`starts_at`, `ends_at` + service `buffer_minutes`). `ends_at` = `starts_at` + `duration_minutes` (elapsed time, not wall clock). Its slot rows are every grid slot start in that interval.
- **T7 Blocking.** A booking blocks its slots if its status is `confirmed`, `completed` or `no_show`, or `held` with `hold_expires_at > NOW`. A `held` booking with `hold_expires_at ≤ NOW` is **stale**: its slots still exist until something expires it, and a writer that needs one of them must expire it first in its own transaction (status `expired`, slots deleted).
- **T8 Availability.** For a service of duration *D* and buffer *B* on a resource and local date *d*: every grid instant *t* with *t* ≥ NOW, [*t*, *t* + *D* + *B*) inside one opening interval of *d*, no closure for (location, *d*) or (resource, *d*), and no blocking booking on any slot of [*t*, *t* + *D* + *B*). Ordered by *t*.
- **T9 Overlap.** Intervals [a, b) and [c, d) overlap iff a < d and c < b. Touching intervals do not overlap.
- **T10 Display.** Local times are written `YYYY-MM-DDTHH:MM:SS±HH:MM` with the offset in effect at that instant (UTC as `+00:00`, never `Z`), no fractional seconds. Instants are written per CONVENTIONS section 3.
- **T11 Series expansion.** Occurrence local dates from `starts_on` through `until_on` inclusive: `daily` every `interval` days from `starts_on`; `weekly` the dates with ISO weekday `weekday` whose whole-week distance from the first such date on or after `starts_on` is a multiple of `interval`; `monthly` day `day_of_month` of every `interval`-th month from the month of `starts_on`, **skipping** months that lack that day (no clamping). Each occurrence starts at T2(date, `local_start_time`) in the resource's location zone.
- **T12 ISO weeks.** Week `YYYY-Www` runs Monday 00:00 to next Monday 00:00 local; its length in minutes is 10080 ± the DST shift inside it.

## 2. Schema

Ten tables. All `timestamp` columns are UTC instants (CONVENTIONS section 7); `date` and `time` columns are local and carry no zone.

### 2.1 `locations`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `name` | string(100) | no | | UQ |
| `time_zone` | string(64) | no | | IANA name |
| `created_at`, `updated_at` | timestamp | no | | |

### 2.2 `resources`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `location_id` | bigint | no | | FK → `locations.id` |
| `name` | string(100) | no | | UQ with `location_id` |
| `kind` | string(16) | no | | `CHECK IN ('room','staff','equipment')` |
| `active` | boolean | no | true | |
| `created_at`, `updated_at` | timestamp | no | | |

### 2.3 `services`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `location_id` | bigint | no | | FK → `locations.id` |
| `name` | string(100) | no | | UQ with `location_id` |
| `duration_minutes` | integer | no | | `CHECK (duration_minutes > 0 AND duration_minutes % 15 = 0)` |
| `buffer_minutes` | integer | no | 0 | `CHECK (buffer_minutes >= 0 AND buffer_minutes % 15 = 0)` |
| `price` | decimal(10,2) | no | | |
| `active` | boolean | no | true | |

### 2.4 `weekly_hours`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `resource_id` | bigint | no | | FK → `resources.id` ON DELETE CASCADE |
| `weekday` | smallint | no | | `CHECK BETWEEN 1 AND 7` (ISO) |
| `opens_at` | time | no | | local wall clock, minutes in {00,15,30,45} |
| `closes_at` | time | no | | `CHECK (closes_at > opens_at)`; no interval crosses midnight |

UQ `(resource_id, weekday, opens_at)`.

### 2.5 `closures`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `location_id` | bigint | no | | FK → `locations.id` |
| `resource_id` | bigint | yes | NULL | FK → `resources.id`; NULL = whole location |
| `local_date` | date | no | | |
| `reason` | string(200) | no | | |

Index `ix_closures (location_id, local_date)`. **[D]** A unique key over `(location_id, resource_id, local_date)` would not stop duplicate whole-location closures, because NULLs are distinct in unique indexes on both dialects; the app tolerates duplicates instead (B15 sees them).

### 2.6 `customers`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `email` | string(254) | no | | UQ; stored lower-cased (ASCII lower-casing only) |
| `name` | string(100) | no | | stored as entered; no Unicode normalisation |
| `time_zone` | string(64) | yes | NULL | for display; NULL = the location's zone |
| `created_at`, `updated_at` | timestamp | no | | |

### 2.7 `series`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `label` | string(64) | yes | NULL | UQ; set on anchors and on series created by the calendar sync |
| `customer_id` | bigint | no | | FK → `customers.id` |
| `resource_id` | bigint | no | | FK → `resources.id` |
| `service_id` | bigint | no | | FK → `services.id` |
| `freq` | string(8) | no | | `CHECK IN ('daily','weekly','monthly')` |
| `interval` | smallint | no | 1 | `CHECK >= 1`. **`interval` is a keyword in PostgreSQL.** |
| `weekday` | smallint | yes | NULL | set iff weekly |
| `day_of_month` | smallint | yes | NULL | set iff monthly, 1–31 |
| `local_start_time` | time | no | | |
| `starts_on` | date | no | | |
| `until_on` | date | no | | `CHECK (until_on >= starts_on)` |
| `created_at`, `updated_at` | timestamp | no | | |

### 2.8 `bookings`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `resource_id` | bigint | no | | FK → `resources.id` |
| `service_id` | bigint | no | | FK → `services.id` |
| `customer_id` | bigint | no | | FK → `customers.id` |
| `series_id` | bigint | yes | NULL | FK → `series.id` ON DELETE SET NULL |
| `starts_at` | timestamp | no | | on the grid (T4) |
| `ends_at` | timestamp | no | | `CHECK (ends_at > starts_at)` |
| `local_date` | date | no | | T3 of `starts_at` in the location's zone |
| `status` | string(10) | no | | `CHECK IN ('held','confirmed','cancelled','expired','completed','no_show')` |
| `hold_expires_at` | timestamp | yes | NULL | set iff `held` |
| `cancelled_at` | timestamp | yes | NULL | set iff `cancelled` |
| `price` | decimal(10,2) | no | | service price at booking time |
| `notes` | text | yes | NULL | added 2025; NULL on older rows |
| `external_calendar_id` | string(128) | yes | NULL | UQ; added 2025 for calendar sync; anchors use `anchor:*` |
| `lock_version` | integer | no | 0 | |
| `created_at`, `updated_at` | timestamp | no | | |

Indexes: `ix_bookings_resource_time (resource_id, starts_at)`, `ix_bookings_customer (customer_id, starts_at)`, `ix_bookings_local (resource_id, local_date)`.

### 2.9 `booking_slots` (composite key of 2)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `resource_id` | bigint | no | | PK part 1; FK → `resources.id` |
| `slot_start` | timestamp | no | | PK part 2; on the grid |
| `booking_id` | bigint | no | | FK → `bookings.id` ON DELETE CASCADE |

The primary key is the double-booking guard: a second booking of the same slot fails with `unique_violation`, which steps report as `validation:slot_taken`. **[D]** A PostgreSQL exclusion constraint on a time range would be the PG-only alternative; it is not used.

### 2.10 `waitlist_entries`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `resource_id` | bigint | no | | FK → `resources.id` |
| `customer_id` | bigint | no | | FK → `customers.id` |
| `service_id` | bigint | no | | FK → `services.id` |
| `local_date` | date | no | | |
| `earliest` | time | no | | local window start |
| `latest` | time | no | | local window end (latest acceptable **start**) |
| `position` | integer | no | | 1-based; UQ `(resource_id, local_date, position)`. |
| `created_at` | timestamp | no | | |

Also UQ `(resource_id, local_date, customer_id)`.

## 3. Relations

- A location has many resources, services and closures; each belongs to one location. A resource has many weekly-hours rows, closures (optional link), bookings, slot rows, series and waitlist entries.
- A booking belongs to a resource, a service and a customer, and optionally to a series; it has many slot rows (none once cancelled or expired).
- A series belongs to a customer, a resource and a service; it has many bookings.
- A waitlist entry belongs to a resource, a customer and a service.
- A booking's time zone is its resource's location's zone (two hops).

## 4. Invariants

| Id | Invariant |
|---|---|
| booking.inv01 | A booking with status `held`, `confirmed`, `completed` or `no_show` has exactly one slot row per grid slot of its occupancy (T6); `cancelled` and `expired` bookings have none. Checked as: slot count = (`ends_at` − `starts_at`)/15 min + buffer/15 for live statuses, 0 otherwise. |
| booking.inv02 | Every slot row's `resource_id` equals its booking's `resource_id`, and its `slot_start` lies in the booking's occupancy. |
| booking.inv03 | `hold_expires_at` is set iff `held`; `cancelled_at` is set iff `cancelled`. |
| booking.inv04 | `ends_at − starts_at` equals the service's `duration_minutes`. |
| booking.inv05 | `starts_at` and every `slot_start` lie on the 15-minute grid (minute ∈ {0,15,30,45}, second 0, microsecond 0). |
| booking.inv06 | A booking's service belongs to the same location as its resource. |
| booking.inv07 | No two live bookings (statuses of booking.inv01) of one resource overlap in occupancy (implied by the slot key; checked directly as a self-join on `starts_at`/`ends_at` without buffers). |
| booking.inv08 | Waitlist positions per (resource, local date) are exactly 1..n. |
| booking.inv09 | `customers.email` contains no ASCII upper-case letter. |
| booking.inv10 | A series has `weekday` set iff `freq` = `weekly`, and `day_of_month` set iff `freq` = `monthly`. |
| booking.inv11 | `local_date` agrees with `starts_at` in the location zone. **Not expressible in portable SQL** (no zone functions); checked by the harness in application code over all bookings, listed here so it is not forgotten. |

## 5. Seed data (`gen.rs`)

`gen.rs` computes every `starts_at`, `ends_at`, `local_date` and slot row with the T-rules, using the same tz data as T1.

### 5.1 Anchor rows

- **Locations:** `New York`, `London`, `Lord Howe`, `Chatham`, `Kolkata`, `Sao Paulo` with the zones of T1.
- **Resources and weekly hours:**
  - `NY Chair 1` (staff): Mon–Fri 09:00–12:00 and 13:00–18:00; Sat 10:00–16:00.
  - `NY Night Desk` (room): every day 00:00–06:00.
  - `London Room A` (room): Mon–Fri 08:00–20:00.
  - `London Night` (room): every day 00:00–04:00.
  - `Lord Howe Studio` (room): every day 00:00–06:00 and 09:00–17:00.
  - `Chatham Desk` (staff): every day 01:00–06:00.
  - `Kolkata Clinic` (staff): Mon–Sat 09:30–18:30.
  - `Sao Paulo Sala` (room): Mon–Fri 09:00–18:00.
- **Services:** in New York `Haircut 45` (45 min, buffer 15, `60.00`), `Quick 15` (15, 0, `20.00`), `Long 90` (90, 0, `150.00`), `Consult 60` (60, 0, `90.00`); `Consult 60` (60, 0) at every other location with local prices (`75.00`, `5000.00` at Kolkata).
- **Customers:** `alice@example.com` (`Alice Anchor`, zone `America/Los_Angeles`), `bob@example.com` (`Bob Anchor`, zone NULL), `zoe-nfc@example.com` (name `Zoë` with U+00EB), `zoe-nfd@example.com` (name `Zoë` with `e` + U+0308), `wait1@example.com` … `wait4@example.com`, `race01@example.com` … `race32@example.com`.
- **Bookings** (identified by `external_calendar_id`):
  - `anchor:ny-mon-10`: `NY Chair 1`, local 2026-03-09 10:00, `Haircut 45`, alice, confirmed (occupies 10:00–11:00 local).
  - `anchor:ny-stale-hold`: `NY Chair 1`, 2026-03-10 14:00, `Quick 15`, bob, held, `hold_expires_at` NOW − 5 min.
  - `anchor:ny-live-hold`: `NY Chair 1`, 2026-03-10 15:00, `Quick 15`, bob, held, `hold_expires_at` NOW + 10 min.
  - `anchor:ny-cancel-me`: `NY Chair 1`, 2026-03-11 09:00, `Consult 60`, alice, confirmed.
  - `anchor:london-collide`: `London Room A`, 2026-03-31 09:00, `Consult 60`, bob, confirmed.
  - `anchor:gf-1`, `anchor:gf-2`, `anchor:gf-3`: `London Room A` on 2026-04-03 at 09:00, 11:00, 15:00, confirmed.
  - `anchor:leap-1`, `anchor:leap-2`: `Kolkata Clinic` on 2028-02-29 at 10:00 and 14:30, confirmed.
  - `anchor:overlap-night`: `NY Night Desk`, starts at the **second** 01:00 on 2026-11-01 (06:00Z), `Consult 60`, confirmed.
  - alice has 30 past bookings (`completed` 26, `no_show` 4) and bob 6 (`completed` 6), all before NOW.
- **Series:** `anchor-weekly-ny` (alice, `NY Chair 1`, `Consult 60`, weekly, Monday, 1, 09:00, 2026-02-02 … 2026-04-27); `anchor-weekly-london` (bob, `London Room A`, `Consult 60`, weekly, Tuesday, 1, 09:00, 2026-03-17 … 2026-04-14); `anchor-monthly-31` (alice, `Kolkata Clinic`, `Consult 60`, monthly, day 31, 10:00, 2026-01-31 … 2026-12-31); `anchor-daily-lordhowe` (bob, `Lord Howe Studio`, `Consult 60`, daily, 1, 02:15, 2026-10-01 … 2026-10-07). None has materialised bookings except `anchor-weekly-ny`, whose occurrences before NOW exist as `completed` bookings.
- **Waitlist:** `NY Chair 1`, 2026-03-09, positions 1–4 for `wait1` … `wait4`, service `Haircut 45`, windows (09:00–11:00), (10:00–10:00), (13:00–17:00), (09:00–17:00).
- **Closures:** `Kolkata Clinic` 2026-03-14 (resource closure); `Sao Paulo` whole location 2026-03-09 **twice** (a duplicate entered by two managers).

### 5.2 Generated rows

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| `locations` | 6 | 6 | 6 | anchors |
| `resources` | 30 | 300 | 3,000 | 5 / 50 / 500 per location, weekly hours drawn from 6 templates |
| `services` | 20 | 60 | 200 | durations 15–180 in steps of 15 |
| `customers` | 5,000 | 50,000 | 500,000 | 15% non-ASCII names; 40% `time_zone` NULL |
| `bookings` | 60,000 | 600,000 | 6,000,000 | 2023-01-01 … 2028-12-31 local; past: completed 88%, no_show 4%, cancelled 8%; future: confirmed 92%, cancelled 7%, held 1%; density peaks 10:00–12:00 and 14:00–16:00 local; ≈ 2% on DST transition days |
| `booking_slots` | ≈ 200,000 | ≈ 2 M | ≈ 20 M | derived |
| `series` | 300 | 3,000 | 30,000 | weekly 80%, daily 10%, monthly 10% |
| `waitlist_entries` | 500 | 5,000 | 50,000 | |
| `closures` | 200 | 2,000 | 20,000 | public holidays per location + random resource closures |

Generated bookings never touch an anchor booking's slots and never fall on a closure. The anchor resources (`NY Chair 1`, `NY Night Desk`, `London Room A`, `London Night`, `Lord Howe Studio`, `Chatham Desk`, `Kolkata Clinic`, `Sao Paulo Sala`) carry no generated bookings from 2026-03-01 onwards; generated resources at the same locations do, so location-wide steps (B07, B11, B12, B19, B36) see generated rows.

### 5.3 Shapes this app must include

| Shape | Table(s) | What `gen.rs` does |
|---|---|---|
| `S.time.dst`, `S.time.range`, `S.time.offset` | `bookings`, `weekly_hours`, `series` | DST gap and overlap days in every DST zone, leap day 2028-02-29, local midnight boundaries, microsecond-free grid instants, non-UTC offsets including +05:30, +10:30, +12:45, +13:45 |
| `S.uni.normalization`, `S.uni.astral`, `S.uni.bidi_invisible` | `customers.name` | NFC/NFD pairs, RTL names, emoji, zero-width joiners |
| `S.str.empty_ws`, `S.str.quoting`, `S.str.like_meta` | `bookings.notes`, `closures.reason` | empty, whitespace-only, quotes, backslash, `%`/`_` |
| `S.null.heavy` | `bookings.notes`, `external_calendar_id`, `customers.time_zone` | NULL on all generated rows |
| `S.sort.ties` | `bookings` | 50 bookings with identical `starts_at` on different resources |
| `S.key.composite2` | `booking_slots` | |
| `S.dec.precision` | `services.price`, `bookings.price` | `0.00`, `99999999.99` |
| `S.rows.empty` | `waitlist_entries`, `closures` | non-anchor rows removed |
| `S.rows.large_1e6` | `booking_slots` | ≥ 10^6 at scale 10 |

## 6. Workload steps

Inputs name anchors; "book" means, in one transaction: resolve the start with T2, compute `ends_at`, `local_date` and the slot list (T6); check the interval lies inside one opening interval and the date has no closure (`validation:outside_hours`, `validation:closed`); expire any stale hold that owns a needed slot (T7); insert the booking (`price` = service price, `created_at` NOW) and its slot rows; a `unique_violation` on a slot row rolls the transaction back and is reported as `{"error":"validation:slot_taken"}`. Steps report a booking as `{external_calendar_id, status, starts_at, ends_at, local_date, local_start}` (**booking shape**), `local_start` per T10 in the location zone, unless they say otherwise.

### 6.1 Reads and time computations

**B01 `location_offsets_now`.** Returns `[{name, time_zone, offset}]` with `offset` the UTC offset at NOW as `±HH:MM`, total order by `name`.

**B02 `availability_normal_day`.** `NY Chair 1`, `Haircut 45`, local 2026-03-09. Returns the available start times as T10 strings, ascending.

**B03 `availability_gap_day`.** `NY Night Desk`, `Consult 60`, local 2026-03-08 (the 02:00–03:00 hour does not exist). Returns `{minutes_open, starts}`: the opening interval's length in minutes and the T10 start strings ascending.

**B04 `availability_overlap_day`.** `NY Night Desk`, `Consult 60`, local 2026-11-01 (01:00–02:00 happens twice; the anchor `anchor:overlap-night` blocks the second 01:00–02:00). Same shape as B03; repeated wall-clock times appear with different offsets.

**B05 `availability_lord_howe_half_hour`.** `Lord Howe Studio`, `Consult 60`, local 2026-04-05 (30-minute overlap) and 2026-10-04 (30-minute gap), morning interval 00:00–06:00 only. Returns `[{date, minutes_open, starts}]` for the two dates in that order.

**B06 `local_to_instant_table`.** For each input (location, local date, local time) — (New York, 2026-03-08, 02:30), (New York, 2026-11-01, 01:30), (London, 2026-03-29, 01:30), (London, 2026-10-25, 01:30), (Lord Howe, 2026-10-04, 02:15), (Lord Howe, 2026-04-05, 01:45), (Chatham, 2026-09-27, 03:00), (Chatham, 2026-04-05, 03:00), (Kolkata, 2026-03-09, 09:30), (Sao Paulo, 2026-11-01, 00:00) — returns `{instant, local}` (T2 then T10 of the result), in input order. Pure computation; included so T2 is checked independently of the ORM.

**B07 `bookings_on_local_date`.** Location New York, local date 2026-03-08, two ways: (a) by the `local_date` column; (b) by `starts_at` in [T2(2026-03-08, 00:00), T2(2026-03-09, 00:00)). Returns `{by_column, by_range, equal}`: id lists in total order by `starts_at`, `id`, and whether they are equal.

**B08 `overlap_query`.** `NY Chair 1`, interval [2026-03-09 10:30, 11:30) local: live bookings (statuses of booking.inv01, holds only if not stale) whose [`starts_at`, `ends_at`) overlaps it per T9. Returns booking-shape list, total order by `starts_at`, `id`. Then the same for [10:45, 11:30) (touching `anchor:ny-mon-10`'s `ends_at` 10:45; buffers are ignored here: no overlap). Value: `{a, b}`.

**B09 `customer_upcoming`.** alice's bookings with `starts_at ≥ NOW` and status `held` or `confirmed`. Returns `[{external_calendar_id, resource, starts_display}]` where `starts_display` is T10 in alice's zone (`America/Los_Angeles`); total order by `starts_at`, `id`.

**B10 `utilization_iso_week`.** London Room A and London Night, ISO week `2026-W13` (2026-03-23 … 2026-03-29, contains the London spring-forward). Returns `[{resource, open_minutes, booked_minutes}]`: `open_minutes` = sum of opening-interval lengths (T5) in the week; `booked_minutes` = minutes of live bookings' [`starts_at`, `ends_at`) inside those intervals. Total order by `resource`.

**B11 `daily_counts_lord_howe`.** Lord Howe location, local dates 2026-04-01 … 2026-04-07: live bookings per `local_date`. Returns `[{date, count}]`, all 7 dates, ascending.

**B12 `leap_day`.** Bookings with `local_date` 2028-02-29 at any location. Returns booking-shape list, total order by `starts_at`, `id`.

**B13 `series_weekly_across_dst`.** Expand `anchor-weekly-ny` (T11). Returns `[{local, instant, booked}]` in date order; `booked` tells whether a non-cancelled booking of that series starts at that instant.

**B14 `series_monthly_31`.** Expand `anchor-monthly-31`. Returns the occurrence local dates ascending (months without a 31st are absent).

**B15 `availability_on_closure`.** `Kolkata Clinic`, `Consult 60`, 2026-03-14 (closed), and `Sao Paulo Sala`, `Consult 60`, 2026-03-09 (duplicate whole-location closure). Returns `{kolkata, sao_paulo, sao_paulo_closures}`: two empty lists and the number of closure rows for Sao Paulo that day.

**B16 `waitlist_view`.** `NY Chair 1`, 2026-03-09. Returns `[{position, email, earliest, latest}]` by `position`.

**B17 `no_show_rates`.** Customers with at least 5 past bookings (`completed` + `no_show`): `{email, total, no_shows, pct}` with `pct` = floor(100 × no_shows / total). Total order by `pct` desc, `email` asc; first 20.

**B18 `busiest_local_hour_2025`.** New York location, live and completed bookings with `local_date` in 2025: count per local start hour (0–23, T3). Returns `[{hour, count}]` for hours with ≥ 1 booking, ascending. Computing the hour in application code is expected.

**B19 `revenue_by_service_q1`.** Completed bookings with `local_date` in 2026-01-01 … 2026-03-31, per service and location: `[{location, service, bookings, revenue}]` (`revenue` sum of `price`, scale 2), total order by `location`, `service`.

**B20 `lead_time`.** For bookings created in 2025 at London: floor of the average whole days between `created_at` and `starts_at` (each difference floored to whole days first). Returns `{bookings, avg_days}`.

### 6.2 Single-connection writes

**B21 `book_normal`.** alice books `NY Chair 1`, `Haircut 45`, local 2026-03-10 10:00, `external_calendar_id` `step-b21`, confirmed. Returns `{booking, slots}`: booking shape and the slot instants ascending (4 slots: 45 min + 15 buffer).

**B22 `book_conflict`.** bob books `NY Chair 1`, `Quick 15`, 2026-03-09 10:30 (inside `anchor:ny-mon-10`). Returns `{"error":"validation:slot_taken"}`; no booking row remains.

**B23 `book_touching`.** bob books `NY Chair 1`, `Quick 15`, 2026-03-09 11:00 (the anchor's occupancy ends at 11:00 because of its buffer). Returns booking shape.

**B24 `book_outside_hours`.** `NY Chair 1`, `Haircut 45`, 2026-03-09 11:30 (would run into the 12:00–13:00 break). Returns `{"error":"validation:outside_hours"}`.

**B25 `book_in_gap`.** bob books `NY Night Desk`, `Consult 60`, local 2026-03-08 02:30 (nonexistent). Returns booking shape (start resolved per T2).

**B26 `book_across_overlap`.** alice books `NY Night Desk`, `Long 90`, local 2026-11-01 00:15. The booking runs through the first 01:00–02:00 and ends before the anchor at the second 01:00. Returns booking shape plus `ends_local` (T10 of `ends_at`): `{booking, ends_local}`.

**B27 `book_over_stale_hold`.** alice books `NY Chair 1`, `Quick 15`, 2026-03-10 14:00 (slot owned by the stale `anchor:ny-stale-hold`). The transaction expires the stale hold first. Returns `{booking, stale_status}`.

**B28 `book_over_live_hold`.** Same at 15:00 (`anchor:ny-live-hold`, not stale). Returns `{"error":"validation:slot_taken"}`.

**B29 `hold_then_confirm`.** bob holds `NY Chair 1`, `Quick 15`, 2026-03-12 16:00 with `hold_expires_at` NOW + 10 min, `external_calendar_id` `step-b29`; then confirms it (status `confirmed`, `hold_expires_at` NULL, `lock_version` + 1). Returns `[booking shape after hold, booking shape after confirm]`.

**B30 `expire_holds`.** Every `held` booking with `hold_expires_at ≤ NOW` becomes `expired` and loses its slots, in one transaction. Returns `{expired, anchor_ids}` (`anchor_ids` the `external_calendar_id`s starting with `anchor:` ascending).

**B31 `cancel_and_rebook`.** Cancel `anchor:ny-cancel-me` (`cancelled_at` NOW, slots deleted), then bob books the same slot with `Consult 60`. Returns `{cancelled, rebooked}` as booking shapes.

**B32 `reschedule_with_fallback`.** Move `anchor:ny-mon-10` to 2026-03-09 14:00 in one transaction (delete old slots, insert new, update times, `lock_version` + 1): succeeds. Then, separately, move it to 2026-03-10 15:00 (taken by the live hold): the transaction rolls back and the booking keeps its original time. Returns `{first, second, after}`: booking shape, the error object, booking shape read afterwards.

**B33 `reschedule_stale_version`.** Move `anchor:ny-mon-10` expecting `lock_version` 5 (actual 0). Returns `{"error":"stale"}`.

**B34 `materialize_series_with_collisions`.** Materialise `anchor-weekly-london` (T11): each occurrence is booked (confirmed, `series_id` set, `external_calendar_id` `series:anchor-weekly-london:<local date>`) in its own savepoint inside one transaction; an occurrence that hits `slot_taken` is skipped. Returns `{booked:[…local dates], skipped:[…local dates]}` ascending.

**B35 `materialize_series_gap`.** Materialise `anchor-daily-lordhowe` the same way. Returns the list of booking shapes, ascending by `starts_at` (the 2026-10-04 occurrence starts at the T2-resolved time).

**B36 `close_location_day`.** Add a whole-location closure for London on 2026-04-03 (`Good Friday`) and cancel every live booking with that `local_date` at London resources, in one transaction. Returns `{closure_added, cancelled:[…external_calendar_ids ascending]}`.

**B37 `waitlist_promote`.** After cancelling `anchor:ny-mon-10` (same transaction), offer its time to the waitlist for `NY Chair 1` on 2026-03-09: the lowest-position entry whose window contains the freed start (10:00) and whose service fits gets booked (`external_calendar_id` `wait:<email>`), its entry is deleted, and the positions of later entries are decreased by one so they stay 1..n. Returns `{booked_email, waitlist:[{position, email}]}`. **[D]** Both dialects check unique keys per row during a multi-row `UPDATE`, so `position = position − 1` must be applied in ascending order or via a temporary offset; the result must be the same.

**B38 `customer_email_case`.** Create customer `Alice@Example.COM` / `Alice Again`: the e-mail is lower-cased and collides. Returns `{"error":"unique_violation"}`.

**B39 `unicode_name_exact`.** Customers whose `name` equals the NFC string `Zoë` (U+00EB). Returns the e-mails ascending (`zoe-nfc@example.com` only; NFD is a different string). **[D]** The comparison is byte-exact; NFD is a different string.

### 6.3 Concurrency

**B40 `race_same_slot`** (C: 8, E: unique-violation race). 8 tasks (customers `race01`–`race08`) book `NY Chair 1`, `Quick 15`, 2026-03-12 09:00 after a barrier. Returns `{outcomes, bookings}`: outcomes sorted (`"booked"` once, `"slot_taken"` seven times by design), bookings = live bookings at that slot.

**B41 `race_partial_overlap`** (C: 2, E: unique-violation race). Task A books `Long 90` at 2026-03-12 13:00, task B `Haircut 45` at 14:00 (overlap on 14:00–14:30). Returns `{outcomes, bookings}` as in B40.

**B42 `race_distinct_slots`** (C: 32). Customers `race01`–`race32` book `Quick 15` on `NY Chair 1` at 32 consecutive slots from 2026-03-13 09:00 (skipping 12:00–13:00; 12 morning and 20 afternoon slots, the last starting at 17:45). Returns `{outcomes, slots}`: all `"booked"`, 32 slot rows.

**B43 `lock_wait_on_uncommitted_slot`** (C: 2, E: lock wait timeout). Task A inserts a booking at 2026-03-12 10:00 and its slots and waits at a barrier without committing. Task B, with a 200 ms lock timeout, books the same slot: its slot insert waits on A's uncommitted key and times out. A then commits. Returns `{b, a_committed}`: `{"error":"lock_timeout"}` and `true`. **[D]** On SQLite B gets SQLite busy, reported as `lock_timeout`.

**B44 `window_functions`.** Live bookings (statuses of booking.inv01) of `NY Chair 1`, `London Room A` and `Lord Howe Studio`, windowed per resource: `n` = row_number by (`starts_at`, `id`), `rank` and `dense` over `local_date`, `next` = lead of `local_date` in start order. Returns `[{resource, date, n, rank, dense, next}]` for `n <= 3`, total order by resource name, `starts_at`, `id`.

**B45 `advisory_lock_contention`** (PostgreSQL). Two pooled connections contend for session-level advisory key 7300045: A takes it, B's try fails, A releases, B takes it, B releases, A's second release reports it was not held. Returns the six booleans `{a_first, b_blocked, a_release, b_second, b_release, a_release_again}`. **[D]** SQLite has no advisory locks: `{"unsupported":true}`. Tstzrange exclusion and `skip_locked` claiming are covered by the `listings` (R09, R11) and `jobs` apps.

## 7. Coverage summary

| Step | S | C | E |
|---|---|---|---|
| B01 | S.time.dst, S.time.range, S.time.offset | pool | |
| B02–B05 | S.time.dst, S.time.range, S.time.offset, S.sort.ties | pool | |
| B06 | S.time.dst, S.time.range, S.time.offset | — (pure) | |
| B07 | S.time.dst, S.time.range, S.time.offset | pool | |
| B08 | S.time.dst, S.time.range, S.time.offset | pool | |
| B09 | S.time.dst, S.time.range, S.time.offset, S.null.heavy | pool | |
| B10–B12 | S.time.dst, S.time.range, S.time.offset | pool | |
| B13–B14 | S.time.dst, S.time.range, S.time.offset | pool | |
| B15 | S.rows.empty, S.time.dst, S.time.range, S.time.offset | pool | |
| B16 | S.rows.empty | pool | |
| B17–B20 | S.dec.precision, S.sort.ties, S.rows.large_1e6 | pool | |
| B21–B26 | S.time.dst, S.time.range, S.time.offset, S.key.composite2 | transaction | unique (expected `slot_taken`) |
| B27–B28 | S.time.dst, S.time.range, S.time.offset | transaction | |
| B29–B31 | S.time.dst, S.time.range, S.time.offset, S.key.composite2 | transaction | |
| B32 | S.key.composite2 | transaction + rollback | unique |
| B33 | | transaction | stale |
| B34–B35 | S.time.dst, S.time.range, S.time.offset | savepoint per occurrence (depth 1) | unique inside savepoint |
| B36 | S.time.dst, S.time.range, S.time.offset | transaction | |
| B37 | | transaction | transient unique on renumber |
| B38 | S.str.empty_ws, S.str.quoting, S.str.like_meta | | unique |
| B39 | S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | | |
| B40 | S.key.composite2 | concurrent 8 | unique race |
| B41 | S.key.composite2 | concurrent 2 | unique race |
| B42 | S.key.composite2 | concurrent 32 | |
| B43 | | concurrent 2 | lock timeout |

Shapes used by data rather than a specific step: `S.uni.normalization`, `S.uni.astral`, `S.uni.bidi_invisible`, `S.str.empty_ws`, `S.str.quoting`, `S.str.like_meta`, `S.null.heavy` (§5.3) across all reads that return names or notes; `S.rows.large_1e6` on `booking_slots` at scale 10/100.

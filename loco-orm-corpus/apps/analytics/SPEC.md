# analytics: privacy-friendly web analytics

Corpus app spec, unit M-O1a. ORM-neutral: no Ruby, no Rust, no ORM API names. **Read Appendix A (shared conventions) before anything else.**

`NOW = 2025-01-01T00:30:00.000000Z`. ISO week 2025-W01 began on Monday 2024-12-30; in `America/Los_Angeles` it is still 2024-12-31.

## 1. Domain

A hosted web-analytics product (Plausible-style) since 2019: customers register properties (websites); a tracking script sends events in batches; events are grouped into visits per visitor; nightly jobs build daily rollups; customers define goals and funnels; old data is purged by retention and can be imported from a previous provider in resumable chunks.

**What it stresses** (PLAN §5A.3: wide tables, bulk insert, time-bucketed aggregates, window functions, big scans), expanded:
- **Wide tables**: `events` has 30 columns, half nullable, mixing every logical type; `visits` is NULL-heavy. Column-order and NULL mapping errors show up immediately.
- **Bulk insert**: 1,000-row batches with multi-row `INSERT`, upserts keyed on natural keys, `INSERT … SELECT` rollups, resumable chunked imports with a failing chunk.
- **Time-bucketed aggregates**: by UTC day and hour, by local day across DST (a 25-hour day), by ISO week, gap-filled series; each dialect needs different date SQL.
- **Window functions**: `ROW_NUMBER`, `LAG`, running sums, `DENSE_RANK`, median by row numbering, first-touch attribution, retention cohorts.
- **Big scans**: a 10^7-row event table at scale 100 walked by keyset, streamed with a digest, aggregated under a statement timeout, read from a replica.
- Events have **no foreign keys** (ingest must never fail on a deleted visit), so invariants carry the integrity; floats, bigints at the bounds, decimals at scale 4, `uuid` as text, JSON property bags.

## 2. Schema

Ten tables. Logical types per A.7. Revenue columns are **[sqlite-decimal]**.

### 2.1 `properties`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| domain | string(253) | no | | U; lowercase; MySQL `utf8mb4_bin` |
| name | string(100) | no | | |
| time_zone | string(64) | no | `'UTC'` | IANA |
| currency | string(3) | no | `'USD'` | |
| retention_days | int | yes | | NULL = keep forever |
| public | bool | no | `FALSE` | |
| archived_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.2 `visitors`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| property_id | ref → properties | no | | FK CASCADE |
| anonymous_id | uuid_s | no | | U `(property_id, anonymous_id)` |
| first_seen_at | timestamp | no | | |
| last_seen_at | timestamp | no | | |
| country_code | string(2) | yes | | |
| region | string(100) | yes | | |
| city | string(100) | yes | | |
| device | enum_str(desktop, mobile, tablet, bot, unknown) | no | `'unknown'` | |
| browser | string(50) | yes | | |
| os | string(50) | yes | | |
| screen_scale | double | yes | | devicePixelRatio, e.g. 1, 1.5, 2.625 |
| visits_count | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

### 2.3 `visits`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| property_id | ref → properties | no | | FK CASCADE; IX `(property_id, started_at, id)` |
| visitor_id | ref → visitors | no | | FK CASCADE; IX |
| started_at | timestamp | no | | |
| ended_at | timestamp | yes | | NULL = open |
| landing_path | string(2048) | no | | |
| exit_path | string(2048) | yes | | |
| referrer_host | string(253) | yes | | NULL = direct |
| utm_source | string(255) | yes | | |
| utm_medium | string(255) | yes | | |
| utm_campaign | string(255) | yes | | |
| utm_term | string(255) | yes | | |
| utm_content | string(255) | yes | | |
| pageviews | int | no | `0` | |
| events_count | int | no | `0` | all events incl. pageviews |
| duration_s | int | yes | | NULL while open |
| bounced | bool | yes | | tri-state: NULL while open |
| revenue | decimal(14,4) | no | `0.0000` | |
| created_at, updated_at | timestamp | no | | |

### 2.4 `events` (wide, no foreign keys)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| property_id | bigint | no | | **no FK**; IX `(property_id, occurred_at, id)` |
| visit_id | bigint | no | | **no FK**; IX `(visit_id, occurred_at, id)` |
| visitor_id | bigint | no | | **no FK** |
| name | string(100) | no | | `pageview` or custom (`signup`, `purchase`, …); IX `(property_id, name, occurred_at)` |
| occurred_at | timestamp | no | | client time, clamped to `[received_at − 24h, received_at]` |
| occurred_on | date | no | | UTC date of `occurred_at` (denormalised for partition-style filters) |
| received_at | timestamp | no | | |
| path | string(2048) | no | | MySQL `utf8mb4_bin` |
| query_string | string(2048) | yes | | |
| title | string(500) | yes | | |
| referrer_url | string(2048) | yes | | |
| referrer_host | string(253) | yes | | |
| utm_source | string(255) | yes | | |
| utm_medium | string(255) | yes | | |
| utm_campaign | string(255) | yes | | |
| country_code | string(2) | yes | | |
| device | enum_str(desktop, mobile, tablet, bot, unknown) | no | `'unknown'` | |
| browser | string(50) | yes | | |
| browser_version | string(20) | yes | | |
| os | string(50) | yes | | |
| os_version | string(20) | yes | | |
| screen_width | smallint | yes | | |
| screen_height | smallint | yes | | |
| viewport_width | smallint | yes | | |
| duration_ms | int | yes | | engagement time |
| scroll_depth | smallint | yes | | 0-100 |
| revenue | decimal(14,4) | yes | | |
| value_int | bigint | yes | | arbitrary custom metric, full signed 64-bit range |
| properties | json | yes | | custom props, flat object of strings |
| is_bot | bool | no | `FALSE` | |

No `created_at`/`updated_at` (append-only, `received_at` serves). The width (30 columns) is the S.wide shape and holds for every row.

### 2.5 `daily_rollups`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| property_id | ref → properties | no | | FK CASCADE |
| day | date | no | | UTC |
| metric | enum_str(pageviews, visits, visitors, events, revenue) | no | | |
| dimension | string(300) | no | `''` | `''` = total; else `path:<path>` or `source:<host>`; empty string sentinel instead of NULL so it can be in the PK |
| value | bigint | no | | for `revenue`: units of 0.0001 (scaled integer) |
| updated_at | timestamp | no | | |

PK `(property_id, day, metric, dimension)`. `dimension` is MySQL `utf8mb4_bin`; 300 chars keep the PK under MySQL's 3072-byte key limit (8 + 3 + ~40 + 1200 bytes). Paths longer than 290 characters are truncated to 290 in the dimension.

### 2.6 `goals`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| property_id | ref → properties | no | | FK CASCADE |
| kind | enum_str(pageview, event) | no | | |
| path_pattern | string(2048) | yes | | for pageview goals: SQL `LIKE` pattern, `*` in the UI mapped to `%`, literal `%`/`_` escaped (2.11) |
| event_name | string(100) | yes | | for event goals |
| display_name | string(100) | no | | |
| created_at, updated_at | timestamp | no | | |

`CHECK ((kind = 'pageview' AND path_pattern IS NOT NULL AND event_name IS NULL) OR (kind = 'event' AND event_name IS NOT NULL AND path_pattern IS NULL))`.

### 2.7 `goal_conversions`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| goal_id | ref → goals | no | | FK CASCADE |
| visit_id | ref → visits | no | | FK CASCADE |
| converted_at | timestamp | no | | first matching event's `occurred_at` |
| revenue | decimal(14,4) | yes | | |

U `(goal_id, visit_id)`.

### 2.8 `funnels` and 2.9 `funnel_steps`

`funnels`: id PK; property_id ref → properties CASCADE; name string(100) not null; window_minutes int not null default `30`; created_at, updated_at.

`funnel_steps`: id PK; funnel_id ref → funnels CASCADE; position int not null; goal_id ref → goals RESTRICT; U `(funnel_id, position)`; created_at, updated_at.

### 2.10 `import_jobs`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| property_id | ref → properties | no | | FK CASCADE |
| source | enum_str(csv, ga4, legacy) | no | | |
| status | enum_str(queued, running, failed, completed) | no | `'queued'` | |
| total_rows | int | yes | | |
| imported_rows | int | no | `0` | |
| cursor | string(255) | yes | | last committed source key; resumable |
| error | text | yes | | |
| started_at | timestamp | yes | | |
| finished_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

`cursor` is a SQL keyword chosen on purpose (S.ident): implementations must quote identifiers. Whether any of the three dialects rejects it unquoted in column position is **unverified**; quoting is harmless either way.

### 2.11 Rules

- **Visit sessionisation** (used by `gen.rs` and ingest): an event belongs to the visitor's latest visit if that visit is open and its last event is at most 30 minutes before; else a new visit starts. On close, `duration_s = floor((last event − started_at) / 1 s)`, `bounced = (pageviews = 1 AND events_count = 1)`.
- **Bot events** (`is_bot`) are stored but excluded from every metric unless a step says otherwise.
- **LIKE escaping** as cms 2.11.
- **Local day** of an instant in a property's time zone: per the IANA database (version **unverified** to match across Ruby `tzinfo` and Rust `chrono-tz`).

## 3. Relations

- A property **has many** visitors, visits, goals, funnels, import jobs, rollups; events by `property_id` (no FK: a manual relation).
- A visitor **belongs to** a property; **has many** visits; events by `visitor_id`.
- A visit **belongs to** a property and a visitor; **has many** events (manual, by `visit_id`) and goal conversions.
- A goal **has many** conversions and funnel steps; a funnel **has many** steps ordered by `position` and **many goals through** steps.

## 4. Invariants

| Id | Statement |
|---|---|
| analytics.inv01 | `occurred_on` = UTC date of `occurred_at`. **[dialect variants]** |
| analytics.inv02 | A visit's `events_count` and `pageviews` equal its events (all, and `name = 'pageview'`); bots included (counters are raw). |
| analytics.inv03 | An event's `property_id` and `visitor_id` equal its visit's. |
| analytics.inv04 | A visit's `revenue` = Σ event revenue (NULL as 0); exact on Postgres/MySQL, tolerance 0.00005 on SQLite. |
| analytics.inv05 | `visitors.visits_count` equals their visits; `first_seen_at` ≤ every visit start; `last_seen_at` ≥ every visit start. |
| analytics.inv06 | A goal conversion's goal and visit belong to the same property. |
| analytics.inv07 | Funnel step positions are 1..n contiguous. |
| analytics.inv08 | A `pageviews` total rollup (`dimension ''`) equals the non-bot pageview events of that property and UTC day, for days before NOW's day. The query takes NOW's UTC date as the bind parameter `:now_day` (the only parameterised invariant). |
| analytics.inv09 | `imported_rows ≤ total_rows` when set; `completed` ⇒ `imported_rows = total_rows` and `finished_at` set. |
| analytics.inv10 | `ended_at IS NULL` ⇔ `bounced IS NULL` ⇔ `duration_s IS NULL`. |
| analytics.inv11 | Every event's visit exists (the missing FK). |

## 5. Seed data (`gen.rs`)

### 5.1 Anchor rows

**properties**

| id | domain | time_zone | retention_days | archived_at |
|---|---|---|---|---|
| 1 | shop.example.test | America/Los_Angeles | NULL | |
| 2 | blog.example.test | UTC | 365 | |
| 3 | old.example.test | Europe/Berlin | 30 | 2024-06-01T00:00:00Z |
| 4 | empty.example.test | Asia/Kolkata (+05:30) | NULL | |

**visitors** (property 1 unless stated; `anonymous_id` `00000000-0000-4000-8000-0000000000NN` with NN = id)

| id | device | country | screen_scale | first_seen_at |
|---|---|---|---|---|
| 1 | desktop | US | 1 | 2024-10-01T08:00:00Z |
| 2 | mobile | DE | 2.625 | 2024-12-30T07:59:59.999999Z |
| 3 | mobile | NULL | NULL | 2024-12-31T23:30:00Z |
| 4 | bot | US | 1 | 2024-12-31T12:00:00Z |
| 5 | tablet (property 2) | JP | 1.5 | 2024-11-03T08:30:00Z |
| 6 | desktop | FR | 0.1 | 2024-11-03T09:30:00Z |

**visits** and **events**: `gen.rs` produces them from this event script (property 1 unless stated; each line one event; visits by 2.11; `received_at = occurred_at + 2 s`; columns not named are NULL or default):

| # | visitor | occurred_at | name | path | referrer_host | utm (source/medium/campaign) | revenue | other |
|---|---|---|---|---|---|---|---|---|
| e1 | 1 | 2024-10-01T08:00:00Z | pageview | / | google.com | | | |
| e2 | 1 | 2024-10-01T08:05:00Z | pageview | /pricing | | | | |
| e3 | 1 | 2024-10-01T08:06:00Z | signup | /signup | | | | properties `{"plan":"pro"}` |
| e4 | 1 | 2024-12-31T23:59:59.999999Z | pageview | /blog/2024 | news.ycombinator.com | hn / social / launch | | |
| e5 | 1 | 2025-01-01T00:00:00Z | purchase | /checkout | | | 49.9900 | duration_ms 120000 |
| e6 | 2 | 2024-12-30T07:59:59.999999Z | pageview | /Pricing | | newsletter / email / NULL | | |
| e7 | 2 | 2024-12-30T09:00:00Z | pageview | /pricing | | | | |
| e8 | 3 | 2024-12-31T23:30:00Z | pageview | /100%_off | NULL | | | value_int 9223372036854775807 |
| e9 | 3 | 2024-12-31T23:31:00Z | purchase | /checkout | | | 0.0001 | value_int −9223372036854775808 |
| e10 | 4 | 2024-12-31T12:00:00Z | pageview | / | | | | is_bot true |
| e11 | 5 (prop 2) | 2024-11-03T08:30:00Z | pageview | /post | | | | |
| e12 | 6 | 2024-11-03T09:30:00Z | pageview | /café | t.co | | | properties `{"ref":"x","note":"ünï"}` |
| e13 | 6 | 2024-11-03T09:45:00Z | purchase | /checkout | | | 1234567890.1235 | |

Visit 1 = e1-e3 (closed), visit 2 = e4-e5 (open: its last event is exactly 30 minutes before NOW, the boundary case), visit 3 = e6, visit 4 = e7 (e7 is 60 min after e6), visit 5 = e8-e9 (closed, last event 59 minutes before NOW), visit 6 = e10, visit 7 = e11, visit 8 = e12-e13. A visit is closed when its last event is more than 30 minutes before NOW. e12 and e13 bracket the America/Los_Angeles DST end (2024-11-03 09:00Z): both fall on local 2024-11-03, a 25-hour day.

**goals** (property 1): 1 pageview `/checkout` "Checkout"; 2 event `purchase` "Purchase"; 3 pageview `/blog/%` "Blog"; 4 pageview `/100\%\_off` "Promo page" (escaped literal); 5 event `signup` "Signup". **goal_conversions**: computed by the goal backfill rule (analytics.38) over anchor events.

**funnels**: 1 property 1 "Checkout funnel", window 60: steps 1 → goal 3, 2 → goal 1, 3 → goal 2.

**daily_rollups**: computed for property 1 for every UTC day before NOW's day that has events, metrics `pageviews`, `visits`, `visitors`, `revenue`, dimensions `''` and `path:<path>`.

**import_jobs**: 1 property 2 `csv` completed 500/500; 2 property 2 `ga4` failed, total 10,000, imported 4,000, cursor `'4000'`, error `'row 4001: invalid timestamp'`; 3 property 1 `legacy` queued.

### 5.2 Bulk rows (ids from 1000; properties 1 and 2, 80/20)

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| visitors | 5,000 | 50,000 | 500,000 | device 55/38/5/1/1 %; 25 % country NULL; screen_scale from {1, 1.25, 1.5, 2, 2.625, 3} |
| visits | 12,000 | 120,000 | 1,200,000 | started_at over the last 400 days, diurnal curve in the property's zone; 60 % direct (referrer NULL); utm columns NULL 85 %; 45 % bounced; 1 % open |
| events | 100,000 | 1,000,000 | 10,000,000 | 80 % pageview; paths Zipf over 2,000 paths; 2 % bots; 3 % with revenue (log-normal 1-500, scale 4); properties JSON 10 %; scroll_depth and duration_ms 50 % NULL |
| daily_rollups | derived | | | for every day before NOW's day |
| goals | 10 | 50 | 200 | |
| goal_conversions | derived | | | |
| funnels / steps | 3 / 10 | 10 / 35 | 50 / 180 | |
| import_jobs | 5 | 20 | 50 | |

### 5.3 Shapes per table

| S id | Where | What |
|---|---|---|
| S.wide | events | the 30-column row, always |
| S.null_heavy | visits, events | shape rows with every nullable column NULL |
| S.ties | events.occurred_at | 500 events with one identical `occurred_at` in property 1 |
| S.time | events | `.999999` before midnight, DST instants in the property's zone, leap day 2024-02-29 |
| S.float | visitors.screen_scale | 0.1, 1/3 (0.3333333333333333), 1e-300, 1.7976931348623157e308, −0.0; NaN and ±inf are **not** stored (MySQL rejects them, A.7) but appear as ingest inputs in analytics.47 |
| S.int_bounds | events.value_int, screen_width | bigint min/max (anchors e8, e9); smallint 32767; `duration_ms` 2147483647 |
| S.decimal | revenue | 0.0001, 9999999999.9999 (max of 14,4), values ending in `5` at the fifth place in sums of three |
| S.json | events.properties | `{}`, key with `.` and `$` (JSON path quoting), non-ASCII values, 100 keys |
| S.unicode | paths, titles | `/café` NFC and NFD distinct rows (binary paths), emoji paths |
| S.string_edge | paths | `''` query_string vs NULL, 2048-char path, `%`, `_`, `\` |
| S.ident | import_jobs.cursor | always (column name) |
| S.in_list | analytics.30 | |
| S.large | events | scale 100 = 10^7 |
| S.single | property 4 | one visitor with one visit and one event (shape rows) |

### 5.4 S.empty

With `S.empty`, properties, goals, funnels and funnel steps keep their anchors; visitors, visits, events, rollups, conversions and import jobs are empty.

## 6. Workload steps

Unless stated: property 1, bots excluded, range `[2024-12-01T00:00:00Z, NOW)` called **R**. "UTC day expression": Postgres `CAST(occurred_at AS date)`, MySQL `DATE(occurred_at)`, SQLite `date(occurred_at)`. Ratios are printed as numerator and denominator.

### Reads

**analytics.01 overview**. In: R. Does: one query: pageviews, visits (distinct `visit_id`), visitors (distinct `visitor_id`), and bounced visits among visits started in R (separate query on `visits`). Out: `{"pageviews","visits","visitors","bounced","visits_closed"}` (bounce rate = bounced / visits_closed, printed as the two numbers).

**analytics.02 pageviews_by_day**. In: R. Does: group by the UTC day expression. Out: `[{"day","pageviews","visitors"}]`. Order: total, day. Days without events are absent.

**analytics.03 gap_filled_series**. In: R. Does: a recursive CTE generating every day in R (dialect date arithmetic: Postgres `day + 1`, MySQL `DATE_ADD(day, INTERVAL 1 DAY)`, SQLite `date(day, '+1 day')`), `LEFT JOIN` the per-day counts, `COALESCE` to 0. Out: as analytics.02 but every day present. **[dialect-specific SQL]**; MySQL `cte_max_recursion_depth` (1000) bounds the range.

**analytics.04 hourly_buckets**. In: `[2024-12-31T00:00:00Z, NOW)`. Does: group by UTC hour start (Postgres `date_trunc('hour', occurred_at)`, MySQL `DATE_FORMAT(occurred_at, '%Y-%m-%d %H:00:00')`, SQLite `strftime('%Y-%m-%d %H:00:00', occurred_at)`), all event names. Out: `[{"hour":<timestamp>,"events"}]`. Order: total, hour.

**analytics.05 local_day_buckets**. In: property 1 (`America/Los_Angeles`), local dates 2024-11-02..2024-11-04. Does: compute each local day's UTC bounds in the application (2024-11-03 is 25 hours long), then one range-count query per day. Out: `[{"local_day","utc_start","utc_end","pageviews"}]`. Order: total, local_day. Cov: S.time.

**analytics.06 iso_week_buckets**. In: property 1, `[2024-12-16, 2025-01-06)`. Does: group pageviews by ISO week in SQL: Postgres `to_char(occurred_at, 'IYYY-"W"IW')`, MySQL `CONCAT(YEARWEEK(occurred_at, 3) DIV 100, '-W', LPAD(YEARWEEK(occurred_at, 3) MOD 100, 2, '0'))`, SQLite (3.46+ supports `%G`/`%V`) `strftime('%G-W%V', occurred_at)`; for older SQLite the bucket is computed in the application (**unverified** which SQLite version each side links). Out: `[{"week","pageviews"}]`. Order: total, week. 2024-12-31 belongs to `2025-W01`. **[dialect-specific SQL]**.

**analytics.07 top_pages**. In: R, limit 10. Does: group by `path` (binary: `/Pricing` ≠ `/pricing`). Out: `[{"path","pageviews","visitors"}]`. Order: total, pageviews desc, path (binary). Cov: S.unicode (NFC/NFD distinct).

**analytics.08 top_referrers**. In: R. Does: visits started in R grouped by `referrer_host`, NULL labelled `"(direct)"` in the application. Out: `[{"source","visits"}]`. Order: total, visits desc, then NULL (direct) first, then host (binary).

**analytics.09 utm_breakdown**. In: R. Does: visits grouped by `(utm_source, utm_medium, utm_campaign)`. Out: `[{"source","medium","campaign","visits"}]` with nulls as `null`. Order: total, visits desc, then each column NULLS FIRST, ascending (binary).

**analytics.10 first_touch_attribution**. In: R. Does: per visitor, their first visit ever (`ROW_NUMBER() OVER (PARTITION BY visitor_id ORDER BY started_at, id)` in a CTE), joined to conversions of goal 2 in R; group revenue by the first visit's `referrer_host`. Out: `[{"source","conversions","revenue"}]`, revenue decimal at scale 4. Order: total, revenue desc, source NULLS FIRST.

**analytics.11 retention_cohorts**. In: cohorts by UTC month of `first_seen_at` for 2024-10..2024-12; returning = visits in later months. Out: `[{"cohort","size","m1","m2"}]` (counts of cohort visitors with a visit in month +1, +2; null where the month is not complete before NOW). Order: total, cohort.

**analytics.12 visit_gaps**. In: visitor 1. Does: visits with `LAG(started_at) OVER (ORDER BY started_at, id)`; the gap in microseconds is computed in the application from the two timestamps (SQL interval types differ). Out: `[{"visit_id","started_at","gap_us"|null}]`. Order: total, started_at, id.

**analytics.13 running_revenue**. In: R. Does: daily revenue (non-bot `revenue` events) with `SUM(SUM(revenue)) OVER (ORDER BY day)`. Out: `[{"day","revenue","running"}]` at scale 4. Order: total, day. **[sqlite-decimal]**.

**analytics.14 page_rank_dense**. In: R. Does: `DENSE_RANK() OVER (ORDER BY COUNT(*) DESC)` over paths; keep rank ≤ 5. Out: `[{"path","pageviews","rank"}]`. Order: total, rank, path (binary). Cov: S.ties.

**analytics.15 median_duration**. In: R, closed visits. Does: `ROW_NUMBER()` and `COUNT(*) OVER ()` over `duration_s`; select the middle one or two rows; the median is computed in the application as the mean of the two, printed as a decimal at scale 1 rounded half away from zero. Out: `{"visits","median"}` (`median` null when there are none).

**analytics.16 funnel_conversion**. In: funnel 1, R. Does: per visit, the first time each step's goal matched (pageview goals by `path LIKE pattern ESCAPE`, event goals by name); a visit reaches step k if it reached k − 1 and the step-k time is ≥ the step-(k−1) time and within `window_minutes` of step 1. Out: `[{"position","goal","visits"}]`. Order: total, position.

**analytics.17 goal_conversion_rates**. In: R. Does: per goal of property 1, converting visits (from `goal_conversions` joined to visits started in R) and total visits started in R. Out: `[{"goal","conversions","visits"}]`. Order: total, goal id.

**analytics.18 promo_goal_like_escape**. In: goal 4 pattern. Does: count pageviews with `path LIKE pattern ESCAPE '\'`. Out: `{"pageviews","paths":[path]}`. Order: paths binary. `/100%_off` matches; shape path `/100XYoff` does not. Cov: S.string_edge.

**analytics.19 batch_scan_revenue**. In: property 1, all time, batch 10,000, statement timeout 5 s per statement. Does: keyset scan of events by `id` selecting `revenue`, `value_int`; sums both in the application with arbitrary precision (`value_int` sums exceed 64 bits; SQLite's `SUM` raises integer overflow and Postgres `SUM(bigint)` returns numeric, so the sum is never done in SQL). Out: `{"rows","revenue_sum","value_int_sum"}` with `value_int_sum` as a decimal string at scale 0. Cov: S.large, C.stmt_timeout, S.int_bounds.

**analytics.20 stream_export_digest**. In: property 1, all events, ordered by id, streamed (no full materialisation). Out: `{"rows","sha256"}` over lines of all 30 columns tab-separated, each value formatted per A.3 and `\N` for NULL. Cov: S.wide, S.large.

**analytics.21 replica_dashboard**. In: run analytics.01 on the read replica connection. Out: same as analytics.01. Cov: C.replica (the replica is a byte copy of the primary snapshot; lag is not simulated here).

**analytics.22 replica_write_rejected**. In: insert one event through the replica connection. Out: `{"error":"read_only"}`. Cov: C.replica.

**analytics.23 json_property_filter**. In: key `plan`, value `pro`. Does: count events whose `properties` has that string value (Postgres `properties->>'plan' = 'pro'`, MySQL `JSON_UNQUOTE(JSON_EXTRACT(properties, '$.plan')) = 'pro'`, SQLite `json_extract(properties, '$.plan') = 'pro'`); then key `a.b` (needs path quoting `'$."a.b"'`). Out: `{"plan","dotted"}`. **[dialect-specific SQL]**. Cov: S.json.

**analytics.24 exists_and_count**. In: property 4 and property 1. Does: `EXISTS` of any event, and `COUNT(*)` with a `LIMIT 1001` cap (`SELECT COUNT(*) FROM (SELECT 1 … LIMIT 1001)`). Out: `{"p4":{"any","capped_count"},"p1":{…}}`. Cov: S.empty, S.single.

**analytics.25 distinct_paths_large**. In: property 1, all time. Does: `COUNT(DISTINCT path)` and the 5 lexicographically first paths (binary). Out: `{"distinct","first":[path]}`.

**analytics.26 float_roundtrip**. In: visitors 1-6 and S.float shape rows. Does: read `screen_scale`. Out: `[{"id","screen_scale"}]` per A.3 float rules. Order: total, id. Cov: S.float.

**analytics.27 device_mix_with_nulls**. In: R. Does: visitors with a visit in R grouped by `device` and `country_code IS NULL`. Out: `[{"device","country_known","visitors"}]`. Order: total, device enum order, `country_known` false first.

**analytics.28 latest_event_per_visitor**. In: property 1. Does: one query with `ROW_NUMBER() OVER (PARTITION BY visitor_id ORDER BY occurred_at DESC, id DESC) = 1`; return the first 20 by visitor id. Out: `[{"visitor_id","event_id","name"}]`. Order: total, visitor_id.

**analytics.29 rollup_vs_raw**. In: property 1, the 7 UTC days before NOW's day. Does: read the `pageviews` total rollups and compare to a raw count per day. Out: `[{"day","rollup","raw"}]` (rollup null when absent). Order: total, day.

**analytics.30 visitors_by_ids_in_list**. In: id lists: empty, `[1]`, 100,000 ids `1..100000`; then anonymous ids: 300 `uuid_s` strings. Out: `{"empty","one","huge","by_uuid"}` counts. Cov: S.in_list.

### Writes

**analytics.31 ingest_batch**. In: 1,000 events for property 1, generated by formula: event k (0-based) has visitor `1 + (k mod 3)`, `occurred_at = NOW − (1000 − k) × 1 s`, name `pageview` unless `k mod 50 = 0` (`purchase`, revenue `k / 10000` at scale 4), path `/p/<k mod 37>`, every other column NULL or default. Does: one transaction: sessionise per 2.11 (open or create visits), insert the events with multi-row `INSERT` in chunks of 500 rows (30 columns × 500 = 15,000 binds), update visit counters, revenue, `last_seen_at` with SQL increments, visitors `visits_count` for new visits. Out: `{"inserted","new_visits","touched_visits"}`. Cov: bulk insert, S.wide.

**analytics.32 visitor_upsert**. In: 20 anonymous ids: 10 existing (visitors 1-6 and 4 shape visitors) and 10 new; `seen_at = NOW`. Does: one upsert keyed on `(property_id, anonymous_id)`: insert with `first_seen_at = last_seen_at = NOW`, or update `last_seen_at` to the later of stored and new (Postgres `GREATEST(visitors.last_seen_at, excluded.last_seen_at)`, MySQL `GREATEST(last_seen_at, VALUES(last_seen_at))` or the 8.0.19+ alias form, SQLite scalar `max(visitors.last_seen_at, excluded.last_seen_at)` on text timestamps (valid because the format sorts lexicographically)). Out: `{"inserted","updated"}` from a pre-select. **[dialect-specific SQL]**.

**analytics.33 rollup_rebuild_day**. In: property 1, day 2024-12-31. Does: one transaction: delete all rollups of the day, then `INSERT … SELECT` the five metrics with dimension `''` and `path:` dimensions from events. Out: `{"deleted","inserted"}`.

**analytics.34 rollup_incremental_upsert**. In: property 1, day 2024-12-31, `pageviews` total + 5. Does: upsert `value = value + 5` (insert 5 if absent). Out: `{"value"}` read back.

**analytics.35 concurrent_rollup_upsert**. In: 8 concurrent tasks each running analytics.34 with + 1 on a key that does not exist yet (day 2025-01-01, dimension `path:/new`). Out: `{"value"}` read back. MySQL `INSERT … ON DUPLICATE KEY UPDATE` can deadlock on concurrent first inserts (gap locks): A.9 retries. Cov: C.concurrent_8, E.unique_race, E.deadlock (MySQL only).

**analytics.36 close_stale_visits**. In: NOW. Does: one `UPDATE` closing open visits whose last event is more than 30 minutes before NOW: `ended_at` = last event time (correlated `MAX`), `duration_s`, `bounced` (2.11; `duration_s` uses dialect expressions for seconds between timestamps: Postgres `EXTRACT(EPOCH FROM …)`, MySQL `TIMESTAMPDIFF(SECOND, …)`, SQLite `CAST((julianday(a) − julianday(b)) * 86400 AS INTEGER)` (floating; **[dialect variant]**, results compared per dialect)). Out: `{"closed"}`.

**analytics.37 retention_purge**. In: NOW; property 2 (365 days) and 3 (30 days). Does: batches of 5,000 events by id with `occurred_at < NOW − retention_days`, each batch its own transaction; then delete visits with no remaining events and fix `visits_count`; delete rollups older than the cutoff. Out: `{"events_deleted","visits_deleted","rollups_deleted","batches"}`. Cov: batched deletes, S.large.

**analytics.38 goal_backfill**. In: goal 3 (newly created: the step first deletes its conversions). Does: `INSERT INTO goal_conversions (…) SELECT` the first matching non-bot event per visit (`MIN(occurred_at)`) for visits with no conversion yet (`NOT EXISTS`). Out: `{"inserted"}`. Note: `INSERT IGNORE` is not used: on MySQL it also downgrades other errors to warnings.

**analytics.39 concurrent_goal_backfill**. In: 2 concurrent tasks running analytics.38 for goal 3. Out: `{"rows"}` (conversions of goal 3 afterwards; each visit once). A task whose insert hits `unique_violation` retries once with the `NOT EXISTS` re-evaluated. Cov: C.concurrent_2, E.unique_race.

**analytics.40 resumable_import**. In: import job 2 (cursor `4000`), source rows generated by formula (row r: visitor 5, the property's anchor visitor; one visit per row created alongside; `occurred_at = 2024-11-01T00:00:00Z + r minutes`, path `/imp/<r>`), rows 4001..10000 in chunks of 1,000. Does: per chunk one transaction: insert events, advance `cursor` and `imported_rows`; after the last chunk `status completed`, `finished_at = NOW`. Out: `{"chunks","imported_rows","status"}`.

**analytics.41 import_failing_chunk**. In: as analytics.40, but row 7500 has `screen_width = 40000` (out of `smallint` range). Does: the chunk 7001-8000 fails with `out_of_range` (SQLite: the client checks the range, A.7) and rolls back; the job is set `failed` with `error` = `'chunk 8: out_of_range'` and the cursor of the last committed chunk. Out: `{"status","cursor","imported_rows","error"}`. Cov: S.int_bounds.

**analytics.42 savepoint_event_batch**. In: 5 events for property 2, visit of visitor 5 (a new visit opened first), `occurred_at = NOW`, in one transaction, each in a savepoint; event 3 has `value_int` = 9223372036854775808 (2^63, out of range, rejected client-side or by the database), event 4 has `scroll_depth` 32768. Out: `{"inserted","errors":[{"index","error"}]}`. Cov: C.savepoint_1, S.int_bounds.

**analytics.43 merge_visitor_identity**. In: merge visitor 3 into visitor 2 (same person logged in). Does: transaction: move visits (`visitor_id`), move events (`visitor_id` on the event table, no FK), set visitor 2's `first_seen_at`/`last_seen_at` to min/max, `visits_count` recomputed, delete visitor 3. Out: `{"visits_moved","events_moved","visits_count"}`.

**analytics.44 delete_property_manual_cascade**. In: property 3. Does: transaction: delete events of the property in batches of 5,000 inside the same transaction (no FK cascade exists for events), then the property (the FK cascade removes visitors, visits, rollups, goals, …). Out: `{"events_deleted","visitors_deleted"}` counted before. Note: deleting the property first would leave orphan events violating inv11.

**analytics.45 funnel_reorder**. In: funnel 1, new order of step ids `[3, 1, 2]`. Does: transaction: set positions to their negatives (`position = -position`) to dodge the unique index (constraints are not deferrable on MySQL and SQLite), then set the new positions 1..3. Out: `[{"position","goal_id"}]`. Order: position.

**analytics.46 funnel_insert_step**. In: funnel 1, insert goal 5 at position 2. Does: shift positions ≥ 2 by +1 starting from the highest (or via the negative trick), then insert. Out: `[{"position","goal_id"}]`. Order: position.

**analytics.47 ingest_float_specials**. In: three visitor updates of `screen_scale`: NaN, +inf, `1e-320` (subnormal). Does: NaN and ±inf are rejected by the application with `validation` before reaching the database (MySQL cannot store them, A.7); the subnormal is stored. Out: `[{"error":"validation"},{"error":"validation"},{"screen_scale"}]`. Cov: S.float.

**analytics.48 bulk_device_update**. In: 300 anonymous ids (S.in_list strings), device `bot`. Does: one `UPDATE visitors SET device = 'bot', updated_at = NOW WHERE property_id = 1 AND anonymous_id IN (…)`; then flag their events `is_bot = TRUE` with a subquery; then rebuild the rollups of every affected UTC day before NOW's day as in analytics.33 (keeps inv08). Out: `{"visitors","events","days_rebuilt"}`.

**analytics.49 dedupe_events**. In: shape duplicates (same visit, name, path, `occurred_at`, inserted twice by a retrying client). Does: delete all but the lowest id of each duplicate group (`ROW_NUMBER() OVER (PARTITION BY visit_id, name, path, occurred_at ORDER BY id)` in a derived table; MySQL needs the derived-table wrapper), then fix `visits.events_count` and `pageviews`, and rebuild the rollups of affected days as in analytics.33. Out: `{"deleted","visits_fixed","days_rebuilt"}`.

## 7. Coverage summary

- **S:** S.empty (24), S.single (24), S.null_heavy (09, 27), S.ties (14, keyset in 19), S.unicode (07), S.string_edge (18, 20), S.int_bounds (19, 41, 42), S.decimal (10, 13, 19), S.float (26, 47), S.time (02, 05, 06), S.json (23), S.in_list (30, 48), S.ident (import_jobs.cursor: 40, 41), S.key_kinds (daily_rollups 4-column natural key: 33-35), S.large (19, 20, 37), S.wide (20, 31). Not covered: S.blob, S.deep_tree.
- **C:** C.pool, C.txn, C.savepoint_1 (42), C.concurrent_2 (39), C.concurrent_8 (35), C.replica (21, 22), C.stmt_timeout (19).
- **E:** E.none, E.unique_race (35, 39), E.deadlock (35, MySQL); domain `read_only` (22), `out_of_range` (41, 42), `validation` (47).

## 8. Dialect flags and open questions

- Date and time SQL differs in steps 02, 03, 04, 06, 36 and invariant inv01. These steps are **[dialect-specific SQL]**; outputs must still agree across dialects except where noted (36 on SQLite).
- SQLite stores timestamps as text: range comparisons are lexicographic and correct only with one fixed format (A.7).
- `SUM` of `bigint`: Postgres returns `numeric`, MySQL `DECIMAL`, SQLite raises "integer overflow": analytics.19 sums in the application.
- `GREATEST` (Postgres, MySQL) vs scalar `max` (SQLite) in upserts (32). MySQL `VALUES()` in `ON DUPLICATE KEY UPDATE` is deprecated since 8.0.20 in favour of row aliases.
- MySQL `cte_max_recursion_depth` 1000 bounds analytics.03.
- The replica (21, 22) exists only on Postgres and MySQL; on SQLite a second read-only connection (`mode=ro`) stands in.
- `daily_rollups.dimension` uses `''` instead of NULL because a PK column cannot be NULL; ORMs that map empty strings to NULL break this.

---

## Appendix A. Shared conventions (identical in every M-O1a spec)

These rules are what make two independent implementations byte-comparable. Where a step says something different, the step wins.

### A.1 Run model

- `gen.rs` seeds a database from `(seed, scale, shape-set)`. Scale is 1, 10 or 100. The shape-set is a subset of the S ids in A.8; a shape not in the set contributes no rows.
- **Every workload step starts from the freshly seeded snapshot.** Steps are independent; no step sees another step's writes. Read-only steps may share one snapshot; each writing step runs on its own clone per side (PLAN §5A.3, diff procedure).
- After a writing step, the corpus diff compares the step output **and** a canonical dump of every table (rows sorted by primary key, values formatted per A.3).
- Anchor rows (section 5 of each spec) exist in every shape-set except where the S.empty rule of that spec removes them. A step whose anchor is missing must still run and print the error its definition gives for "not found".
- SQLite runs with `PRAGMA foreign_keys = ON` and `PRAGMA busy_timeout = 5000` on every connection, on both sides. Without the first, every cascade and every `fk_violation` in these specs is wrong.
- MySQL runs with `sql_mode` including `STRICT_ALL_TABLES` and `NO_ZERO_DATE`, `time_zone = '+00:00'`, InnoDB, character set `utf8mb4`, default collation `utf8mb4_0900_ai_ci` unless a column states otherwise.
- Postgres runs with `TimeZone = 'UTC'`, isolation READ COMMITTED unless a step states otherwise. MySQL default isolation is REPEATABLE READ; steps that depend on isolation state it.

### A.2 Clock

- Each app fixes an instant `NOW`. Every timestamp a step writes (including `created_at` and `updated_at`) is `NOW` or `NOW` plus an offset the step names.
- Neither the database clock (`now()`, `CURRENT_TIMESTAMP`) nor the wall clock may be used by a step, a default, or a trigger. Column defaults for timestamps therefore do not exist in these schemas; the writer always supplies the value.
- "Today" means the UTC date of `NOW` unless a step names a time zone.

### A.3 Output format

Each step prints exactly one line: `{"step":"<step id>","value":<value>}`. Object keys appear in the order the step lists them. The diff script canonicalises whitespace, string escapes and key order before comparing (proposed decision P-A3 in the report), so implementers need not fight their JSON library; values must still be equal.

| Kind | Printed as |
|---|---|
| integer of any width | JSON number |
| decimal | JSON string, fixed point, exactly the column's scale (or the scale the step names); `-` for negatives; no `+`, no exponent; a zero is never printed as `-0.00` |
| float | JSON number with the shortest round-trip representation; NaN, +inf, -inf, -0.0 as the strings `"NaN"`, `"Infinity"`, `"-Infinity"`, `"-0.0"`; the diff compares floats by value |
| timestamp | string `YYYY-MM-DDTHH:MM:SS.ffffffZ`, UTC, always 6 fraction digits |
| date | string `YYYY-MM-DD` |
| boolean | `true` / `false` (whatever the storage: `boolean`, `tinyint(1)`, integer 0/1) |
| enum (any storage style) | its string label |
| JSON column | a JSON **string** holding the value re-serialised canonically: object keys sorted by code point, no insignificant whitespace, numbers as stored. SQL NULL prints as `null`; a JSON `null` prints as `"null"` |
| blob | `{"bytes":N,"sha256":"<lowercase hex>"}`; SQL NULL prints as `null` |
| digest of long text | where a step says "digest": `{"chars":N,"sha256":"<hex of the UTF-8 bytes>"}` with N counted in Unicode scalar values |
| error | `{"error":"<label>"}` with a label from A.4 |
| absent optional relation | `null` |

Ratios are never printed as floats: steps print numerator and denominator, or a decimal string with a stated rounding rule. **Rounding rule everywhere: half away from zero** (Ruby `BigDecimal#round` default; Rust `RoundingStrategy::MidpointAwayFromZero`).

### A.4 Error labels (closed list)

Database-raised: `not_null_violation`, `unique_violation`, `fk_violation`, `check_violation`, `out_of_range` (integer or numeric overflow, raised by the database or by the client before sending), `deadlock`, `serialization_failure`, `lock_timeout` (includes Postgres `lock_not_available` from `NOWAIT`, MySQL `ER_LOCK_NOWAIT` and `ER_LOCK_WAIT_TIMEOUT`), `statement_timeout`, `busy` (SQLite `SQLITE_BUSY` after the busy timeout), `read_only`.
ORM-raised: `not_found`, `stale` (optimistic lock lost).
Application-raised (the step's own logic): `forbidden`, `validation`, `out_of_stock`, `conflict`.

### A.5 Ordering

- Every list says either **Order: total** (compared as a sequence; the order is spelled out and always ends in a unique key) or **Order: multiset** (compared after sorting by the diff).
- NULL placement is always stated (`NULLS FIRST` / `NULLS LAST`). Defaults differ: Postgres puts NULLs last in ascending order, MySQL and SQLite first. Portable form: `ORDER BY (x IS NULL), x` for NULLS LAST ascending.
- Ordering by text is marked **collation-sensitive**. Such steps are compared AR-vs-Loco on the same dialect only, never across dialects. Columns the specs order or group by as text without that mark are declared binary-collated on MySQL (`utf8mb4_bin`) in the schema table.

### A.6 Ids and sequences

- Anchor rows use ids 1-99, shape rows 100-999, bulk rows from 1000. Composite-key tables have no id ranges.
- `gen.rs` inserts explicit ids and then moves each sequence past the maximum (Postgres `setval`, MySQL `ALTER TABLE .. AUTO_INCREMENT`, SQLite needs nothing: the tables use `INTEGER PRIMARY KEY` without `AUTOINCREMENT`).
- A step may print the id of a row it inserted: both sides run the same writes on identical clones, so ids agree. Steps that race (concurrency) never print generated ids.

### A.7 Logical types

| Logical type | Postgres | MySQL 8.4 | SQLite | Notes |
|---|---|---|---|---|
| `id` | `bigint` identity / `bigserial` PK | `BIGINT AUTO_INCREMENT` PK | `INTEGER PRIMARY KEY` | |
| `ref` | `bigint` | `BIGINT` | `INTEGER` | FK action stated per column |
| `int`, `smallint`, `bigint` | same | `INT`, `SMALLINT`, `BIGINT` | `INTEGER` | SQLite stores 64-bit for all: range of `int`/`smallint` must be enforced by the client (S.int_bounds) |
| `string(n)` | `varchar(n)` | `VARCHAR(n)` | `TEXT` | SQLite does not enforce `n` |
| `text` | `text` | `TEXT` (64 KiB max) | `TEXT` | |
| `mediumtext` | `text` | `MEDIUMTEXT` (16 MiB) | `TEXT` | dialect-specific name |
| `longtext` | `text` | `LONGTEXT` | `TEXT` | dialect-specific name |
| `bool` | `boolean` | `TINYINT(1)` | `INTEGER` 0/1 | |
| `decimal(p,s)` | `numeric(p,s)` | `DECIMAL(p,s)` | `NUMERIC` affinity | **SQLite stores most decimals as REAL** (binary float). Exactness, scale enforcement and overflow do not exist there; outputs are still formatted to scale. Flagged per column as **[sqlite-decimal]** |
| `double` | `double precision` | `DOUBLE` | `REAL` | MySQL rejects NaN/inf; SQLite stores NaN as NULL |
| `timestamp` | `timestamp(6) without time zone`, holding UTC | `DATETIME(6)` | `TEXT` `YYYY-MM-DD HH:MM:SS.ffffff` | No `TIMESTAMP` type on MySQL (2038 limit, implicit conversion). The SQLite text format is the one ActiveRecord writes (**unverified** for 6-digit padding; `gen.rs` must write the same format the AR adapter reads) |
| `date` | `date` | `DATE` | `TEXT` `YYYY-MM-DD` | |
| `json` | `jsonb` | `JSON` | `TEXT` | jsonb and MySQL JSON normalise key order and drop duplicate keys (last wins); SQLite keeps the text verbatim. Output rule A.3 hides key order, not duplicates: S.json duplicate-key rows are compared per dialect |
| `uuid_s` | `char(36)` | `CHAR(36)` | `TEXT` | lowercase canonical form; deliberately not the native `uuid` type (the app started on MySQL) |
| `blob` | `bytea` | `LONGBLOB` | `BLOB` | |
| `enum_str(a,b,..)` | `varchar` + `CHECK (col IN (..))` | same | same | label stored |
| `enum_int{0:a,..}` | `smallint` + `CHECK` | same | same | integer stored, label printed (the Rails integer-enum style) |
| `enum_native name(a,..)` | `CREATE TYPE name AS ENUM` | inline `ENUM(..)` | `TEXT` + `CHECK` | dialect-specific |

Other dialect facts the specs rely on:
- Partial indexes (`WHERE ..`) exist on Postgres and SQLite, not MySQL. Each partial unique index has a stated MySQL variant (a stored generated column that is NULL for rows outside the predicate, included in the unique key).
- Expression indexes such as `lower(email)` exist on all three (MySQL 8.0.13+ as a functional key part `((lower(email)))`).
- `||` is string concatenation on Postgres and SQLite and logical OR on MySQL: MySQL variants use `CONCAT`.
- MySQL `CHECK` is enforced from 8.0.16. MySQL cannot index more than 3072 bytes per key (768 `utf8mb4` characters), which is why long paths are indexed through a digest column.
- NULLs are distinct in unique indexes on all three dialects (Postgres 15+ `NULLS NOT DISTINCT` is not used).

### A.8 Coverage ids (provisional)

The taxonomy (`maturity/taxonomy.toml`, unit M-F1) did not exist when these specs were written. The ids below follow PLAN §5A.2 and must be renamed mechanically to the frozen taxonomy ids.

- **S:** `S.empty`, `S.single`, `S.null_heavy`, `S.ties`, `S.unicode`, `S.string_edge`, `S.int_bounds`, `S.decimal`, `S.float`, `S.time`, `S.blob`, `S.json`, `S.in_list`, `S.ident`, `S.key_kinds`, `S.large`, `S.deep_tree`, `S.wide`.
- **C:** `C.pool`, `C.txn`, `C.savepoint_1`, `C.savepoint_2`, `C.savepoint_5`, `C.concurrent_2`, `C.concurrent_8`, `C.concurrent_32`, `C.replica`, `C.stmt_timeout`, `C.cancel`, `C.pool_size_1`.
- **E:** `E.none`, `E.drop_before`, `E.drop_mid_stmt`, `E.drop_mid_result`, `E.drop_mid_txn`, `E.drop_commit`, `E.deadlock`, `E.serialization`, `E.lock_timeout`, `E.stmt_timeout`, `E.sqlite_busy`, `E.unique_race`, `E.fk_race`, `E.pool_exhausted`, `E.server_restart`, `E.migration_interrupted`.

A step lists only the E values it produces **by itself** (deterministic choreography). Every step is additionally a target for the fault matrix (§5A.5), which injects the network E values; that is not repeated per step.

### A.9 Concurrency steps

- "N concurrent tasks" means N tasks, each with its own pooled connection (pool size ≥ N unless the step says otherwise), released together from a barrier.
- Each task retries its whole transaction up to 3 times on `deadlock`, `serialization_failure` or `busy`, then reports the error. Outputs count outcomes, never ids or orderings that depend on scheduling.
- Steps whose choreography needs row locks are **not applicable on SQLite** (it has only a database-level write lock, so the barrier itself would deadlock the harness); this is stated per step and belongs in `applicability.toml`.

### A.10 `invariants.sql` format

Each invariant is a block:

```
-- @id <app>.inv<NN>
-- @dialects all | postgres,sqlite | mysql | ...
-- @desc <one line>
SELECT ... ;
```

A query returns zero rows when the invariant holds. An id with dialect variants appears once per variant, with disjoint `@dialects`. Portable SQL means: `WITH RECURSIVE`, `CASE`, `COALESCE`, `EXISTS`, `TRUE`/`FALSE` literals (SQLite 3.23+), no `||` outside non-MySQL variants, no `ILIKE`, no casts to dialect types.

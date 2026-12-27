# auditlog — audit-log / event-sourcing workload (KPI 16 maturity round)

Domain not in the corpus before: append-only events with `json` payloads, projections rebuilt with
window functions, recursive-CTE causation chains and time-bucketed aggregates.

Tables: streams (`name` unique), events (`unique(stream_id, seq)`, `payload` json, `caused_by`
self-reference, indexes on `occurred_at` and `caused_by`), snapshots (PK `stream_id`; a stale and a
missing row are seeded on purpose). Append-only is enforced by triggers: SQLite `RAISE(ABORT, ..)`,
PostgreSQL `events_append_only()` on `BEFORE UPDATE OR DELETE`. Fixed NOW 2026-03-01 12:00Z.

| step | covers |
|---|---|
| E01 | `row_number().over(partition by stream order by seq)` against `seq`, per-stream `count`/`max` Cov: S.sort.ties |
| E02 | running balance: `sum(signed).over(..)` Cov: S.sort.ties, S.dec.precision |
| E03 | projection rebuild: group sum plus derived `row_number` "newest per stream", upsert into snapshots, run twice |
| E04 | `lag`/`lead` with offset and default (`lag_by`, `lead_or`), `seconds_between(.., lag(..))` Cov: S.sort.nulls, S.time.precision |
| E05 | ancestor chain by `Query::recursive_cte` (events 18, 8, 3) Cov: S.tree.eager_depth |
| E06 | descendants per root: recursive CTE, `group_by`, `having` Cov: S.tree.eager_depth |
| E07 | day and hour buckets: `date_trunc` plus `FILTER` sums Cov: S.time.range, S.time.precision |
| E08 | payload filters: `text_at`, `number_at`, nested `text_at`, `contains` (PG; `Unsupported` on SQLite) Cov: S.json.structure |
| E09 | `first_value`/`last_value` with an explicit full frame |
| E10 | append in a transaction; duplicate `(stream, seq)` is `unique_violation` Cov: E.violation.unique, C.tx |
| E11 | correction event, then rebuild |
| E12 | `ntile(4)` over deposit amounts Cov: S.sort.ties |
| E13 | `dense_rank` per actor Cov: S.sort.ties |
| E14 | UPDATE and DELETE refused by the triggers (label `append_only`) Cov: E.violation.check |

## Gaps

- **G1** (closed, D1550): `first_value`, `last_value`, `ntile`, and `lag`/`lead` with offset/default
  did not exist as typed helpers; they are now `loco_orm::expr::{first_value, last_value, ntile,
  lag_by, lag_or, lead_by, lead_or}`. No step uses `raw::query`.
- **G2** (closed, D1550): SQLite `seconds_between` truncated float julian-day math (5 s came out as
  4); it now rounds to the millisecond first.

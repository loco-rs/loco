# bulkops — bulk writes and the rows-affected counts (D1845)

Fixed NOW 2026-03-01 12:00Z. Tables: teams (red, blue, green), members (`email` unique, `score`, `visits`,
`active`, managed `created_at`/`updated_at`, seeded at 2026-02-01). Every step prints `{"result": v,
"touched": n}`: `touched` is how many rows had `updated_at` moved off the seed stamp, after which the
harness puts the stamp back (ActiveRecord's `insert_all`/`upsert_all` stamp with the database clock, which a
step may not print; only "stamped or not" is compared).

| step | covers |
|---|---|
| B01-B02 | `insert_all` ids by `returning`, default timestamps, `record_timestamps: false` with given stamps |
| B03-B04 | `on_duplicate: :skip` counts only inserted rows; `insert_all!` duplicate raises, writes nothing |
| B05-B07 | `upsert_all`: all columns with `returning`; `update_only: [:score]`; custom `on_duplicate` SQL |
| B08-B11 | `update_all` by hash, no match (0), over a join, with order and limit (Rails' subquery form) |
| B12-B13 | `delete_all` over a join, with order and limit |
| B14-B15 | `update_counters` (plain and `touch: true`), `increment!` / `decrement!` |
| B16-B17 | `in_batches(of: 2).update_all` / `.delete_all` totals |
| B18-B19 | the table at the end; an `upsert_all` of unchanged values leaves `updated_at` alone |

Result: 19 steps; SQLite and PostgreSQL each show 4 differences, all `updated_at` stamping by `update_all`
(B08, B10, B11, B16): Loco stamps (D1308), Rails does not (`relation.rb:602-642`). Expected until D1835
removes it. Fixed here: a custom upsert update (`.set`) stamped `updated_at`; Rails does not
(`postgresql_adapter.rb:672-675`); `tests/xc_upsert_stamps.rs`.

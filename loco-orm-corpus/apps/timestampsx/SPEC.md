# timestampsx — managed timestamp columns beyond `timekeeper` (queue 109, D2300)

`NOW` = 2026-03-01T12:00:00Z; a step that travels reads the clock at `NOW` plus minutes (Loco: a second connection with that fixed
clock; Ruby: `travel_to`). `timekeeper` owns precision, `touch`, no-op saves, `record_timestamps = false` and an explicit
`created_at`. This app adds: `entries` with four managed columns, `created_at`/`updated_at` (timestamps) and `created_on`/`updated_on`
(dates), all nullable so a write that skips them leaves NULL.

| step | covers |
|---|---|
| S01 | create: all four columns written (the `_on` ones as the date) |
| S02 | update later: `updated_at` and `updated_on` move, the two `created_*` do not |
| S03 | `save(touch: false)` with a change: nothing moves |
| S04 | `update_columns`: writes the column, stamps nothing |
| S05 | `insert_all`: stamped by default; `record_timestamps: false` leaves NULL Cov: S.null.heavy, S.bulk.sizes |
| S06 | `upsert_all` on a conflict: `updated_*` move, `created_*` stay; a new row is stamped whole Cov: S.bulk.dup_in_batch |
| S07 | final dump of every row's four columns |

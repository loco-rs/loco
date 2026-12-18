# Corpus app: timekeeper (XF, D1844)

Cov: time handling under a fixed clock. `NOW` = 2026-12-10T12:00:00Z; a step that "travels" runs at `NOW` plus an offset (Loco: a second connection with that fixed clock; Ruby: `Time.now` stubbed). Everything is UTC (`default_timezone :utc`); `default_timezone :local` is NOT covered: Loco has no such mode (SPEC-CAPS: deferred(time-zone-aware)); see corpus-sweep-xf.md.

Tables: `projects`, `tasks` (belongs_to project, touch), `comments` (belongs_to task, touch), `events` (timestamp precision 6 and 0, date, time-only columns), `logs` (timestamps not recorded).

| id | what |
|---|---|
| TK01 | create stamps `created_at` = `updated_at` = NOW; precision-6 round trip Cov: S.time.precision |
| TK02 | travel +90m: an update changes `updated_at`, keeps `created_at` |
| TK03 | a save with nothing changed leaves `updated_at` alone |
| TK04 | `touch`, `touch` with a named column |
| TK05 | touch chain comment to task to project: create, no-op, change, destroy |
| TK06 | timestamp precision 6 vs 0 on write and read Cov: S.time.precision |
| TK07 | date column: between, group, min/max, order Cov: S.time.range |
| TK08 | time-only column: round trip, order, between, min/max Cov: S.time.precision, S.time.range |
| TK09 | where over timestamp ranges: closed, exclusive, beginless, endless Cov: S.time.range |
| TK10 | microsecond ordering and ties Cov: S.time.precision, S.sort.ties |
| TK11 | `touch_all` |
| TK12 | `record_timestamps = false` |
| TK13 | `update_all` does not touch `updated_at` |
| TK14 | an explicit `created_at` is kept on create Cov: S.time.precision |
| TK15 | group by the date of a timestamp over a day window Cov: S.time.range, S.time.offset |
| TK16 | final tallies |

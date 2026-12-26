# datetimes: instants, dates and times of day (D1910)

No clock. `events`: `at` (precision 6), `at3` (precision 3), `at0` (precision 0), `day` (date), `clock` (time). Rails: `default_timezone = :utc`, `time_zone_aware_attributes` per step (a subclass).
Loco: `Timestamp` (a UTC instant), `#[column(precision = n)]`, `Date`, `Time`; time zones are application code (chrono-tz). `default_timezone` is XF's D1849, after the merge: this app does not build it.

| step | covers |
|---|---|
| Y01 | microseconds survive at precision 6; precision 3 and 0 cut the value when it is assigned Cov: S.time.precision |
| Y02 | truncation, not rounding, at every precision (`.9999999`, `.9999`, `.999999`) Cov: S.time.precision |
| Y03 | a Time into a date column, a Date into a datetime column, strings, a datetime into a time column Cov: S.time.range |
| Y04 | a time-only column: microseconds, midnight, `23:59:59.999999`, and what is stored Cov: S.time.precision, S.time.range |
| Y05 | `time_zone_aware_attributes`: a string assigned in `Asia/Tokyo` is that local time, read back in `America/New_York`, `where` with a zoned time; the unaware class reads the same instant Cov: S.time.offset, C.tz.non_utc |
| Y06 | `where` with Time, Date, inclusive, exclusive, endless and beginless ranges, `not`, across the 2026-03-08 DST change (a 23-hour day) Cov: S.time.dst, S.time.range |
| Y07 | date arithmetic: Ruby/Rust side (`d..d+7`, `>> 1`), in the database (`add_days`, `days_between`), `maximum`, `group` by date Cov: S.time.range |

Built, Rails-faithful: SQLite stores a `Time` column as Rails does, `2000-01-01 HH:MM:SS[.ffffff]` (the fraction only when the microseconds are not zero; `Quoting#quoted_time`, `quoted_date`), and reads that form and the bare time loco-orm wrote before.
Left to the application, stated: a zone-aware attribute is `with_timezone(&Tokyo)` on a read and `from_local_datetime` on an assignment (loco-orm has no per-model zone; D1849 is the global `default_timezone`).
Masked in the table dump: `events.at` (Rails stores a Date given to a datetime column as the bare date text, loco-orm as midnight; the reads are compared by Y03).
Result: 7 steps, 0 differences on SQLite and PostgreSQL.

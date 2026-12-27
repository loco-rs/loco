# shapes — data-shape workload (KPI 16 maturity round 3, D1110)

Aimed at the values rather than the features: unicode and emoji, NULL versus empty, very long
text, decimals at precision limits, i64/i32/i16 extremes, instants across DST and far past and
future, wall-clock datetimes, awkward punctuation, collation ordering. Written from the guide alone.

Tables: `words` (name varchar(255), nullable alt, nullable body text), `nums` (tiny/mid/big integers,
`amt` decimal(18,6), `wide` decimal(28,10), `d` double, `r` real), `moments` (timestamp, datetime,
date, time). Fixed NOW 2026-03-01 12:00Z. Collation-sensitive steps (H02, H03) compare AR to Loco
on the same dialect only (CONVENTIONS §5).

| step | covers |
|---|---|
| H01 | emoji, ZWJ, combining vs precomposed, RTL, CJK, fullwidth round trip |
| H02 | `ilike` / `lower` on ASCII and non-ASCII |
| H03 | ordering: case, accents, digits, punctuation, empty string; min/max |
| H04 | NULL vs `""` vs `" "`: is_null, eq, ne, group by, coalesce |
| H05 | 1.8 MB text; 256-char name rejected, 255 accepted |
| H06 | i64/i32/i16 extremes, `between`, overflow on `+ 1` |
| H07 | decimals at (18,6)/(28,10) limits, half rounding, 0.1+0.2 exactness |
| H08 | f64/f32 bit patterns, float equality |
| H09 | instants: DST gap/overlap, year 1 and 9999, pre-epoch, ±14:00, sub-microsecond |
| H10 | wall-clock datetimes, dates at the calendar ends, leap days, times |
| H11 | quotes, backslash, `%` and `_` as literals, CRLF, edge whitespace |
| H12 | NULL in integer aggregates, arithmetic, IN, empty IN, NOT IN, NULLS LAST |
| H13 | limit 0, offset past the end, limit i64::MAX |
| H14 | `Some("")` → `None` → `Some("x")`, bulk set-to-NULL |

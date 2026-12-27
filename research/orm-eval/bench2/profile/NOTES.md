# Profile of loco-orm pinned-SQLite b2 (list 100) and b5 (eager 100x10)

Method: `BENCH_ONLY=b2|b5 BENCH_ITERS=300 BENCH_SQLITE=... valgrind --tool=callgrind loco-orm/release/bench`
(profiling aid in `research/orm-eval/loco-orm/src/bin/bench.rs`; setup/seeding is included in the totals,
b5 totals 7.28G instructions = about 24M per op, b2 688M in total). Raw files: `callgrind.*.out`,
top self-cost lists: `top.b2.txt`, `top.b5.txt`.

Finding: about a quarter of all instructions in both ops are chrono timestamp parsing, not SQL work:
`StrftimeItems::next` 10.3% / 9.6%, `parse_internal` 6.8% / 6.6%, plus `trim_start_matches`,
`to_naive_date`, `parse_rfc3339`, `scan::nanosecond` (~2% each). That is
`loco-orm/src/driver/sqlite.rs` `get_timestamp` -> `parse_naive`, which calls
`NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")` (re-parsing the format string)
for every timestamp cell after first failing `DateTime::parse_from_rfc3339`. Post has 3 timestamp columns,
so b2 decodes 300 per op, b5 about 3,100. Secondary: malloc/free (~15%; one `String` per text cell),
sqlx_sqlite row/value duplication.

Proposed fix (NOT applied, see below): a fixed-offset parser for `YYYY-MM-DD[ T]HH:MM:SS[.f]` tried first,
falling back to the existing parsers for anything else.

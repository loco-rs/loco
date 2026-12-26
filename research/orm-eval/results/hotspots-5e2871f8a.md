# Where the remaining time goes (integration 5e2871f8a)

Measure-only. callgrind (`perf` is not installed on this VM), instruction counts (Ir) per operation, setup cost
removed by differencing an N-iteration run against a 1-iteration run. `taskset -c 0`, D3816 settings unchanged
(SQLite WAL + synchronous NORMAL, pool 32; PG 16 on localhost). Harness: `bench` with `BENCH_ONLY=<b1|b2|b3|b4|b5>`
(b1/b3/b4 added to the existing b2/b5 profiling switch in bench.rs; no library code touched).
Ir is a proxy for time, not time: "expected gain" is the Ir share removed, to be confirmed in wall time when a fix lands.
PG numbers are the client process only; the server is not profiled (it is the 95-100% "engine" share in F4-gap.md).

## Totals per operation

| op | backend | Ir/op | SQLite engine | libc (malloc, mem*) | loco-orm + bench code | other (sqlx etc.) |
|---|---|---:|---:|---:|---:|---:|
| b1 | SQLite | 14.0k | 34% | 17% | 34% | 15% |
| b3 | SQLite | 60.2k | 54% | 22% | 13% | 12% |
| b4 | SQLite | 16.5k | 28% | 20% | 36% | 15% |
| b5 | SQLite | 6.63M | 38% | 17% | 42% | 3% |
| b1 | PG client | 18.0k | - | 21% | 23% | 56% (sqlx) |
| b3 | PG client | 26.7k | - | 25% | 28% | 47% (sqlx) |
| b4 | PG client | 20.5k | - | 24% | 26% | 51% (sqlx) |
| b5 | PG client | 6.08M | - | 25% | 39% | 36% (sqlx) |

## SQLite: top 5

### b3 insert (60.2k Ir; loco's own code is 13%, the engine is 54%: engine-bound)

| # | % | where | proposal and expected gain |
|---|---:|---|---|
| 1 | 12.2 | sqlite3 `walChecksumBytes` (via `walEncodeFrame`, `pagerWalFrames`) | one commit writes 3.1 WAL frames of 4 KB, each checksummed. Not an ORM cost. The schema is `INTEGER PRIMARY KEY AUTOINCREMENT` (as Rails emits), so each insert also dirties `sqlite_sequence`: 1 of the 3.1 frames. Dropping AUTOINCREMENT would remove about 1/3 of items 1, 3, 4 (about 8% of Ir) but changes the shared schema for every contender, so it is a D3816 decision, not a loco fix |
| 2 | 8.7 | sqlite3 `sqlite3VdbeExec` | engine; 2 `sqlite3_step` per insert (RETURNING row, then DONE), no extra SELECT. Nothing to gain |
| 3 | 7.7 | libc `memset` (page/frame zero-fill, called from the pager and WAL index code) | engine. Caller attribution below `sqlite3PagerCommitPhaseOne` not resolved by callgrind alone |
| 4 | 6.5 | sqlite3 `walFindFrame` (from `getPageMMap` / `BtreeFirst`) | engine; grows with WAL length (autocheckpoint). A larger `wal_autocheckpoint` cuts it but is a pragma change (16.0 µs was seen earlier); out of D3816 |
| 5 | 5.6 | sqlite3 `walIndexAppend` | engine |

loco-attributable (7.6k Ir): `ReadConn::query` 1.1k, `stored_row_into` 0.65k, `insert_in` 0.5k, `Handle::direct` 0.45k,
`format_naive` (timestamp text) 0.46k, mutex lock/unlock 2.0k (3.3%). Removing all of it would be about 13% of Ir;
a realistic cut (mutex pair, one timestamp format, one hash lookup) is about 3k Ir, **5%**.

### b5 eager load 100x10 (6.63M Ir; 42% loco, 38% engine)

| # | % | file:fn | proposal and expected gain |
|---|---:|---|---|
| 1 | 10.5 | `driver/sqlite`: `parse_naive_fast` 6.0, `get_timestamp` 2.2, `from_ymd_opt` 1.3, `decode_required<DateTime>` 1.1 | created_at is stored as text and parsed per row (about 640 Ir per timestamp cell). Cache the parsed date prefix and the last whole-second value (rows are inserted in runs), or parse digits straight to a unix second. **-5 to -7%** |
| 2 | 16 | per-cell FFI path: `sqlite3_column_value` 5.1, `DirectRow::cell` 5.7, `SRow::str_at` 3.0, `get_i64` 2.5 | `column_value` builds a value object, then the type is dispatched again. Call `sqlite3_column_int64/text` directly by the declared column kind, once per column not per cell lookup. **-6 to -8%** |
| 3 | 12.8 | libc `malloc/_int_malloc/free/malloc_consolidate` (about 850k) | two Strings (title, body) and a row Vec per post. Allocate one `Box<str>` arena per result page. **-4 to -6%** |
| 4 | 6.8 | `loco_orm_sqlite_ffi::direct::ReadConn::query` | per-row loop; row buffer copy. **-1 to -2%** |
| 5 | 3.2 | `load.rs` `Include<user::posts>::load_with` | key grouping; pre-size the map and use a sort-merge for sorted keys. **-1 to -2%** |

Together about **-15%** of Ir (b5 527 µs would go to about 450 µs, roughly 2.9x to 3.4x over SeaORM at equal settings).
The engine is 38% (`sqlite3VdbeExec` 21%), so the 10x line (388 µs) is out of reach from client work alone.

### b1 / b4 point ops (14.0k / 16.5k Ir): two fixed per-statement costs in loco-orm

| # | % of b1 | file:fn | proposal and expected gain |
|---|---:|---|---|
| 1 | 7.2 (1.0k Ir) | `exec/instrument.rs` `Hooks::tag` (a `str::contains` search of the SQL text on every statement; 463 Ir exclusive) | compute the tag once per statement shape (store it with the `Label`) or skip it when no hook is installed. **-7% b1, -6% b4** |
| 2 | 5.8 (0.8k Ir) | `ReadConn::query`: `HashMap<Box<str>, Prepared>::contains_key::<str>` plus the get (hashes the full SQL string each call) | key the prepared cache by the interned Label pointer or a precomputed hash. **-5% b1** |
| 3 | 3.4 | `memcpy` (row copy) | **-1 to -2%** |
| 4 | 2.7 | `parse_naive_fast` | same as b5 item 1 |
| 5 | 2.2 | `Handle::direct` | **-1%** |

Items 1 and 2 are also why scope_bench's SQLite per-request numbers look relatively large: they are pure per-call overhead on a 1.7 µs op.

## PostgreSQL client side: top 5 (b1/b3/b4 are 5% or less of wall; the server and the wire are the rest)

A single-statement op is 18-27k Ir, about 3 µs of a 56-130 µs op. Removing all loco-orm code would be 1-2% of wall; this is
why loco-orm sits at 1.0-1.05 of the held floor in F4-gap.md. Remaining client hotspots:

| # | % (b1 / b3 / b4) | where | proposal and expected gain |
|---|---|---|---|
| 1 | 3.1 / 4.2 / 2.7 | `tracing::Instrumented` around `PgConnection::run` and `fetch_many` (sqlx) | sqlx creates spans even with no subscriber. Not loco code; would need sqlx built without the spans. **-3 to -4% of client Ir** |
| 2 | 7.0 / 5.8 / 9.1 | libc `memcpy` (BytesMut `split_to`, `binary_cell`, params encode) | **-2 to -3%** |
| 3 | 4.5 / 2.9 / 4.0 | `driver/postgres.rs` `binary_cell` | resolve the decoder per column once per result set. **-2%** |
| 4 | 0 / 3.2 / 0 | `driver/postgres.rs` `warn_unknown_oids` (insert path only; 844 Ir) | cache the check per prepared statement. **-3% on b3 client Ir** |
| 5 | 2.5 / 1.6 / 2.2 | `Hooks::tag` `StrSearcher` | same fix as SQLite b1 item 1 |

PG b5 (6.08M Ir, loco 1.18 of raw in one table but 0.87-1.02 paired): `binary_cell` 15.8%, malloc/free about 19%,
sqlx `DataRow::decode_body` 5.9%, sqlx stream `Yielder` 4.2%, `Include::load_with` 3.5%, `get_timestamp` 3.3% plus
`from_num_days_from_ce_opt` 2.0%, `str::from_utf8` 2.8%. Proposals: per-column decoder resolved once per result set (about **-6%**),
per-page string arena (**-5%**), skip `from_utf8` revalidation on server-validated text (**-2%**, needs unsafe; not recommended).
Total about -13% of client Ir, or well under 1% of wall because b5 on PG is server and transfer bound.

## Caveats

- Ir, not wall time; no wall confirmation of any proposed gain.
- callgrind attributes `memset` callers poorly through the SQLite amalgamation (no debug info); item 3 of b3 is inferred.
- 1 core pinned (`taskset -c 0`) for SQLite; PG client under valgrind, server unpinned and unprofiled.

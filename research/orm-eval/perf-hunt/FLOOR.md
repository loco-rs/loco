# Floor: direct SQLite C API vs loco-orm vs SeaORM (SQLite)

Floor binary: `sqlx-raw/src/bin/bench_floor.rs`. One connection, statements prepared once per SQL text, rows decoded by hand into the same structs, no async, no pool. Same data, schema, pragmas (tuned) and iteration counts as `bench.rs` / `bench_extra.rs`.
Method: release builds, median of 3 passes, each value a median of 5 runs; pinned = `taskset -c 0`. Data: `/home/user/orm-bench-work/ph/{f,s,b_lo,c_lo,b_sq,c_sq}_*.json`.

## Pinned, µs per op (c5/c7 per batch)

| op | floor | loco | raw sqlx | SeaORM | sea ÷ loco | loco ÷ floor |
|---|---|---|---|---|---|---|
| b1 | 1.2 | 6.6 | 17.5 | 25.4 | 3.8 | 5.7 |
| b2 | 25.9 | 57.0 | 157 | 214 | 3.8 | 2.2 |
| b3 | 16.8 | 34.1 | 52 | 177 | 5.2 | 2.0 |
| b4 | 6.1 | 15.8 | 23.8 | 76 | 4.8 | 2.6 |
| b5 | 368 | 732 | 1802 | 3973 | 5.4 | 2.0 |
| c1 | 303 | 506 | 1303 | 2089 | 4.1 | 1.7 |
| c2 | 101 | 249 | 419 | 560 | 2.3 | 2.5 |
| c3 | 54 | 127 | 288 | 309 | 2.4 | 2.4 |
| c4 | 90 | 103 | 144 | 160 | 1.6 | 1.1 |
| c5 | 682 | 1545 | 1592 | 2121 | 1.4 | 2.3 |
| c6 | 3.6 | 10.9 | 17.0 | 19.0 | 1.7 | 3.0 |
| c7 | 64 | 115 | 111 | 191 | 1.7 | 1.8 |
| c8 | 22 | 23 | 33 | 39 | 1.7 | 1.1 |
| c9 | 0.9 | 2.1 | 13.5 | 20 | 9.4 | 2.4 |
| c10 | 7.1 | 18 | 56 | 66 | 3.7 | 2.5 |
| c11 | 1.4 | 3.8 | 14.9 | 21 | 5.7 | 2.6 |

Unpinned (the normal case): sea ÷ loco is 10.0 b2, 7.2 b5, 6.4 c1, 5.8 c2, 7.2 c3, 10.4 c10, 23.9 c11, 37.4 c9, but only 2.6 b1, 3.3 b3, 2.8 b4, 2.0 c6, 1.5 c5, 1.6 c7. Single-row reads and every write still hop to the sqlx worker thread (loco unpinned b1 34 µs, floor 1.1).

## Where the time between loco and the floor goes

- **b1 (find by pk), and any `first`/`find`:** `Pool::fetch_first` did not call `try_direct`; only `Pool::fetch` did. So these ran on the sqlx worker. Routing `fetch_first` to `try_direct` (patch: `fetch-first-direct.patch`, 3 lines in `driver/mod.rs`) measured b1 6.6 → 2.76 µs pinned and 34.4 → 2.57 µs unpinned. SeaORM ÷ loco for b1 becomes 9.2x pinned, 34x unpinned. Not applied to the tree yet: `driver/mod.rs` is CORE's file.
- **c9 / c11:** already direct (c9 2.1, c11 3.8 µs); the remaining 2.4–2.6x over the floor is render, Row construction (an `Arc<Rows>` and a `Row` per result row) and model decode.
- **Multi-row direct reads (b2, b5, c1–c3, c10):** 1.7–2.5x over the floor. This is the Cell copy out of `ReadConn`, per-row `Row::new`, and decode into the model (a `String` per text column); the floor decodes straight from the statement into the struct.
- **Writes (b3, b4, c5, c6, c7):** all go through sqlx (a worker-thread hop per statement, sqlx statement cache, `SqliteArguments` bind copies). Pinned they sit at 1.8–3.0x the floor; unpinned the hop dominates (b4 48 µs vs floor 6). The next large item is an own-connection write path (one dedicated read-write `ReadConn` sibling used outside transactions, WAL), mirroring P1. c5 and c7 additionally pay `write::stored_row_into` and bind building, about 2.3x the floor.
- **c4, c8:** SQLite executes the query; loco is within 1.1x of the floor.

## What 10x over SeaORM needs

Pinned, where SeaORM time ÷ 10 is the budget: b1 2.5 µs (now 6.6; 2.76 with the patch), b2 21 (57), b3 17.7 (34), b4 7.6 (15.8), b5 397 (732), c1 209 (506), c2 56 (249), c3 31 (127), c4 16 (103), c5 212 (1545), c6 1.9 (10.9), c7 19 (115), c8 3.9 (23). The floor is already above that budget for b2 (25.9 vs 21), c1, c2, c3, c4, c5, c6, c7, c8 and c10 (7.1 vs 6.6), so 10x over SeaORM is not reachable for those on SQLite however loco-orm is written; the most it can reach is the floor's own multiple (SeaORM ÷ floor: b2 8.3, c1 6.9, c2 5.5, c3 5.8, c4 1.8, c5 3.1, c6 5.3, c7 3.0, c8 1.8, c10 9.3). Scenarios with room for 10x: b1 (budget 2.5 µs, floor 1.2), c9 (2.0 vs 0.9), c11 (2.1 vs 1.4), and marginally b3 (17.7 vs 16.8), b4 (7.6 vs 6.1) and b5 (397 vs 368), which need loco-orm within 1.05–1.25x of the floor.

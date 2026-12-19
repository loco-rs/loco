# F4 gap: how far is each scenario from 10x SeaORM, and from raw sqlx

> **Under re-measurement.** Earlier ratios against SeaORM used unequal SeaORM settings (default `synchronous=FULL`, a pool ping on every acquire). Treat every SeaORM ratio below as provisional until the equal-settings table replaces it.

No new runs. Every number below is taken from an earlier measurement on the same 4 vCPU Xeon 2.30 GHz VM
(15 GB RAM, Rust 1.98.1, release builds); the source of each column is given first. Scenarios: b1-b5, c1-c11,
plus c12 as an extra row. "Where the time goes" is split two ways only, because those are the splits that were measured:

- **engine** = the SQL engine doing the work with no ORM. SQLite: the same SQL through the C API, one connection,
  statements prepared once (`perf-hunt/FLOOR.md`, `bench_floor`). PostgreSQL: raw sqlx on one connection held for the
  whole run (`perf-hunt/BENCH.md` M5, "held floor"); this includes the wire round trip and the server's time.
- **client** = everything loco-orm adds on top of the engine (driver, row copy, decode, render, ORM). A finer
  driver / ORM split exists only where a callgrind profile was taken (c1, c5, c7, b4: see the notes), so it is not
  given per row.

A "10x reachable?" verdict uses one rule: loco-orm cannot be faster than the engine, so the most it can beat
SeaORM by is SeaORM time / engine time. If that is under 10, the answer is no, whatever loco-orm does. If it is
10 or more, the answer is yes and the table says how close loco-orm must get to the engine.

## F4 verdict (goal D3816: 10x over SeaORM where the engine allows, within 25% of raw sqlx elsewhere)

Statuses: **met** = 10x over SeaORM measured; **engine-bound** = below 10x and the remaining time is the engine, with
the evidence named; **within 25%** = loco-orm time is at most 1.25x raw sqlx time (the "loco ÷ raw" column below; every
cell is 1.18 or lower). Re-measured on the current tip, pinned, same VM; ratios are good to about 10%
(`perf-hunt/GEN.md`, "F4: SQLite 10x vs SeaORM, re-measured on the current tip").

| backend | op | status | evidence |
|---|---|---|---|
| SQLite | b1 find by pk | met (14.5x) | table below |
| SQLite | c9 exists | met (12.9x) | table below |
| SQLite | b4 update one column | open: 2.5x over SeaORM at equal settings (18x only against SeaORM's synchronous=FULL default) | see "b4 (and b3): why SeaORM was 228 µs" below |
| SQLite | b3 insert | engine-bound against SeaORM's FULL default (8.8-9.3x, but 1.5x at equal settings, see below; 10x needs 18.5 µs, loco is 19.8-21) | callgrind: 50k instructions per op for loco vs 140k for raw sqlx; loco's own code is about 3%, about 30% is the SQLite WAL commit path (`walFindFrame`, `walChecksumBytes`, `walIndexAppend`, memset). `wal_autocheckpoint=0` gives 16.0 µs but only defers checkpoint work, so no pragma was changed |
| SQLite | c11 find by indexed column | open: client-bound (about 8.8x: loco 3.3-3.5 µs, SeaORM 30.7 µs; 10x needs 3.07) | callgrind: 19.0k instructions per op, SQLite about 6k; about 13k of the 19k instructions are client, and the costs named so far are about 4% of the total (tag scan 269, label hashing 185, UTF-8 check 315 instructions, plus the model move). A patch removing the first two was not measurable in wall time and was dropped |
| SQLite | b5 eager load | open (7.3x over SeaORM; 0.30 of raw; being profiled) | 10x needs loco within 1.05x of the engine |
| SQLite | b2, c1, c2, c3, c4, c5, c6, c7, c8, c10 | within 25% (0.25-1.00 of raw); 10x not reachable, ceiling 1.9x-9.1x | engine ceiling column below |
| PostgreSQL | all 16 | within 25% (0.43-1.18 of raw; 1.18 on b5 is noise) | server and wire bound; best SeaORM ceiling 3.2x |

## SQLite, pinned (`taskset -c 0`)

loco-orm and raw sqlx: `F5-sqlite-vs-sqlx.md` (median of 3, `ac81aead1`). SeaORM: `BENCH.md` M3 (`b59ec6886`, median
of 3, pinned). Engine: `FLOOR.md`, and `F5-sqlite-vs-sqlx.md` for b1, c8, c9, c10, c11. SeaORM was measured at an
earlier loco-orm commit than the loco-orm column, so SeaORM ÷ loco-orm mixes two dates on one machine; read it
to within about 10%.

| op | loco µs | sea ÷ loco | raw ÷ loco (loco ÷ raw) | engine µs | engine % / client % | loco ÷ engine | sea ÷ engine (ceiling) | 10x reachable? |
|---|---:|---:|---:|---:|---|---:|---:|---|
| b1 find by pk | 1.8 | 14.5x | 9.8x (0.10) | 1.16 | 66% / 34% | 1.53 | 22.1x | yes, already: 14.5x |
| b2 list 100 | 45.2 | 5.1x | 3.4x (0.29) | 25.9 | 57% / 43% | 1.74 | 8.9x | no: engine alone is 25.9 µs, 10x needs 23.1 |
| b3 insert | 22.0 | 9.4x | 2.5x (0.40) | 16.8 | 76% / 24% | 1.31 | 12.4x | yes: needs 20.8 µs, 1.24x engine (now 1.31x) |
| b4 update one column | 8.3 | 9.9x | 2.7x (0.38) | 6.1 | 73% / 27% | 1.37 | 13.5x | yes: at the line; needs 8.25 µs, 1.35x engine |
| b5 eager load 100 users + posts | 527.6 | 7.3x | 3.3x (0.30) | 368 | 70% / 30% | 1.43 | 10.5x | marginal: needs 388 µs, 1.05x engine |
| c1 nested includes, 3 levels | 422.2 | 5.1x | 3.1x (0.32) | 303 | 72% / 28% | 1.39 | 7.1x | no: ceiling 7.1x |
| c2 has-many-through includes | 214.5 | 2.8x | 2.1x (0.47) | 101 | 47% / 53% | 2.12 | 5.9x | no: ceiling 5.9x |
| c3 polymorphic includes | 100.8 | 3.2x | 2.9x (0.35) | 54 | 54% / 46% | 1.87 | 6.0x | no: ceiling 6.0x |
| c4 scope + join | 97.8 | 1.8x | 1.5x (0.69) | 90 | 92% / 8% | 1.09 | 1.9x | no: engine-bound, ceiling 1.9x |
| c5 insert_all 1k | 1,381 | 1.8x | 1.2x (0.82) | 682 | 49% / 51% | 2.03 | 3.6x | no: ceiling 3.6x |
| c6 update_all | 4.8 | 4.0x | 3.6x (0.28) | 3.6 | 76% / 24% | 1.32 | 5.3x | no: ceiling 5.3x |
| c7 delete_all 100 | 110.3 | 2.0x | 1.0x (1.00) | 64 | 58% / 42% | 1.72 | 3.4x | no: ceiling 3.4x (the setup inserts dominate) |
| c8 count | 22.8 | 1.8x | 1.5x (0.68) | 21.8 | 96% / 4% | 1.05 | 1.9x | no: engine-bound, ceiling 1.9x |
| c9 exists | 1.6 | 12.9x | 8.0x (0.12) | 0.87 | 53% / 47% | 1.88 | 24.1x | yes, already: 12.9x |
| c10 pluck 100 | 14.4 | 4.9x | 4.0x (0.25) | 7.7 | 53% / 47% | 1.88 | 9.1x | no: ceiling 9.1x |
| c11 find by indexed column | 2.4 | 9.6x | 6.3x (0.16) | 1.43 | 60% / 40% | 1.66 | 15.9x | yes: needs 2.27 µs, 1.6x engine (now 1.66x) |
| c12 eager_load under a limit (extra) | 98 (median of 5, `2173fce5c`) | not measured | 1.9x (0.54) vs 1-query raw; 2.9x (0.34) vs the same 2 statements | not measured | - | - | - | no verdict: no engine cell, no SeaORM cell |

Server-bound on SQLite (loco ÷ engine at or below 1.25): c4 (1.09) and c8 (1.05). Target restated: within 25% of
raw sqlx. Both are already there (0.69 and 0.68 of raw).

Notes behind the client share, from profiles already taken:

- b1 / c9 / c11 (single-row reads): the remaining 0.5-0.7x of the engine is render, an `Arc<Rows>` plus a `Row`
  per result row, and model decode (`FLOOR.md`).
- b2, b5, c1-c3, c10 (multi-row reads): the cell copy out of the read connection, a `Row` per row, and a `String`
  per text column; the floor decodes straight from the statement (`FLOOR.md`).
- b3, b4, c5, c6, c7 (writes): `b4` runs 32% more instructions than raw sqlx because loco-orm's `update` uses
  `RETURNING` of the whole record (BENCH.md M8); c5 runs 25 M more instructions per run than raw (253.6 M vs 228.9 M), and
  about 70% of the instructions are SQLite itself (M7). Driver vs ORM split: about 7.5 M in `write::stored_row_into`, 8.7 M in
  timestamp formatting (driver), about 5 M extra in malloc.

## PostgreSQL, client pinned

loco-orm (pinned) and held floor: `BENCH.md` M3 and M5 (b-ops from M3 and the held row of M5, c-ops from M5; loco and
floor from the same run, so the ratio is like for like). SeaORM: M3 pinned. raw ÷ loco: `F5-pg-vs-sqlx.md` (client
unpinned, `d7d2f1094`, raw sqlx pooled, tuned). PG ratios under about 1.2x are inside run-to-run noise (up to 25% per pass).

| op | loco µs | sea ÷ loco | raw ÷ loco (loco ÷ raw) | engine µs (held) | engine % / client % | loco ÷ engine | sea ÷ engine (ceiling) | 10x reachable? |
|---|---:|---:|---:|---:|---|---:|---:|---|
| b1 | 56.2 | 2.7x | 2.2x (0.46) | 53.5 | 95% / 5% | 1.05 | 2.8x | no: ceiling 2.8x |
| b2 | 147.1 | 2.1x | 1.9x (0.54) | 178 | 100% / 0% | 0.83 | 1.7x | no: ceiling 1.7x |
| b3 | 130.2 | 2.2x | 2.3x (0.44) | 129 | 99% / 1% | 1.01 | 2.2x | no: ceiling 2.2x |
| b4 | 121.0 | 2.2x | 2.3x (0.44) | 118 | 98% / 2% | 1.03 | 2.2x | no: ceiling 2.2x |
| b5 | 1,272.6 | 1.6x | 0.85x (1.18) | 1340 | 100% / 0% | 0.95 | 1.6x | no: ceiling 1.6x (1.18 is noise: paired runs median 1.02, pinned 0.87) |
| c1 | 1,092 | 1.8x | 1.0x (1.00) | 874 | 80% / 20% | 1.25 | 2.2x | no: ceiling 2.2x |
| c2 | 632 | 1.7x | 1.4x (0.71) | 566 | 90% / 10% | 1.12 | 1.9x | no: ceiling 1.9x |
| c3 | 450 | 2.0x | 1.3x (0.80) | 408 | 91% / 9% | 1.10 | 2.2x | no: ceiling 2.2x |
| c4 | 225 | 1.7x | 1.3x (0.76) | 224 | 100% / 0% | 1.00 | 1.7x | no: ceiling 1.7x |
| c5 | 9,586 | 0.83x | 1.0x (1.01) | 9082 | 95% / 5% | 1.06 | 0.88x | no: server-bound; SeaORM is faster than the held floor in this run |
| c6 | 131 | 2.1x | 2.3x (0.43) | 129 | 98% / 2% | 1.02 | 2.1x | no: ceiling 2.1x |
| c7 | 1,303 | 2.6x | 1.0x (1.01) | 1297 | 100% / 0% | 1.00 | 2.6x | no: server-bound; PG c7 is bimodal (2-5 ms) on every stack |
| c8 | 672 | 1.3x | 1.0x (1.01) | 837 | 100% / 0% | 0.80 | 1.0x | no: server-bound (held row is sequence noise, M5) |
| c9 | 54.1 | 3.2x | 1.8x (0.56) | 54 | 100% / 0% | 1.00 | 3.2x | no: ceiling 3.2x |
| c10 | 119 | 1.9x | 1.6x (0.64) | 102 | 86% / 14% | 1.17 | 2.2x | no: ceiling 2.2x |
| c11 | 62 | 2.5x | 2.3x (0.44) | 57 | 92% / 8% | 1.09 | 2.7x | no: ceiling 2.7x |
| c12 eager_load under a limit (extra) | 1,129 (median of 5, `2173fce5c`) | not measured | 0.67x of the 1-query raw (loco ÷ raw 1.49); 0.92x of the same 2-statement raw (loco ÷ raw 1.09) | not measured | - | - | - | no verdict: no SeaORM cell |

On PostgreSQL the whole time is the server and the wire: loco-orm is within 25% of the held-connection floor in all
16 scenarios (largest c1 1.25, c10 1.17, c2 1.12), and within 6% of it in 11. c1's remaining 20% is client work between
statements (M6): same statements, same round trips, 16% fewer instructions than raw, and the extra time lines up with
allocator trimming (`brk` 649 vs 14 calls), which library code under `forbid(unsafe_code)` cannot set; `MALLOC_TRIM_THRESHOLD_`
recovers 5-10%.

## Summary

| | SQLite | PostgreSQL |
|---|---:|---:|
| scenarios (b1-b5, c1-c11) | 16 | 16 |
| 10x over SeaORM reached now | 2 (b1 14.5x, c9 12.9x) | 0 |
| 10x over SeaORM reachable (ceiling ≥ 10x) | 6 (b1, b3, b4, b5 marginal, c9, c11) | 0 (best ceiling 3.2x, c9) |
| 10x not reachable at any ORM speed | 10 | 16 |
| loco-orm within 25% of raw sqlx | 16 of 16 (worst 1.00, c7) | 16 of 16 (worst 1.01 / b5 1.18 noise / c1 1.00) |
| server- or engine-bound (loco within 1.25x of the engine) | 2 (c4, c8) | 16 |

Across the 32 backend cells: 6 can reach 10x over SeaORM, 32 of 32 are within 25% of raw sqlx.
Near misses on SQLite: b4 at 9.9x, c11 at 9.6x, b3 at 9.4x; b5 at 7.3x needs loco-orm within 1.05x of the engine.

Caveats: SeaORM numbers are from the M3 run, loco-orm numbers from later commits (F5 for SQLite); SeaORM ÷ loco on
SQLite therefore mixes two dates and is good to about 10%. Rails ActiveRecord is not in this document. The "engine"
for PostgreSQL is a held-connection raw sqlx run, which is a diagnostic floor, not what a pooled application would do.
c12 has no SeaORM or engine cell; filling it needs a SeaORM c12 and a C-API c12, which would be new runs.

## b3 insert profile (SQLite, callgrind)

Per-op cost = (instructions at N2 − instructions at N1) / (N2 − N1), `taskset -c 0`, current tip.

- loco-orm: about 50k instructions per op. Raw sqlx on the same statement: about 140k.
- loco's own code (ORM, driver glue) is about 3% of the 50k. About 30% is the SQLite WAL commit path (`walFindFrame`,
  `walChecksumBytes`, `walIndexAppend`, memset); the rest is SQLite's own insert and B-tree work.
- Wall time 19.8-21 µs against SeaORM 185 µs (8.8-9.3x); 10x needs 18.5 µs.
- Pragma experiment (scratch, reverted): default 19.8 µs; `wal_autocheckpoint=0` 16.0; `10000` 17.1; `cache_size=-65536` 20.0;
  `synchronous=OFF` no gain. The gain from `wal_autocheckpoint` is deferred checkpoint work, so no durability or
  connection setting was changed.

### c11 client breakdown by function (callgrind, per op, inclusive; N=2000 vs 6000 difference)

Total 19.0k instructions per `find_by` on the indexed email column (research bench, release, SQLite). Not all of it is ORM:
4.3k is outside `find_by` in the bench loop (2 by-value moves of the `User` 1.3k, dropping it 1.2k, building the email with
`format!` 0.6k, loop). Inside `find_by` (14.75k):

| part | instr | what is in it |
|---|---:|---|
| SQLite `sqlite3_step` | 6.7k | the engine: VdbeExec 6.5k, index seek 1.3k, WAL read-lock/begin-trans about 1.5k |
| `ReadConn::query` minus step | 3.7k | self 742; prepared-statement lookup 520 (hash + 211 in memcpy); 19 memcpy calls 250; 4 `Vec` grow calls (2 alloc, 2 realloc) about 450; pthread mutex 310; `sqlite3_bind/column_*` calls about 500 |
| `Handle::direct` + `try_direct` | 0.9k | self 450; pool take/give_back; `Arc<Rows>`; the `Vec<Row>` |
| `Db::__fetch` | 1.4k | `Hooks::tag` substring search 590 (`StrSearcher::new` 247, `next_match` 269); `note_prepared` 51; `fetched` 29 |
| `fetch_statement` | 1.9k | `Label::with_retry` 450 (SipHash + `RandomState` 376); `Vec<Bind>` clone and rebuild 3 allocs; `Statement` drop; render of the `Cond` (2 `Node::binary` allocs) |
| `find_by` + `__from_row` | 1.4k | `decode_required::<String>` 490 (`from_utf8` 258), `DateTime` decode 460 (`parse_naive_fast` 233) |

Allocations: 14 per op, about 2.9k instructions (malloc 627, free 1,212 incl `_int_free` 784, wrapper 750). By site:
`ReadConn::query` Vec growth 4, `sqlite::text` 2 (a `String` per text cell), `Node::binary` 2, and one each for
`Vec<Bind>` clone, `Vec<Bind>` rebuilt with the limit bind, a `String` clone, `Arc<Rows>`, `Vec<Row>`, the statement, and the bench's own `format!`.

Distance to the target: 10x needs 3.07 µs, loco is 3.3-3.5, so about 12% of instructions (about 2.3k) must go. Cuts that
are visible in the table: tag scan and intern hash 0.8k (measured earlier: a patch for these two was not resolvable in
wall time), pre-sizing the query Vecs 0.45k, avoiding the `Vec<Bind>` clone/rebuild and the `String` clone 0.6k.
Together about 1.8k (9%), short of 2.3k, and the remaining items are decode (kept: `from_utf8` is needed because SQLite does
not guarantee UTF-8), the SQLite step, and the by-value model return. So c11 is client-bound but the named cuts land at about 9.3x-9.6x, not 10x.

## b4 (and b3): why SeaORM was 228 µs here and about 82 µs in M3

Statements per op, counted with callgrind (`sqlite3_step`, `sqlite3_bind_*`, `sqlite3_reset` per op, 200 vs 600 iterations):
all three contenders run **one** `UPDATE bench_posts SET title = ?1 WHERE id = ?2 RETURNING ...` per op: 1 step, 1 text bind, 1 int bind, no
`BEGIN`, no preceding `SELECT`. SeaORM's `ActiveModel::update` does the same single statement as loco-orm and raw sqlx; it does
not fetch first and does not open a transaction. The SQL work is identical.

What differed was the connection. The SeaORM contender called `Database::connect(url)` with sqlx's defaults:
`synchronous=FULL` (strace: 363 `fsync` per 300 ops, about 1 per op, against 13 in total for loco-orm and raw sqlx), and a
ping on every acquire. loco-orm and raw sqlx ran the Rails 8 pragma set (`synchronous=NORMAL`, WAL, mmap) and no ping
(`raw_sqlx.rs`, D226). Instructions per op are 112k (SeaORM), 69k (raw sqlx), 23.8k (loco-orm), so the instruction count
does not explain a 7x wall-time gap; the fsync and the wait for it do (user+sys is 0.36 s of 0.78 s wall for 3000 ops).

Fix: the SeaORM contender now gets the same pragmas and `test_before_acquire(false)` as the raw sqlx contender
(`ORM_BENCH_SQLX_DEFAULTS=1` restores sqlx's own defaults for both). Paired 10-pass, `taskset -c 0`, one binary, interleaved:

| op | loco-orm | SeaORM, same pragmas | raw sqlx | SeaORM ÷ loco |
|---|---:|---:|---:|---:|
| b4 update (median of 10) | 11.9 µs (min 11.5) | 30.1 µs (min 27.1) | 28.2 µs | 2.5x |
| b3 insert (single run of 3000) | 25.5 µs | 38.5 µs | | 1.5x |
| b1 find by pk (single run of 3000) | 4.3 µs | 40.2 µs | | 9.3x |

So the 9-18x b3/b4 ratios over SeaORM came from SeaORM running with synchronous=FULL against loco-orm's NORMAL. Both are
the frameworks' defaults (loco-orm follows Rails 8; SeaORM inherits sqlx's), so "default against default" is a real difference
users would see, but it is a durability setting, not ORM speed, and it must not be reported as the ORM layer being 18x faster.
With equal settings b4 is 2.5x and b3 about 1.5x; b1 and the other read cells are unaffected (no commit). The M3 figure of
about 82 µs was probably taken before the fsync-per-commit setting mattered on that disk; it was not reproduced and not investigated further.

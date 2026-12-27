# F4 re-measure: loco-orm vs SeaORM vs raw sqlx (notes)

Measurement notes only; no code. Medians over 10 passes; paired ratios are the median of per-pass ratios with [min-max].

## Method
- Tree: integration 834f0dea5 merged with c699bf03e (identical to b5b2a820a: `git diff 650f423d4 b5b2a820a` is empty; `git rev-parse 650f423d4^{tree} b5b2a820a^{tree}` gives `d4b33c90469f08c89ed6caaf879fc4673468f214` for both; b5b2a820a is on the remote). All contender binaries rebuilt clean from it (release, rust 1.98.1).
- 4 vCPU VM, Postgres 16 local. Every run `taskset -c 0`; contenders interleaved per pass with rotating order; 10 passes; engine floor re-measured in every pass on the same box.
- Harnesses: research/orm-eval/{loco-orm,sea-orm,sqlx-raw} (b1-b5 serial and c1-c11 extra) and the loco-orm-bench crate (b1-b5, adds diesel on SQLite, "crate harness only").
- Engine: SQLite = `bench_floor` (C API, one connection, cached statements, hand decode); PG = raw sqlx on one held connection.

## Settings equality (research harness)
| setting | loco-orm | sea-orm | sqlx raw (BENCH_RAW_TUNED=1, BENCH_POOL_CHECK=off) |
|---|---|---|---|
| journal_mode / synchronous | WAL / NORMAL | WAL / NORMAL | WAL / NORMAL |
| cache_size / mmap_size | 2000 / 134217728 | 2000 / 134217728 | 2000 / 134217728 |
| row buffer, foreign_keys, case_sensitive_like | 50, ON, ON | 50, ON, ON | 50, ON, ON |
| pool size | 32 | 32 | 32 |
| statement cache | 100 | 100 | 100 |
| test_before_acquire | off (idle >= 1 s only) | off | off |
| PG connection mode | pooled, acquire per statement | same | same (held connection only for the engine column) |
Crate harness: pool 10, diesel single connection, SQLite only.

## Results (microseconds, median of 10 passes)
Columns: loco | SeaORM | raw | engine, SeaORM/loco paired [min-max], loco/raw, SeaORM/engine, spread (loco/sea/raw; * = over 10%).
```
== sqlite
cell                                 loco      sea      raw   engine | sea/lo  [min-max]   lo/raw  | sea/eng | spread lo/se/sq
b1_find_by_pk                         2.2     35.5     22.1      1.7 | 16.12x [11.72-19.37]  0.11 |   20.5x | 53%* 36%* 39%* n=10
b2_list_100                          50.3    350.0    245.6     34.3 |  7.06x [5.68-9.72]  0.20 |   10.2x | 45%* 50%* 26%* n=10
b3_insert                            35.7     66.7     73.9     30.5 |  1.93x [1.48-2.31]  0.48 |    2.2x | 26%* 42%* 26%* n=10
b4_update_one_column                 13.6     38.3     32.0     11.1 |  2.81x [1.92-3.75]  0.42 |    3.4x | 48%* 43%* 40%* n=10
b5_eager_100_users_posts            718.6   5369.5   2657.1    511.7 |  7.81x [5.40-9.22]  0.25 |   10.5x | 35%* 47%* 43%* n=10
c1_nested_includes_3level           566.9   3022.7   1999.3    453.6 |  5.12x [3.62-6.94]  0.27 |    6.7x | 41%* 53%* 43%* n=10
c2_has_many_through_includes        286.0    964.8    674.8    127.9 |  2.98x [2.41-3.96]  0.44 |    7.5x | 45%* 73%* 67%* n=10
c3_polymorphic_includes             130.0    437.7    355.7     70.6 |  3.46x [2.74-5.18]  0.33 |    6.2x | 47%* 80%* 78%* n=10
c4_scope_join                       128.1    296.0    221.4    118.3 |  2.66x [1.87-3.82]  0.50 |    2.5x | 53%* 71%* 59%* n=10
c5_insert_all_1k                   2303.4   3490.8   2246.8   1090.6 |  1.53x [1.00-2.02]  0.95 |    3.2x | 57%* 41%* 42%* n=10
c6_update_all                         6.9     26.6     22.5      5.5 |  3.42x [2.57-4.45]  0.33 |    4.8x | 39%* 38%* 30%* n=10
c7_delete_all_100                   193.3    237.2    164.6    107.8 |  1.21x [0.88-1.49]  1.10 |    2.2x | 46%* 44%* 54%* n=10
c8_count                             33.8     56.8     42.0     34.7 |  1.67x [1.06-2.34]  0.77 |    1.6x | 57%* 42%* 73%* n=10
c9_exists                             2.3     27.3     15.4      1.2 | 11.67x [7.83-15.22]  0.15 |   22.3x | 63%* 49%* 47%* n=10
c10_pluck_100                        15.4    112.3     77.6     10.7 |  6.59x [4.49-9.62]  0.20 |   10.5x | 63%* 63%* 48%* n=10
c11_find_by_indexed                   2.9     29.0     16.5      2.0 | 10.90x [6.86-14.38]  0.18 |   14.7x | 55%* 47%* 38%* n=10
== postgres
cell                                 loco      sea      raw   engine | sea/lo  [min-max]   lo/raw  | sea/eng | spread lo/se/sq
b1_find_by_pk                        62.6    219.4    144.4     59.5 |  3.63x [3.12-5.27]  0.42 |    3.7x | 25%* 75%* 41%* n=10
b2_list_100                         200.7    537.1    384.5    223.8 |  2.68x [2.21-3.54]  0.53 |    2.4x | 25%* 43%* 37%* n=10
b3_insert                           285.0    740.5    600.9    206.4 |  2.80x [1.59-4.00]  0.44 |    3.6x | 90%* 50%* 35%* n=10
b4_update_one_column                213.6    701.4    548.4    182.1 |  3.86x [2.08-5.37]  0.38 |    3.9x | 91%* 55%* 53%* n=10
b5_eager_100_users_posts           2233.6   3393.4   2367.1   2111.0 |  1.53x [1.28-2.16]  0.91 |    1.6x | 49%* 34%* 35%* n=10
c1_nested_includes_3level          2009.6   3420.1   2186.0   1436.4 |  1.70x [1.39-2.63]  0.89 |    2.4x | 51%* 19%* 38%* n=10
c2_has_many_through_includes       1077.7   2063.6   1540.0   1127.9 |  2.07x [1.53-2.80]  0.66 |    1.8x | 57%* 27%* 27%* n=10
c3_polymorphic_includes             747.9   1673.1   1393.3    629.1 |  2.25x [1.95-2.90]  0.54 |    2.7x | 65%* 47%* 45%* n=10
c4_scope_join                       451.1    761.8    731.0    455.8 |  1.76x [1.34-2.32]  0.65 |    1.7x | 78%* 29%* 35%* n=10
c5_insert_all_1k                  16094.3  16593.9  15512.1  14230.6 |  1.09x [0.77-1.67]  1.03 |    1.2x | 57%* 48%* 45%* n=10
c6_update_all                       235.7    679.8    560.7    195.7 |  3.02x [2.29-4.70]  0.40 |    3.5x | 88%* 46%* 35%* n=10
c7_delete_all_100                  2339.9   2856.6   2748.7   2368.7 |  1.22x [0.51-2.27]  0.89 |    1.2x | 186%* 119%* 116%* n=10
c8_count                           1125.7   1414.0   1117.8    999.3 |  1.27x [1.07-1.75]  0.99 |    1.4x | 43%* 21%* 28%* n=10
c9_exists                            67.2    245.7    134.2     59.1 |  3.79x [2.07-5.86]  0.49 |    4.2x | 42%* 112%* 39%* n=10
c10_pluck_100                       170.6    431.6    269.7    125.4 |  2.80x [1.94-3.31]  0.62 |    3.4x | 29%* 49%* 45%* n=10
c11_find_by_indexed                  69.7    188.3    153.1     62.5 |  2.81x [2.26-3.82]  0.46 |    3.0x | 13%* 60%* 61%* n=10
```
Every research cell has spread over 10% (25-90%, PG c7 over 100%). Use the paired ratios, not the single numbers.

## Crate harness (loco-orm-bench, pool 10, 10 runs)
```
sqlite
  diesel b1=1.9(20%) b2=39.6(22%) b3=15.9(34%) b4=15.4(19%) b5=2207.4(8%)
  loco-orm b1=2.0(7%) b2=44.0(21%) b3=20.5(21%) b4=12.1(26%) b5=2275.2(7%)
  sea-orm b1=23.4(13%) b2=159.1(22%) b3=29.9(25%) b4=25.5(54%) b5=4832.2(6%)
  sqlx b1=9.4(7%) b2=169.1(14%) b3=46.0(15%) b4=31.4(28%) b5=4876.2(9%)
postgres
  loco-orm b1=60.0(11%) b2=178.5(28%) b3=190.9(66%) b4=139.7(34%) b5=13339.0(10%)
  sea-orm b1=97.6(50%) b2=300.4(18%) b3=464.5(22%) b4=445.4(49%) b5=14652.4(9%)
  sqlx b1=79.1(21%) b2=275.9(34%) b3=480.3(43%) b4=411.1(25%) b5=14495.3(10%)
```
Only SQLite b5 (all four contenders) and PG b5 for SeaORM/sqlx are under 10% spread. diesel has no PG cell (built without libpq).

## Engine-floor drift, min / median / max over the 10 passes
```
SQLite engine (bench_floor), b
  b1_find_by_pk                  min       1.4 med       1.7 max       2.1  max/min 1.51
  b2_list_100                    min      27.5 med      34.3 max      47.0  max/min 1.71
  b3_insert                      min      29.5 med      30.5 max      32.5  max/min 1.10
  b4_update_one_column           min      10.3 med      11.1 max      16.5  max/min 1.61
  b5_eager_100_users_posts       min     436.4 med     511.7 max     731.7  max/min 1.68
SQLite engine, c
  c1_nested_includes_3level      min     341.2 med     453.6 max     542.1  max/min 1.59
  c2_has_many_through_includes   min     102.1 med     127.9 max     247.7  max/min 2.43
  c3_polymorphic_includes        min      60.9 med      70.6 max      98.8  max/min 1.62
  c4_scope_join                  min     103.8 med     118.3 max     170.0  max/min 1.64
  c5_insert_all_1k               min     801.8 med    1090.6 max    1239.6  max/min 1.55
  c6_update_all                  min       4.4 med       5.5 max       6.6  max/min 1.50
  c7_delete_all_100              min      83.3 med     107.8 max     136.4  max/min 1.64
  c8_count                       min      26.3 med      34.7 max      53.0  max/min 2.01
  c9_exists                      min       1.0 med       1.2 max       2.0  max/min 1.95
  c10_pluck_100                  min       8.5 med      10.7 max      16.0  max/min 1.89
  c11_find_by_indexed            min       1.7 med       2.0 max       3.2  max/min 1.84
PG engine (held conn), b
  b1_find_by_pk                  min      57.0 med      59.5 max      63.7  max/min 1.12
  b2_list_100                    min     198.3 med     223.8 max     261.7  max/min 1.32
  b3_insert                      min     181.3 med     206.4 max     323.6  max/min 1.79
  b4_update_one_column           min     137.5 med     182.1 max     329.2  max/min 2.39
  b5_eager_100_users_posts       min    1905.8 med    2111.0 max    2309.5  max/min 1.21
PG engine (held conn), c
  c1_nested_includes_3level      min    1214.9 med    1436.4 max    2018.8  max/min 1.66
  c2_has_many_through_includes   min     813.7 med    1127.9 max    1677.8  max/min 2.06
  c3_polymorphic_includes        min     520.4 med     629.1 max     711.8  max/min 1.37
  c4_scope_join                  min     325.9 med     455.8 max     645.4  max/min 1.98
  c5_insert_all_1k               min   10025.2 med   14230.6 max   17342.7  max/min 1.73
  c6_update_all                  min     161.9 med     195.7 max     446.2  max/min 2.76
  c7_delete_all_100              min    1897.3 med    2368.7 max    2834.0  max/min 1.49
  c8_count                       min     833.6 med     999.3 max    1173.4  max/min 1.41
  c9_exists                      min      49.6 med      59.1 max      64.2  max/min 1.29
  c10_pluck_100                  min     114.6 med     125.4 max     149.3  max/min 1.30
  c11_find_by_indexed            min      54.9 med      62.5 max      70.4  max/min 1.28
```
The floor moves 1.1-2.8x between passes with no trend (last pass / first pass about 1): the VM, not a contender, causes the spread.

## PG c7 (delete_all of 100 rows)
Cause (probable, not isolated): Postgres checkpoint churn. `pg_stat_bgwriter` shows 199 requested vs 4 timed checkpoints (max_wal_size 1 GB reached by the bench's own write volume), so a commit sometimes waits behind checkpoint I/O. A plain fsync is fast when idle (about 50 us, `pg_test_fsync`), so it is not a slow disk. c7 shows 116-186% spread on every stack, including the engine, so it is not an ORM effect.

## Caveats
- Absolute times are about 1.6-2x slower than the earlier F4-gap run on a different VM (research b5: 719 us SQLite, 2234 us PG against 527.6 / 1272.6). Do not mix F4-gap engine values with these.

## SQLite profile of the cells nearest the engine (c4, c5, c7, c8, b3)
Callgrind, one run each, whole binary (setup included), so shares are rough.
- c4, c8, b3: loco / engine is 1.08, 0.97, 1.17 on the medians. Nothing to profile.
- c7 (delete_all of 100 rows): the ORM's own work is under 1% of `delete_all`; `sqlite3_step` is about 99%. Run back to back on the same core (3 pairs, median of 5 runs each) the engine floor gave 130 / 149 / 159 us and loco 140 / 178 / 174 us, a ratio of 1.07-1.2. The 1.8 in the table comes from taking the engine figure from different passes than loco's, and the floor moves 1.5-1.6x between passes. Treat c7's loco / engine as about 1.1-1.2.
- c5 (insert_all of 1000 rows): 340.7 M instructions for loco against 243.6 M for the floor over 10 000 rows. Of the 97 M difference, `sqlite3_step` is +19 M, allocator work about 30 M, per-row ORM code about 24 M (stored_row_into, timestamp formatting, bind_owned, insert_owned, drop of Bind, InsertMany::statements). loco is 0.95 of raw sqlx on this cell.

## Backlog
- insert_all per-row alloc: reuse bind buffers and the timestamp string across rows, one statement per chunk. Estimated about 25% of the c5 gap.

## loco / engine for every research cell (paired, same pass)
Per cell: for each of the 10 passes, loco time divided by the engine-floor time measured in that pass; median and [min-max] of those 10 ratios. Engine = `bench_floor` (SQLite C API, one connection, cached statements, hand decode) or raw sqlx on a held connection (PG). The engine column is its median over 10 passes with min-max. Within a pass the engine floor runs first and the contenders later, so "same pass" is minutes apart, not simultaneous; the floor moves up to 2.8x between passes, so single ratios carry that noise. The c7 A/B below shows the effect.

| backend | cell | loco us | engine us (med; min-max of 10 passes) | loco/engine paired, median [min-max] | SeaORM/engine paired median | loco/engine > 1.5 |
|---|---|---:|---|---|---:|---|
| sqlite | b1_find_by_pk | 2.2 | 1.7 (1.4-2.1) | 1.39 [1.06-2.08] | 21.3 |  |
| sqlite | b2_list_100 | 50.3 | 34.3 (27.5-47.0) | 1.52 [1.00-1.91] | 10.6 | yes |
| sqlite | b3_insert | 35.7 | 30.5 (29.5-32.5) | 1.14 [1.06-1.29] | 2.2 |  |
| sqlite | b4_update_one_column | 13.6 | 11.1 (10.3-16.5) | 1.25 [0.76-1.68] | 3.4 |  |
| sqlite | b5_eager_100_users_posts | 718.6 | 511.7 (436.4-731.7) | 1.33 [1.11-1.92] | 9.9 |  |
| sqlite | c1_nested_includes_3level | 566.9 | 453.6 (341.2-542.1) | 1.29 [1.06-1.89] | 6.9 |  |
| sqlite | c2_has_many_through_includes | 286.0 | 127.9 (102.1-247.7) | 2.20 [1.33-2.89] | 6.5 | yes |
| sqlite | c3_polymorphic_includes | 130.0 | 70.6 (60.9-98.8) | 1.81 [1.21-2.36] | 6.5 | yes |
| sqlite | c4_scope_join | 128.1 | 118.3 (103.8-170.0) | 1.04 [0.66-1.28] | 2.4 |  |
| sqlite | c5_insert_all_1k | 2303.4 | 1090.6 (801.8-1239.6) | 2.10 [1.59-3.10] | 3.1 | yes |
| sqlite | c6_update_all | 6.9 | 5.5 (4.4-6.6) | 1.39 [0.95-1.99] | 4.4 |  |
| sqlite | c7_delete_all_100 | 193.3 | 107.8 (83.3-136.4) | 1.88 [1.40-2.26] | 2.2 | yes |
| sqlite | c8_count | 33.8 | 34.7 (26.3-53.0) | 1.03 [0.65-1.63] | 1.7 |  |
| sqlite | c9_exists | 2.3 | 1.2 (1.0-2.0) | 1.84 [0.97-3.19] | 21.5 | yes |
| sqlite | c10_pluck_100 | 15.4 | 10.7 (8.5-16.0) | 1.50 [0.95-1.97] | 8.8 | yes |
| sqlite | c11_find_by_indexed | 2.9 | 2.0 (1.7-3.2) | 1.49 [0.81-1.82] | 14.5 |  |
| postgres | b1_find_by_pk | 62.6 | 59.5 (57.0-63.7) | 1.04 [0.97-1.13] | 3.7 |  |
| postgres | b2_list_100 | 200.7 | 223.8 (198.3-261.7) | 0.93 [0.75-1.04] | 2.4 |  |
| postgres | b3_insert | 285.0 | 206.4 (181.3-323.6) | 1.35 [0.94-1.62] | 3.5 |  |
| postgres | b4_update_one_column | 213.6 | 182.1 (137.5-329.2) | 1.05 [0.78-1.50] | 4.1 |  |
| postgres | b5_eager_100_users_posts | 2233.6 | 2111.0 (1905.8-2309.5) | 1.10 [0.74-1.24] | 1.6 |  |
| postgres | c1_nested_includes_3level | 2009.6 | 1436.4 (1214.9-2018.8) | 1.36 [1.01-1.88] | 2.4 |  |
| postgres | c2_has_many_through_includes | 1077.7 | 1127.9 (813.7-1677.8) | 0.91 [0.58-1.64] | 1.9 |  |
| postgres | c3_polymorphic_includes | 747.9 | 629.1 (520.4-711.8) | 1.13 [0.95-1.61] | 2.7 |  |
| postgres | c4_scope_join | 451.1 | 455.8 (325.9-645.4) | 1.03 [0.62-1.55] | 1.8 |  |
| postgres | c5_insert_all_1k | 16094.3 | 14230.6 (10025.2-17342.7) | 1.11 [0.67-1.47] | 1.2 |  |
| postgres | c6_update_all | 235.7 | 195.7 (161.9-446.2) | 0.90 [0.48-1.88] | 3.4 |  |
| postgres | c7_delete_all_100 | 2339.9 | 2368.7 (1897.3-2834.0) | 1.06 [0.89-2.18] | 1.3 |  |
| postgres | c8_count | 1125.7 | 999.3 (833.6-1173.4) | 1.14 [0.78-1.31] | 1.4 |  |
| postgres | c9_exists | 67.2 | 59.1 (49.6-64.2) | 1.19 [0.96-1.41] | 4.6 |  |
| postgres | c10_pluck_100 | 170.6 | 125.4 (114.6-149.3) | 1.20 [1.13-1.58] | 3.3 |  |
| postgres | c11_find_by_indexed | 69.7 | 62.5 (54.9-70.4) | 1.10 [0.95-1.30] | 3.1 |  |

Cells with loco / engine above 1.5 (SQLite only; no PG cell is above 1.5): b2, c2, c3, c5, c7, c9, c10 (c10 is 1.50). Every PG cell is 0.9-1.4, so on PG the contenders' time is the engine's.

### Splits for the flagged cells (callgrind, SQLite, instructions per timed run = (4 runs - 1 run) / 3)
| cell | loco / floor instructions | where the extra goes |
|---|---:|---|
| c2 | 1.79 | eager-load machinery: `walk_stages` 17 M, BindKey dedup hash set 14 M, malloc/free about +25 M, memcpy +15 M, row cell decode 12 M; `sqlite3_step` equal |
| c3 | 1.52 | allocator about +17 M, row cell and text decode about +20 M, id hashing 5 M; step equal |
| c9 | 2.24 | fixed per-call cost of about 7 k instructions (about 1 us): statement key compare (`SelectAst` eq 1.5 M), render copies (memcpy 4.6 M), malloc/free, `ReadConn::query`; step equal |
| c10 | 1.48 | per-row allocation (about +25 M) and row copies; step equal |
| c5 | see above | step +19 M, allocator about 30 M, per-row ORM code about 24 M |
| c7 | 1.07-1.2 adjacent in time | artifact: `delete_all` is 99% `sqlite3_step`; see c7 note above |
| b2 | 1.37 | SQLite, 1000 `limit 100` queries per run. `sqlite3VdbeExec` equal (106.7 M vs 108.6 M). Extra is row hand-off: `ReadConn::query` 43 M, `DirectRow::cell` 33 M, `sqlite3_column_value` 32 M, `SRow::str_at` 19 M, `__from_row` 15.5 M, malloc/free +25 M, memcpy 15 M; the floor spends 47 M in `parse_ts` and 41 M in `from_utf8` where loco's `parse_naive_fast` is 38 M. Wall-clock ratio is a median 1.52 with min 1.00, so the pass-to-pass drift is larger than the 1.37 instruction gap; PG b2 is 0.93 |
In every profiled cell `sqlite3_step` instruction counts are equal to the floor's: the extra is allocation, row decode and per-call render/cache work in the ORM, not SQLite work. (Whole-binary callgrind counts include start-up and seeding; only the per-run differences above are used.)

## Crate harness b5 is a different workload
Crate-harness b5 (`loco-orm-bench`, "b5 eager 100 users+posts x200", pool 10, 2275 us SQLite for loco) is not the research harness b5 (719 us SQLite for loco, pool 32). Do not compare them or mix their ratios.

## Engine floor, median of 10 with min / max
Per cell, in the loco / engine table above (column "engine us"); the same data, with max/min per cell, is in the drift section.

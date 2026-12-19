# PostgreSQL: loco-orm vs raw sqlx

Host: 4 vCPU Intel Xeon 2.30 GHz VM, 15 GB RAM, PostgreSQL 16 on localhost (same machine, so client and server share the 4 CPUs; the client is not pinned). Rust 1.98.1, release builds, commit `d7d2f1094`.
Median of 3 passes (each op itself the median of 5 runs), fresh schema before every run, pool of 32, raw sqlx with `BENCH_RAW_TUNED=1`.

```sh
export BENCH_PG_URL=postgres://<user>:<pw>@localhost/<empty db> BENCH_BACKEND=postgres BENCH_RAW_TUNED=1
# before every run: drop schema public cascade; create schema public
research/orm-eval/loco-orm   bin bench                      # b1-b5
research/orm-eval/sqlx-raw   bin bench_pg                   # b1-b5
BENCH_MODE=extra  loco-orm bench / sqlx-raw bench_extra      # c1-c12
```

Results (ns per operation):

| op | loco-orm | raw sqlx | loco / sqlx |
|---|---:|---:|---:|
| b1 find by pk | 67,704 | 147,779 | 0.46 |
| b2 list 100 | 172,977 | 317,975 | 0.54 |
| b3 insert | 221,258 | 498,192 | 0.44 |
| b4 update one column | 173,685 | 397,617 | 0.44 |
| b5 eager load 100 users + posts | 2,043,053 | 1,736,003 | 1.18 |
| c1 nested includes, 3 levels | 1,513,146 | 1,509,841 | 1.00 |
| c2 has-many-through includes | 866,272 | 1,217,620 | 0.71 |
| c3 polymorphic includes | 791,130 | 994,777 | 0.80 |
| c4 scope + join | 446,544 | 590,594 | 0.76 |
| c5 insert_all 1k | 9,130,425 | 9,052,758 | 1.01 |
| c6 update_all | 182,451 | 421,577 | 0.43 |
| c7 delete_all 100 | 4,357,087 | 4,306,133 | 1.01 |
| c8 count | 970,936 | 962,705 | 1.01 |
| c9 exists | 85,257 | 151,025 | 0.56 |
| c10 pluck 100 | 142,302 | 222,863 | 0.64 |
| c11 find by indexed column | 67,628 | 153,565 | 0.44 |
| c12 eager_load has_many under a limit | 924,388 | 487,071 | 1.90 |

Reading it:

- b1-b4, c6, c9, c11 (single-statement ops): loco-orm is 0.4-0.6 of raw sqlx.
- c1, c5, c7, c8 are a tie (1.00-1.01): the time is in the server, not the client.
- b5 is 1.18 here; a first pass-set (before a harness fix) gave 1.00 with the same statements (`users` page, then `posts WHERE user_id IN ($1..$100)`, identical to raw's). Treat it as noise around parity until a paired run says otherwise.
- c12 is 1.90 in this first table. Not a client cost: `eager_load` on a has_many under a limit runs two statements the way Rails does, first `SELECT DISTINCT posts.id .. LEFT OUTER JOIN comments ORDER BY posts.id LIMIT 20` (the join scans every comment row), then the joined load of those 20 ids. The raw contender fetches 20 posts and then their comments, with no join in the first step. The id select keeps its join to match Rails' SQL; see the c12 section below for the like-for-like numbers at `2173fce5c` (1.49 vs the 1-query contender, 1.09 vs the same two statements).

Comparison is raw sqlx with hand-written SQL; no other ORM is in this table.

## c12: the limited id select keeps its join (Rails' SQL)

An earlier change dropped `LEFT OUTER JOIN comments` from the limited `SELECT DISTINCT` id statement when no
where/order/having read the child table. It was reverted because it missed joins referenced by raw order
strings and string joins, and because Rails keeps the join in that statement. The numbers that section gave
(PostgreSQL 1.3 vs the 1-query raw contender) depended on that change and no longer apply. The numbers below are
from `2173fce5c`, which keeps the join: 5 interleaved passes, c12 alone (BENCH_OPS_ONLY, 5 runs per op, fresh
schema before each run, raw sqlx tuned), µs/op.

| backend | loco-orm | raw, 1 query (`c12`) | raw, same 2 statements (`c12b`) | loco / 1-query | loco / 2-statement |
|---|---|---|---|---|---|
| PostgreSQL | 1112 1059 1129 1148 1137 | 769 755 750 705 788 | 1037 1012 1039 1044 1149 | 1.49 | 1.09 |
| SQLite, pinned | 101 98 99 98 97 | 174 181 173 183 189 | 288 300 292 269 286 | 0.54 | 0.34 |

Ratios are of medians; per-pass loco / 2-statement on PostgreSQL: 1.07 1.05 1.09 1.10 0.99. SQLite is unchanged
by the revert (0.54 and 0.34 before and after).

The 2-statement shape is the Rails shape: `eager_load` of a has_many under a limit runs a DISTINCT id select, then
one joined select narrowed to those ids. loco-orm does that. The 1-query raw contender (`c12`) reads 20 posts and
then their comments, with no join in the first step; a second raw contender (`c12b`, in
`sqlx-raw/src/bin/bench_extra.rs`) runs the same two statements as loco-orm and groups in Rust. Against the same
two statements loco-orm is 1.09x on PostgreSQL (the cost is the second statement's 60 wide rows, posts columns repeated beside
each comment, decoded into models) and 0.34x on SQLite. The PostgreSQL gap to the 1-query contender is the
statement shape, which matches Rails, not client cost.

Paired check at `2173fce5c`, loco-orm vs the raw same-2-statements contender (`c12b`), 10 interleaved pairs
(order alternated each pair, 5 runs per op, fresh schema before every run). The machine was busier than for the
table above, so absolutes are higher (loco-orm median 1469 µs, raw 1422 µs); compare the ratios.
Per-pair loco / raw: 1.04 1.01 1.00 1.05 1.02 1.01 1.02 1.14 1.19 0.98. Median 1.02, range 0.98-1.19; loco-orm is
slower in 8 of 10 pairs, by 5% or less in 7 of them, and 14-19% in the two pairs where the raw run was fastest.
Ratio of the medians 1.03. So against the same two statements loco-orm is about 2-3% slower on PostgreSQL, inside
the 25% target; the earlier 0.96 (five passes, join dropped) and the 1.09 above (five passes) are the two ends of
the same noise.

## b5

b5 on PostgreSQL, 10 interleaved loco/raw pairs (5 runs each): ratios 1.23 0.98 0.99 0.88 1.02
0.92 1.07 1.10 1.03 1.08, median 1.02. The earlier 1.18 was noise.

b5 on PostgreSQL with the client pinned (`taskset -c 0`), 10 interleaved loco/raw pairs: ratios
0.75 0.76 0.92 0.86 0.99 1.01 0.82 0.99 0.80 0.88, median 0.87.

## Ties

c5, c7 and c8 on PostgreSQL (1.01, 1.01, 1.01 above) are ties: the work is one statement the
server executes, and both sides spend the same time waiting for it.

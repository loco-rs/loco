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
- c12 is 1.90. Not a client cost: `eager_load` on a has_many under a limit runs two statements the way Rails does, first `SELECT DISTINCT posts.id .. LEFT OUTER JOIN comments ORDER BY posts.id LIMIT 20` (the join scans every comment row), then the joined load of those 20 ids. The raw contender fetches 20 posts and then their comments, with no join in the first step. Dropping the join from the id query when nothing filters on the child would remove most of the gap; not done (query.rs `all` is being edited by another unit).

Comparison is raw sqlx with hand-written SQL; no other ORM is in this table.

## c12 after dropping the unused child join from the id select

The limited `SELECT DISTINCT` id statement no longer carries `LEFT OUTER JOIN comments` when no
where/order/having reads the child table (kept when one does). Three interleaved passes, c12 alone:

| backend | loco-orm (µs) | raw sqlx (µs) | ratio |
|---|---|---|---|
| PostgreSQL | 1367, 1267, 1411 | 1001, 1023, 1102 | 1.3 (was 1.9) |
| SQLite, pinned | 104, 99, 108 | 178, 186, 183 | 0.57 |

The remaining PostgreSQL gap is the second statement: the joined load returns 60 wide rows
(posts columns repeated beside each comment) where raw reads 20 posts and 60 comments separately.

b5 on PostgreSQL, 10 interleaved loco/raw pairs (5 runs each): ratios 1.23 0.98 0.99 0.88 1.02
0.92 1.07 1.10 1.03 1.08, median 1.02. The earlier 1.18 was noise.

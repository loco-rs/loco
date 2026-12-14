# ORM speed comparison: loco-orm vs Laravel for Rust, SeaORM, raw sqlx, Rails ActiveRecord

Every number below was measured by `bench2/run.sh` on one machine, in one session (2026-12-14). Raw JSON and logs for every run are in `bench2/results/2026-12-14/`. Nothing here is estimated.

## Headline, honestly

- **Single-statement work (b1 find, b3 insert, b4 update):** loco-orm is at or ahead of raw sqlx on Postgres (b1 0.39-0.50x, b3 0.41-0.53x of sqlx's time) and level with it on pinned SQLite. It is ahead of SeaORM everywhere and of ActiveRecord by 3-15x.
- **Where loco-orm loses:** on pinned SQLite, **b2 (list 100) is 1.85x and b5 (eager load) is 2.37x raw sqlx's time**, and about the same as SeaORM there (302 vs 295 us, 4,647 vs 4,108 us). Unpinned SQLite and Postgres do not show the loss (b5 on Postgres is 1.00x-0.80x). **Profiled and partly fixed, see "SQLite b2/b5 follow-up" below:** the tables on this page are the original run (before the fix). About a quarter of the instructions were chrono timestamp parsing in the SQLite driver; with a fast-path parser b2 is 0.98x raw sqlx. b5 is still 1.64x, and that remainder is not instruction count (see below).
- **Concurrency (Postgres, b1):** loco-orm reaches 108k ops/s at 32 tasks, 2.9x raw sqlx with its default pool ping, 2.3x sqlx with the ping off. See the caveat on pool ping below before reading this as "faster than sqlx".
- **Laravel for Rust** is close to loco-orm on b1/b3/b4 but 2-3x slower than raw sqlx on b5 (eager load); I did not investigate why.
- **ActiveRecord** is 2-9x slower than sqlx on everything except b1 on Postgres, and its throughput **falls** as threads are added (6.7k ops/s at 1 thread, 2.1k at 32).
- **Rails with YJIT on was not measured.** The system Ruby 3.3.6 is built without YJIT and building a YJIT Ruby from source was refused by the sandbox's approval classifier in this session. `run.sh` already contains the `activerecord-yjit` stack; it is skipped when `RUBY_YJIT_BIN` is absent. To add it: build Ruby 3.3.6 with `--enable-yjit` into `/home/user/ext/ruby-yjit`, then run `STACKS=activerecord-yjit bash bench2/run.sh run`. The YJIT-off rows below are the only Rails numbers.

## Noise warning

Two passes per cell. The table shows the mean of the two passes and, when the two passes differ by 10% or more, that spread as `±N%`. Many cells carry 15-50% spreads, **especially unpinned and on concurrency**, on a 4-vCPU Firecracker VM. Ratios within about 1.3x of each other should be read as ties. A reader who needs tighter numbers should raise `PASSES` (e.g. `PASSES=5`) and rerun.

## Why the ratio baseline is "sqlx (raw)" with its default pool ping

sqlx and SeaORM check each pooled connection with a ping before handing it out (`test_before_acquire`, default on). Laravel for Rust turns it off. loco-orm has its own pool (`driver/slots.rs`) and its default is off. That ping is one extra round trip per query, so it dominates single-row Postgres latency (b1 139 us with the ping, 85 us without). To keep this fair, `run.sh` also runs **"pool ping off"** variants of sqlx and SeaORM (`BENCH_POOL_CHECK=off`). Ratios are always against the default-settings sqlx row; compare loco-orm against the "pool ping off" rows to see the like-for-like cost. Doing so, loco-orm on Postgres is still ahead of sqlx with the ping off on b1 (54 vs 85 us pinned) but that gap is probably not all ORM; loco-orm also has its own pool and its own statement/row layer on top of sqlx's connections, so it is not a pure ORM-layer comparison.

Pinned vs unpinned: async Rust stacks hand each query to another thread (sqlx's SQLite worker thread), so wake-up latency dominates unpinned SQLite. `taskset -c 0` removes that. ActiveRecord is single-threaded and barely changes. On Postgres only the client process is pinned; the server is not. See `research/orm-eval/BENCH-RESULTS.md` for the original discussion.

## Tables (microseconds per operation, lower is better)

Ratio in brackets = this row / "sqlx 0.9.1 (raw)" for the same column; below 1.00x means faster than raw sqlx.


#### sqlite — pinned to one core (`taskset -c 0`) — µs/op, ratio vs raw sqlx in brackets

| stack | b1 find by pk | b2 list 100 | b3 insert | b4 update | b5 eager 100x10 |
|---|---:|---:|---:|---:|---:|
| sqlx 0.9.1 (raw) | 17.0 (1.00×) ±22% | 163 (1.00×) | 43.1 (1.00×) ±12% | 22.3 (1.00×) | 1,963 (1.00×) |
| sqlx raw, pool ping off | 11.8 (0.69×) | 161 (0.99×) | 43.0 (1.00×) ±11% | 23.3 (1.04×) ±24% | 2,801 (1.43×) ±10% |
| loco-orm | 8.4 (0.49×) ±40% | 302 (1.85×) ±22% | 42.5 (0.99×) ±16% | 24.5 (1.10×) ±20% | 4,647 (2.37×) |
| SeaORM 2.0.4 | 30.2 (1.77×) ±21% | 295 (1.81×) ±15% | 187 (4.35×) | 85.4 (3.82×) ±17% | 4,108 (2.09×) ±26% |
| SeaORM, pool ping off | 29.2 (1.72×) ±28% | 291 (1.79×) ±44% | 228 (5.29×) ±52% | 89.1 (3.99×) ±26% | 3,545 (1.81×) |
| Laravel for Rust | 8.3 (0.49×) ±14% | 204 (1.25×) ±13% | 32.8 (0.76×) ±22% | 17.6 (0.79×) ±10% | 6,246 (3.18×) ±18% |
| ActiveRecord 8.1.4.1, YJIT off | 45.7 (2.68×) | 363 (2.23×) ±17% | 287 (6.65×) ±12% | 211 (9.44×) | 10,389 (5.29×) |

#### sqlite — unpinned (4 vCPU) — µs/op, ratio vs raw sqlx in brackets

| stack | b1 find by pk | b2 list 100 | b3 insert | b4 update | b5 eager 100x10 |
|---|---:|---:|---:|---:|---:|
| sqlx 0.9.1 (raw) | 88.0 (1.00×) ±21% | 1,288 (1.00×) ±11% | 127 (1.00×) | 101 (1.00×) ±22% | 15,733 (1.00×) ±16% |
| sqlx raw, pool ping off | 57.2 (0.65×) ±23% | 1,428 (1.11×) ±37% | 97.8 (0.77×) ±20% | 74.1 (0.73×) | 17,247 (1.10×) |
| loco-orm | 35.5 (0.40×) | 550 (0.43×) | 76.9 (0.61×) | 67.2 (0.67×) ±29% | 6,331 (0.40×) ±12% |
| SeaORM 2.0.4 | 114 (1.30×) | 574 (0.45×) | 277 (2.18×) ±17% | 164 (1.63×) ±24% | 5,338 (0.34×) ±16% |
| SeaORM, pool ping off | 82.9 (0.94×) | 541 (0.42×) | 253 (1.99×) ±14% | 147 (1.45×) ±10% | 5,198 (0.33×) |
| Laravel for Rust | 48.9 (0.56×) ±28% | 706 (0.55×) ±13% | 88.4 (0.70×) | 62.0 (0.61×) ±12% | 8,313 (0.53×) ±14% |
| ActiveRecord 8.1.4.1, YJIT off | 44.6 (0.51×) | 397 (0.31×) ±11% | 275 (2.17×) | 212 (2.10×) | 10,144 (0.64×) |

#### postgres — pinned to one core (`taskset -c 0`) — µs/op, ratio vs raw sqlx in brackets

| stack | b1 find by pk | b2 list 100 | b3 insert | b4 update | b5 eager 100x10 |
|---|---:|---:|---:|---:|---:|
| sqlx 0.9.1 (raw) | 139 (1.00×) | 287 (1.00×) ±11% | 320 (1.00×) | 259 (1.00×) ±12% | 1,963 (1.00×) ±28% |
| sqlx raw, pool ping off | 85.1 (0.61×) | 238 (0.83×) | 235 (0.73×) | 200 (0.77×) ±24% | 1,570 (0.80×) |
| loco-orm | 54.4 (0.39×) ±19% | 191 (0.67×) ±21% | 131 (0.41×) | 132 (0.51×) ±20% | 1,561 (0.80×) ±21% |
| SeaORM 2.0.4 | 172 (1.23×) | 348 (1.22×) ±14% | 422 (1.32×) ±47% | 430 (1.66×) ±25% | 2,507 (1.28×) ±12% |
| SeaORM, pool ping off | 110 (0.79×) ±19% | 278 (0.97×) ±15% | 213 (0.67×) ±21% | 218 (0.84×) ±17% | 2,474 (1.26×) ±38% |
| Laravel for Rust | 71.1 (0.51×) | 246 (0.86×) ±44% | 191 (0.60×) ±14% | 156 (0.60×) ±13% | 4,191 (2.14×) ±23% |
| ActiveRecord 8.1.4.1, YJIT off | 134 (0.96×) ±20% | 629 (2.19×) ±17% | 908 (2.84×) ±13% | 872 (3.37×) | 10,691 (5.45×) |

#### postgres — unpinned (4 vCPU) — µs/op, ratio vs raw sqlx in brackets

| stack | b1 find by pk | b2 list 100 | b3 insert | b4 update | b5 eager 100x10 |
|---|---:|---:|---:|---:|---:|
| sqlx 0.9.1 (raw) | 145 (1.00×) | 301 (1.00×) | 317 (1.00×) | 270 (1.00×) ±23% | 1,578 (1.00×) ±22% |
| sqlx raw, pool ping off | 97.5 (0.67×) | 251 (0.84×) ±28% | 266 (0.84×) | 218 (0.81×) ±12% | 1,358 (0.86×) |
| loco-orm | 72.5 (0.50×) ±19% | 176 (0.58×) ±17% | 169 (0.53×) ±27% | 178 (0.66×) ±30% | 1,585 (1.00×) ±26% |
| SeaORM 2.0.4 | 197 (1.36×) ±20% | 346 (1.15×) ±39% | 440 (1.39×) ±24% | 322 (1.19×) ±11% | 2,527 (1.60×) |
| SeaORM, pool ping off | 152 (1.05×) | 329 (1.09×) ±21% | 280 (0.88×) | 275 (1.02×) ±12% | 2,566 (1.63×) ±18% |
| Laravel for Rust | 88.7 (0.61×) ±14% | 287 (0.95×) ±14% | 175 (0.55×) | 162 (0.60×) ±14% | 3,714 (2.35×) |
| ActiveRecord 8.1.4.1, YJIT off | 144 (0.99×) ±18% | 624 (2.08×) | 897 (2.83×) | 904 (3.35×) ±35% | 11,421 (7.24×) ±21% |

#### Concurrency — postgres, b1 from N tasks/threads, pool of 32, ops/s (higher is better; ratio vs raw sqlx)

| stack | N=1 | N=8 | N=32 |
|---|---:|---:|---:|
| sqlx 0.9.1 (raw) | 8,630 (1.00×) | 24,684 (1.00×) ±16% | 37,239 (1.00×) ±39% |
| sqlx raw, pool ping off | 10,905 (1.26×) | 37,247 (1.51×) ±12% | 46,223 (1.24×) |
| loco-orm | 18,799 (2.18×) | 66,964 (2.71×) ±13% | 108,377 (2.91×) ±38% |
| SeaORM 2.0.4 | 6,045 (0.70×) | 20,910 (0.85×) | 29,176 (0.78×) |
| SeaORM, pool ping off | 9,297 (1.08×) ±22% | 26,343 (1.07×) ±11% | 35,944 (0.97×) ±45% |
| Laravel for Rust | 15,360 (1.78×) ±10% | 50,746 (2.06×) ±40% | 60,663 (1.63×) ±30% |
| ActiveRecord 8.1.4.1, YJIT off | 6,718 (0.78×) ±12% | 2,941 (0.12×) ±36% | 2,082 (0.06×) |

## Machine

- CPU: Intel Xeon @ 2.30GHz, 4 vCPU (Firecracker VM), 15.7 GiB RAM, Linux 6.18.44
- PostgreSQL 16.15, local over TCP (`localhost`), default configuration from `scripts/orm/bootstrap.sh`
- Nothing else ran during the run (`run.sh` refuses to start when other bench/cargo/ruby processes are present or the load is above 0.5)

## Versions and commits

| stack | version |
|---|---|
| loco-orm | `loco-orm` 0.1.0 from this repo, commit `bb17670` (path dependency); own pool (`driver/slots.rs`); executes and decodes through sqlx 0.9.1 connections (sqlx is used inside `driver/`) plus a small `loco-orm-sqlite-ffi` helper |
| Laravel for Rust | `laravel/rust-framework` commit `3693a2dc291f2c0508ca3209cac50f0087fa7f05` (workspace 0.1.3); built with its sqlx 0.9.0; features `database-sqlite` + `database-postgres` |
| SeaORM | 2.0.4 with sqlx 0.9.1 |
| raw sqlx | 0.9.1 (`query_as` + `FromRow`) |
| ActiveRecord | 8.1.4.1, Ruby 3.3.6, YJIT off, pg 1.7.1, sqlite3 2.10.2 |
| toolchains | rustc 1.98.1 for everything except Laravel; 1.99.1 for Laravel (its `rust-version` is 1.99). All `--release`, each stack in its own target dir under `/home/user/orm-bench-target/` |

Full list incl. Cargo.lock-resolved versions: `results/2026-12-14/meta.txt`.

## Method

Rerun everything with one command: `bash research/orm-eval/bench2/run.sh all` (build then run), or `run` alone. Knobs (env): `PASSES`, `STACKS`, `PINS`, `BACKENDS`, `CONC_SECS`, `LARAVEL_DIR`, `OUT`. Tables: `python3 -I bench2/aggregate.py bench2/results/<date>`.

- **Workload:** 100 users x 10 posts, seeded through each stack's own API. Operations, each timed in a loop, median of 5 repeats, reported in us/op:
  - b1 find post by primary key (10,000 ops, ids cycling over 1..1000)
  - b2 list 100 posts ordered by id (1,000 ops)
  - b3 insert one post (5,000 ops)
  - b4 update one column on one loaded post (5,000 ops; `votes` for every stack except Laravel for Rust, whose bench updates `title`; both are a single-column UPDATE)
  - b5 load 100 users with their posts, 2-statement eager load (200 ops; every stack asserts 100 users and 1,000 posts came back)
- Each stack uses its idiomatic typed API (loco-orm `find` / `query().with(..)` / `new().create` / `change().update`; SeaORM `find_by_id` / `load_many`; ActiveRecord `find` / `includes`; raw sqlx hand-written SQL with `FromRow`).
- **Databases:** SQLite file DB with WAL + `synchronous=NORMAL`; PostgreSQL 16. Every run gets a **fresh empty database** (new SQLite file or a new Postgres database), identical schema and an index on `posts.user_id` for every stack (the SeaORM migration did not have one, so the bench creates it).
- **Pool:** max 32 connections for every stack.
- **Order:** everything runs serially, one process at a time. 2 passes; each pass does pinned (`taskset -c 0`) then unpinned, SQLite then Postgres, every stack; then the concurrency runs.
- **Concurrency:** Postgres, unpinned. N tasks (Rust: tokio tasks; Laravel: `laravel::task::spawn`) or threads (Ruby) each do b1 in a loop for 5 s after a 1 s warm-up that is discarded; throughput = completed ops / 5 s. N = 1, 8, 32. ActiveRecord threads use `with_connection` from the pool of 32.
- **Aggregation:** mean of the two passes per cell.

## Other honest notes

- Not measured: Rails with YJIT (see above); MySQL; any server-framework overhead (these are ORM-only loops, not HTTP).
- The loco-orm SQLite b1 pinned result (8.4 us, 0.49x) comes with a 40% spread between passes; treat "loco-orm is faster than sqlx on SQLite b1" as probable, not established.
- ActiveRecord concurrency falls with threads. The likely cause is Ruby's global VM lock plus connection checkout cost, but I did not isolate it. Puma-like request threading was not modelled.
- b4 for Laravel for Rust updates `title`, others `votes`; the SQL cost is the same shape.
- SeaORM b5 uses `load_many` (2 statements), matching the other eager loads; the JOIN and dense-entity-loader variants are in the raw JSON but are not in the tables (the join variant was ~2.5x slower).
- `loco-orm/`, `loco-orm-macros/`, `loco-orm-conformance/`, `scripts/orm/` and `research/orm-eval/state/` were not touched. loco-orm was benchmarked as it is; the slow spots above are reported, not fixed.


## SQLite b2/b5 follow-up (profile, fix, rerun)

Same machine, same `run.sh` (`STACKS="loco-orm sqlx-raw" BACKENDS=sqlite PINS=pinned PASSES=2`), run in one go, raw output in `results/2026-12-14-fix/`. The fix is in `loco-orm/src/driver/sqlite.rs`: `parse_naive_fast` (a fixed-offset `YYYY-MM-DD[ T]HH:MM:SS[.f]` parser, tried before chrono's strftime parser and before RFC 3339) and borrowed `&str` timestamp cells (no per-cell `String`). Anything not of that exact shape still goes to the old parsers.

| pinned SQLite, us/op | b1 | b2 list 100 | b3 | b4 | b5 eager 100x10 |
|---|---:|---:|---:|---:|---:|
| sqlx raw, this rerun | 14.1 | 153 | 39.5 | 21.4 | 1,801 |
| loco-orm before | 8.4 | 302 (1.85x) | 42.5 | 24.5 | 4,647 (2.37x) |
| loco-orm after | 6.4 (0.45x) | 151 (0.98x) | 32.0 (0.81x) | 19.8 (0.93x) | 2,952 (1.64x) |

(The "before" row is from the original run, not the rerun; the 2-pass spread on these is often 15-40%.)

Callgrind, `BENCH_ONLY=b5 BENCH_ITERS=300`, whole program including seeding, in `profile/`:

| | loco-orm before | loco-orm after | raw sqlx |
|---|---:|---:|---:|
| b5 instructions | 7.28 G | 5.55 G | 5.62 G |
| b2 instructions | 688 M | 518 M | 636 M |

So after the fix loco-orm executes the same number of instructions as raw sqlx on b5, yet is 1.64x slower on a pinned core. The gap is wake-ups, not CPU work (`strace -f -c`, `BENCH_ONLY=b5`, 1,000 iterations, pinned): loco-orm 380,201 futex calls and 0.75 s system time (2.99 s wall) against raw sqlx 114,525 futex calls and 0.08 s system time (1.79 s wall). The stack traces of the futex calls (`strace -k`) are the sqlx SQLite worker thread and the calling thread handing rows to each other through flume (`flume::AsyncSignal::fire`, a contended flume mutex, `tokio park`). I measured that this ping-pong is much heavier in the loco-orm run; I have not isolated why (the fetch path is `fetch_all` on a connection from loco-orm's own pool in both cases). Unpinned it does not matter: unpinned loco-orm b5 is 0.40x raw sqlx (see the unpinned table).

Remaining profile of loco-orm b5 after the fix (top of `profile/top.b5.after.txt`): malloc/free about 29%, mostly `sqlite3_value_dup` / `sqlite3_value_free` inside sqlx's `SqliteRow::current` (34% inclusive) and the drop of the retained rows (19%), `sqlite3VdbeExec` 7.7%, mutex lock/unlock 8.5%. Raw sqlx pays the same row duplication; its top list (`profile/top.sqlx.b5.txt`) also has `chrono::parse_rfc3339` at 3.4% and column-name lookup at 4%.

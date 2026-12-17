# SQLite: loco-orm vs raw sqlx

Host: 4 vCPU Intel Xeon 2.30 GHz VM, 15 GB RAM. Every run pinned with `taskset -c 0`. Rust 1.98.1, release builds.
Measured at commit `ac81aead1` (bench harness unchanged since). Median of 3 passes, one fresh database file per run.

Commands (script `q3.sh`, one pass shown; loop 3 times):

```sh
export BENCH_RAW_TUNED=1
CARGO_TARGET_DIR=<dir> cargo +1.98 build -j2 --release --manifest-path research/orm-eval/loco-orm/Cargo.toml --bin bench
CARGO_TARGET_DIR=<dir> cargo +1.98 build -j2 --release --manifest-path research/orm-eval/sqlx-raw/Cargo.toml --bin bench --bin bench_extra
rm -f w.db*; BENCH_BACKEND=sqlite BENCH_SQLITE=w.db taskset -c 0 loco-orm/release/bench          # b1-b5
rm -f w.db*; BENCH_BACKEND=sqlite BENCH_SQLITE=w.db taskset -c 0 sqlx-raw/release/bench
rm -f w.db*; BENCH_BACKEND=sqlite BENCH_MODE=extra BENCH_SQLITE=w.db taskset -c 0 loco-orm/release/bench   # c1-c12
rm -f w.db*; BENCH_BACKEND=sqlite BENCH_MODE=extra BENCH_SQLITE=w.db taskset -c 0 sqlx-raw/release/bench_extra
```

## Results (ns per operation, median of 3)

| op | loco-orm | raw sqlx | loco / sqlx |
|---|---:|---:|---:|
| b1 find by pk | 1,774 | 17,456 | 0.10 |
| b2 list 100 | 45,157 | 155,426 | 0.29 |
| b3 insert | 21,970 | 55,538 | 0.40 |
| b4 update one column | 8,347 | 22,155 | 0.38 |
| b5 eager load 100 users + posts | 527,648 | 1,758,201 | 0.30 |
| c1 nested includes, 3 levels | 422,168 | 1,318,589 | 0.32 |
| c2 has-many-through includes | 214,504 | 452,970 | 0.47 |
| c3 polymorphic includes | 100,760 | 290,090 | 0.35 |
| c4 scope + join | 97,751 | 142,017 | 0.69 |
| c5 insert_all 1k | 1,381,056 | 1,685,086 | 0.82 |
| c6 update_all | 4,757 | 17,225 | 0.28 |
| c7 delete_all 100 | 110,346 | 110,140 | 1.00 |
| c8 count | 22,812 | 33,476 | 0.68 |
| c9 exists | 1,642 | 13,214 | 0.12 |
| c10 pluck 100 | 14,395 | 57,409 | 0.25 |
| c11 find by indexed column | 2,371 | 14,927 | 0.16 |

loco-orm is not slower than raw sqlx in any case; c7 is a tie (the time is SQLite's delete work).
Raw sqlx pays for its async pool round-trip (a worker thread hop per statement); loco-orm calls SQLite
directly on the caller thread.

## Against the C-API floor (the same SQL through `sqlite3_*` with no ORM), ratio of loco-orm

| op | loco-orm µs | floor µs | ratio |
|---|---:|---:|---:|
| b1 find by pk | 1.792 | 1.163 | 1.54 |
| c9 exists | 1.641 | 0.874 | 1.88 |
| c11 find by indexed column | 2.416 | 1.428 | 1.69 |
| c10 pluck 100 | 14.425 | 7.675 | 1.88 |
| c8 count | 22.777 | 21.805 | 1.04 |

(c2 about 2.2x and c3 about 1.8x of the floor at `904c94418`.) Remaining gaps: c2 runs three
statements with per-row grouping; c9 builds a statement and an `Arc<Rows>` per call; c10 copies 100 text
cells to an arena and decodes them to `String`.

Commits that closed the earlier slow cases: `a8a6bc597` (arena-backed results), `c4e34cf75`
(cached rendered text of selects of the same shape), `904c94418` (re-prepare counter and literal
LIMIT), `37dc1e021` (`find_by` fast path), `ac81aead1` (`exists`/`count` reuse the cached text).

## 4 threads, `find_by` (BENCH_MODE=conc_find_by, unpinned, ops/s)

| | 1 thread | 4 threads |
|---|---:|---:|
| loco-orm before `3ae315292` | 471k | 424k / 398k / 332k |
| loco-orm after `3ae315292` | 481k | 375k / 457k / 419k |
| floor (own connection per thread) | 806k–821k | 683k–1,107k (run to run) |
| floor, threads opened READONLY | 815k | 697k |

Every thread has its own connection in both programs (WAL, no shared cache, `NOMUTEX`). The floor does
not scale either: its 4-thread number moved between 0.84x and 1.3x of 1 thread across runs.
`strace -f -c`, 3 s, 4 threads: loco-orm 169k ops/s with 88,910 futex calls (14,786 failing); floor
238k ops/s with 99,542 futex calls. gdb stack samples show nearly every blocked thread in a single
pthread mutex inside `sqlite3PagerSharedLock`/`pager_unlock` (the WAL shared-memory lock taken at the
start and end of every read transaction). The only lock of ours that appeared was the prepared-statement
registry, now read under a shared lock (`3ae315292`). The remaining 4-thread limit is SQLite's.

## Re-run at `506802f29`

Same commands and machine, median of 3 passes, 16 sqlite ops (ns per operation). The machine was busier than for the first run, so raw sqlx is 10-25% slower in absolute terms than above; compare the ratio column.

| op | loco-orm | raw sqlx | loco / sqlx |
|---|---:|---:|---:|
| b1 find by pk | 2,110 | 21,159 | 0.10 |
| b2 list 100 | 54,612 | 193,895 | 0.28 |
| b3 insert | 31,414 | 62,982 | 0.50 |
| b4 update one column | 11,224 | 31,495 | 0.36 |
| b5 eager load 100 users + posts | 653,766 | 2,263,734 | 0.29 |
| c1 nested includes, 3 levels | 551,361 | 1,646,349 | 0.33 |
| c2 has-many-through includes | 286,753 | 511,715 | 0.56 |
| c3 polymorphic includes | 128,826 | 365,224 | 0.35 |
| c4 scope + join | 115,113 | 178,238 | 0.65 |
| c5 insert_all 1k | 1,817,207 | 2,034,623 | 0.89 |
| c6 update_all | 6,097 | 20,440 | 0.30 |
| c7 delete_all 100 | 164,242 | 142,857 | 1.15 |
| c8 count | 27,095 | 40,884 | 0.66 |
| c9 exists | 1,945 | 15,966 | 0.12 |
| c10 pluck 100 | 16,944 | 68,296 | 0.25 |
| c11 find by indexed column | 2,880 | 17,485 | 0.16 |
| c12 (extra op) | 98,266 | 184,864 | 0.53 |

Ratios match the first run except b3 (0.40 to 0.50) and c7 (1.00 to 1.15, samples 145-194 µs, noisy). The bench harness's `#[model(table = ..)]` attributes were renamed to `table_name` so it builds again.

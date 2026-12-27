# Clean bench rerun (2026-12-02), lead-run, serial, no other jobs

Setup: each crate built into its own target dir (`target-<orm>/release/bench`), run serially by
`run_all.sh` (raw JSON in `rerun/`), SQLite file DB, WAL + synchronous=NORMAL, 100 users x 10 posts,
median of 5, µs/op. b3 rows are now deleted before b4/b5 in every ORM (Toasty and Sea-ORM previously
loaded ~26,000 posts in b5). Diesel dropped by the maintainer. Postgres not run (maintainer).

## Finding 1: on an idle multi-core VM, cross-thread wakeups dominate async-Rust latency
Every async Rust stack hands each query to another thread (sqlx's SQLite worker thread; Toasty's
connection task). Unpinned on an idle 4-vCPU Firecracker VM, the wakeup costs tens of µs per op.
Pinned to one core (`taskset -c 0`) the same binaries run 3-9x faster. CPU steal was negligible
(/proc/stat). ActiveRecord is single-threaded and does not change (pinned it got slower, Ruby GC
threads). The earlier agent numbers were "fast" because a loaded machine kept cores awake.
=> Use PINNED numbers to compare ORM overhead; UNPINNED shows what a lightly-loaded server sees.

## Unpinned, two passes (pass1 / pass2)
| | b1 find | b2 list100 | b3 insert | b4 update | b5 eager |
|---|---|---|---|---|---|
| Laravel for Rust | 50.5 / 51.5 | 838 / 800 | 116 / 116 | 73 / 70 | 9,507 / 9,821 |
| sqlx raw, default pool | 91.8 / 91.9 | 1,334 / 1,475 | 141 / 143 | 113 / 120 | 17,843 / 18,778 |
| sqlx raw, test_before_acquire off | 54.7 / 52.1 | 1,314 / 1,404 | 101 / 107 | 74 / 73 | 18,937 / 18,370 |
| Toasty | 89.9 / 92.7 | 474 / 466 | 152 / 149 | 94 / 94 | 4,489 / 4,317 |
| Sea-ORM 2.0.4, default | 183.5 / 184.7 | 772 / 744 | 185 / 182 | 171 / 175 | 7,058 / 7,138 (load_many) |
| Sea-ORM, test_before_acquire off | 144.6 / 160.2 | 704 / 809 | 151 / 154 | 141 / 150 | 6,706 / 7,401 |
| ActiveRecord 8.1 (Ruby, YJIT off) | 59.7 / 56.3 | 464 / 624 | 433 / 469 | 306 / 384 | 13,761 / 15,727 |

## Pinned to one core, two passes (pass1 / pass2)
| | b1 find | b2 list100 | b3 insert | b4 update | b5 eager |
|---|---|---|---|---|---|
| Laravel for Rust | 10.3 / 16.2 | 367 / 273 | 68 / 76 | 34 / 34 | 6,997 / 7,371 |
| sqlx raw, default pool | 26.4 / 26.0 | 220 / 333 | 61 / 95 | 45 / 38 | 2,961 / 2,998 |
| sqlx raw, check off | 17.4 / 19.6 | 254 / 284 | 74 / 64 | 40 / 43 | 2,713 / 3,704 |
| Toasty | 19.8 / 20.6 | 370 / 324 | 90 / 85 | 41 / 37 | 4,806 / 4,390 |
| Sea-ORM, default | 40.8 / 37.3 | 353 / 363 | 43 / 43 | 44 / 37 | 4,557 / 4,985 |
| Sea-ORM, check off | — / 41.6 | — / 451 | — / 50 | — / 34 | — / 5,115 |

Sea-ORM b5 variants (pinned p2): dense loader 4,885; find_with_related (join) 7,946.

## Reading
- Pool ping (`test_before_acquire`, sqlx default true; Sea-ORM default true at
  `sea-orm-2.0.4/src/database/mod.rs:279`; Laravel sets false at
  `ext/rust-framework/crates/database/src/db/pools.rs:637`; Loco never sets it): ~-40 µs per op
  unpinned for sqlx b1 (92 -> 53), ~-30 for Sea-ORM; small when pinned. Real but secondary.
- Pinned, Sea-ORM's own overhead over raw sqlx on b1 is ~+11-20 µs (37-41 vs 17-26); Laravel and
  Toasty are at or below raw sqlx on b1. b2-b4 are within noise of each other across all Rust stacks.
- b5: raw sqlx (FromRow by name, grouping in Rust) is fastest pinned; Laravel's eager load is the
  slowest Rust stack (7.0-7.4 ms) and Sea-ORM/Toasty sit between.
- All async-Rust-on-SQLite stacks share the cross-thread hop; a Loco-owned layer on sqlx inherits it.
  Only a sync driver (Diesel 3.65 µs b1 earlier, now excluded) avoids it.

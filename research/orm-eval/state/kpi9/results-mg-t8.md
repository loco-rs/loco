# KPI 9 trial 8 (MG): self-contained tasks, guide-only fresh Sonnet solver

Harness change: each task is its own cargo test target (`tests/newcomer8_NN/main.rs`), no shared
common.rs, scored per task. Solver read only `loco-orm/docs/guide/*.md`. Tasks are MG's own (not CB/CW's).

| # | Task | Result |
|---|------|--------|
| 01 | optimistic locking conflict | first-try pass |
| 02 | soft delete, only_deleted, restore, force delete | first-try pass |
| 03 | pagination, 25 rows / page 10 | first-try pass |
| 04 | bulk update/delete counts | first-try pass |
| 05 | upsert on unique key | first-try pass |
| 06 | subquery / EXISTS / no children | first-try pass |
| 07 | join, two selected columns | first-try pass |
| 08 | validation formats, range, custom message | first-try pass |
| 09 | migrations up/down | first-try pass |
| 10 | savepoint inside transaction | first-try pass |
| 11 | JSON attribute round trip | first-try pass |
| 12 | raw SQL with binds | first-try pass |

First-try: 12/12 (100%). Failure classes: none. Caveat: 07 and 12 have one assertion each (a thin
check); the scratch crates are not committed.

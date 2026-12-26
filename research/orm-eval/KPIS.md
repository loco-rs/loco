# Loco ORM: goals and KPIs

Status: approved 2026-12-02; amended 2026-12-02 by the owner to drop MySQL (D31). Companion to `PLAN.md`.

**Goal.** Loco gets its own typed ORM and migrations: sea-query renders the SQL, sqlx drives it, and Sea-ORM is gone. Its maturity is modelled and measured, not claimed.

Every number is computed by a script from test output. Terms used below:
- **verify:** the check that ends each work cycle;
- **gate:** the check that ends a phase;
- **round:** one fixed-size pass of the maturity workstream.

## Correctness against Rails

| # | KPI | How it is measured | Target | Checked |
|---|---|---|---|---|
| 1 | SQL matches Arel | Rails' Arel tests are run and their SQL recorded for SQLite and Postgres. Loco's SQL must be identical, or proven equivalent by running both. | 100% triaged; 100% of applicable tests pass on both databases; ≤10% need raw SQL | every verify; G2 |
| 2 | Behaviour matches ActiveRecord | Rails' own tests (6,806 in scope) are run and every asserted value is recorded. Rust ports are compared against the recordings. | 100% triaged; ≥98% of applicable tests pass on SQLite and Postgres | every verify; final |
| 3 | "Not applicable" is honest | A fixed list of reasons, plus an independent re-check of a random 10% | ≤5% disagreement | each area gate |
| 4 | No hollow tests | Expected values are deliberately corrupted; every test must then fail | 0 still passing | every verify |

## Typing, features and usability

| # | KPI | How it is measured | Target | Checked |
|---|---|---|---|---|
| 5 | Mistakes are compile errors | ≥40 cases that must fail to compile. The first error line must name the column and the type. | 100% rejected; 0 silent wrong results; 0 panics | every verify |
| 6 | No Ruby idioms or runtime typing | Scan of the public API and source for: `dyn Any`, column names as strings, an ambient connection (except the D3824 scope and weak default), lazy loading, leaked sea-query or sqlx types, `unwrap` | 0 hits | every verify |
| 7 | Features and guide | The 33-feature list, each with tests. The guide is mapped section by section to the Rails guides, and every guide example runs. | 33/33 features; 100% of sections; 100% of examples | final |
| 8 | Tests catch bugs | A sample of deliberate bugs is injected into the ORM and the whole suite is run, including the maturity tests | ≥80% caught at each gate; ≥90% at the end | each gate; final |
| 9 | A newcomer can use it | A fresh agent with only the guide solves 20 tasks it has never seen | ≥70% compile first try; ≥90% pass after one repair | final |
| 10 | Stable and ratcheted | 3 identical full runs. Pass counts never drop. No public API change without a logged decision. | all hold | each gate |
| 11 | End state | The dependency trees of Loco and of a newly generated app, plus Loco's own test suite | no Sea-ORM crates; no `migration` crate; green on SQLite and Postgres | G4; final |

## Maturity

| # | KPI | How it is measured | Target | Checked |
|---|---|---|---|---|
| 12 | Maturity space covered | A file lists the whole space: feature × database × data shape × execution context × failure mode × kind of app. Each run reports which cells it actually executed. | 100% of applicable single cells and applicable pairs executed and passing; every excluded cell has a reason from a fixed list | every round; final |
| 13 | Test apps agree with ActiveRecord | 10 synthetic apps, plus 2 apps held back and never seen during development. Each workload step runs in Loco and in ActiveRecord on the same data, and both the returned values and the final database contents are compared. | 12/12 apps; 0 unexplained differences | every round; final |
| 14 | Random queries agree | Generated queries are checked three ways: against ActiveRecord, across the two databases, and against logical rules the database itself must satisfy | 0 unexplained mismatches in the last 3 rounds | every round |
| 15 | Faults and concurrency are handled | Scripted failures: dropped connections, deadlocks, serialization failures, timeouts, an exhausted connection pool, cancelled operations, concurrent writers | 100% of scenarios: no panic, no hang, no wrong data, a typed error, and the pool recovers | every round |
| 16 | Maturity curve | New distinct bugs found per round, logged with cause and fix | Stop when 3 rounds in a row find 0 serious bugs and at most 1 minor one, each round includes new material, and the estimated number of bugs still hidden is below 1 | every round |

## Performance

| # | KPI | How it is measured | Target | Checked |
|---|---|---|---|---|
| 17 | Speed against raw sqlx | `loco-orm-bench` (D136) runs five operations on loco-orm, raw sqlx, Sea-ORM and Diesel: find by key x10,000, list 100 ordered x1,000, insert one x5,000, update one column x5,000, eager load 100 users with 1,000 posts x200. Fresh seeded database per contender (SQLite always, Postgres when `ORM_PG_URL` is set), release build, median of 5 runs, microseconds per op. `loco-orm-bench/compile_time.py` adds the clean build time of a crate with 30 `#[model]` structs and relations. The KPI is loco-orm's time divided by raw sqlx's, per operation. | none yet: measured and ratcheted by eye; a target is set once there are two measurements | every verify (`bench.json` in the verify dir) |

**One request beyond the KPIs.** At G1 you get a one-page "API card" with at most three either/or style choices. Nothing waits on your answer.

**Honest limit.** A flat curve shows the tests have stopped finding bugs, not that none remain. Three things guard against that:
- every round must add new random data and one app written by an agent that has seen nothing of the project;
- KPI 8 shows the tests catch bugs that were planted on purpose;
- the held-back apps measure how well the result generalises.

Workloads nobody thought to list stay uncovered, so the file that defines the space also says what it leaves out.

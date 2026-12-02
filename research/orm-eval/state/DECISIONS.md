# ORM decision log

Numbered decisions with rationale. Seeded from PLAN.md §0 and §0A; every API change, n/a-reason change, intentional divergence and guard change is added here.

| # | Decision | Reason |
|---|---|---|
| D1 | The ORM is three new workspace crates, not a module of `loco-rs`. | Verify cycles stay cheap: measured cold test build plus lib tests of `loco-rs` is 325 s and cold clippy 105 s (`S/baseline/REPORT.md`). It also prevents the coupling that made Laravel-Rust's database crate inextricable (`E/laravel/REPORT.md` §5). |
| D2 | No Sea-ORM coexistence. `loco-rs` is untouched until wave W6, then switches in one wave. | Backwards compatibility is not required. |
| D3 | Expected values come from the real Rails suite, run under a recording plugin, and Rust tests look them up by key. Agents never write an expected value. | This is the trust core (§5). |
| D4 | Rails oracle is pinned to tag `v8.1.4.1`, matching the gem already run in the evaluation (`E/activerecord/Gemfile`). The denominators 754 and 6,505 were counted on the 8.2.0.alpha clone (`E/activerecord/REPORT.md:3`), so they are recounted and frozen in Phase 0. | A released version is a better oracle than an alpha. Tag fetch is **unverified**; the fallback is the `X/rails` clone. |
| D5 | Running Rails' own tests is a declared exception to "don't execute clone code". | It is official Rails source at a release tag, the same code as the installed gem. Only `ruby -Itest` on test files is run; never `bin/`, Rake tasks or install scripts. |
| D6 | Migrations tests (1,077 on the alpha clone, `E/activerecord/REPORT.md` §10) move into scope. | Loco now owns migrations. |
| D7 | MySQL is supported by the ORM crate. SQL rendering conformance for MySQL is mandatory locally, since it needs no server. Live MySQL runs only at gates: via Docker if the Phase-0 probe works, else a GitHub Actions job, else reported "not measured". | MySQL is not installed, and Loco itself supports only Postgres and SQLite today (`L/src/db/mod.rs:8`). MySQL queue workers and starters are out of scope. |
| D8 | Toolchain is `1.98` for everything, the CI pin (`L/.github/workflows/loco-rs-ci.yml:22`). Nightly is used only for rustdoc JSON at gates. | One toolchain means one set of artifacts. |
| D9 | Create shapes cannot use default field values. | `struct S { a: i32 = 0 }` is rejected with E0658 on local rustc 1.97.0 (tested during planning). The spike picks between a type-state builder and a macro. |
| D10 | Each wave is two cycles: implementation plus pilot ports first, mass porting second, against the compiled API index. | Blind mass porting against an uncompiled contract would replicate one misunderstanding thousands of times. |
| D11 | Maturity is a workstream (M) with its own gate G-M, running from Phase 0 to the end. It replaces wave W7. | Owner requirement: maturity is exposure to the space of workloads, data and failures, and that space can be enumerated and played. |
| D12 | The maturity space is one file, and coverage is recorded by execution, not by annotation. | A test claiming a cell is a claim; a trace line emitted while it ran is a measurement. |
| D13 | No in-memory reference evaluator is built for random queries. The oracles are ActiveRecord, cross-dialect agreement, and metamorphic identities. | A second query engine would be a second source of bugs; the three chosen oracles are independent of Loco's code. |
| D14 | The error enum gains `Deadlock`, `SerializationFailure`, `LockTimeout`, `StatementTimeout`, `ConnectionLost`, `PoolTimeout`, and `Error::is_retryable()`. | Fault scenarios need typed outcomes. ActiveRecord has the same classes (`Deadlocked`, `SerializationFailure`, `LockWaitTimeout`, `StatementTimeout`, `ConnectionNotEstablished`, `ConnectionTimeoutError`). |

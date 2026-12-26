<!-- Plan written by Fable on 2026-12-02; maturity amendment folded in as §0A and §5A. Goals and KPIs: KPIS.md. -->


# Loco ORM: execution plan

Written 2026-12-02 against Loco `40d4608f`, branch `claude/zen-cerf-rrf4oa`. It implements `research/orm-eval/DECISION.md` (option 1) as amended by the owner's later decisions, which override it where they differ.

Citation prefixes:
- `L/` = `/home/user/loco`
- `E/` = `L/research/orm-eval`
- `R/` = `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`
- `X/` = `/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/ext` (ephemeral and not committed, per `E/README.md:24`)
- `S/` = the scratchpad root above `X/`

Anything marked **unverified** was not checked while planning.

## 0. Decisions this plan adds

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

## 0A. Maturity amendments (these override the sections they name)

**§0, add decisions**

| # | Decision | Reason |
|---|---|---|
| D11 | Maturity is a workstream (M) with its own gate G-M, running from Phase 0 to the end. It replaces wave W7. | Owner requirement: maturity is exposure to the space of workloads, data and failures, and that space can be enumerated and played. |
| D12 | The maturity space is one file, and coverage is recorded by execution, not by annotation. | A test claiming a cell is a claim; a trace line emitted while it ran is a measurement. |
| D13 | No in-memory reference evaluator is built for random queries. The oracles are ActiveRecord, cross-dialect agreement, and metamorphic identities. | A second query engine would be a second source of bugs; the three chosen oracles are independent of Loco's code. |
| D14 | The error enum gains `Deadlock`, `SerializationFailure`, `LockTimeout`, `StatementTimeout`, `ConnectionLost`, `PoolTimeout`, and `Error::is_retryable()`. | Fault scenarios need typed outcomes. ActiveRecord has the same classes (`Deadlocked`, `SerializationFailure`, `LockWaitTimeout`, `StatementTimeout`, `ConnectionNotEstablished`, `ConnectionTimeoutError`). |

**§1.2, add one crate:** `loco-orm-corpus/` (not published): the synthetic apps, data generators, query generator, fault proxy and round runner. One crate with a module per app, so there is one compile unit and one test binary.

**§1.3, add a rule:** `loco-orm` has a `maturity-trace` feature that makes `render/`, `driver/` and the executor emit coverage tags. It is off by default and adds no public API.

**§2, phases:**
- Phase 0 exit adds: `taxonomy.toml` v1 frozen; bug-class catalogue started (M0).
- G1 exit adds: every workload step of the 10 app specs is expressible in the spec's API, or has a logged decision. Fable checks this while writing F1; the app specs are an input to F1.
- G2 and each G3-x add: the differential and edge instruments for the features that landed have run, and their defects are fixed or logged.
- W7 is removed. Its contents (mutation sampling, property tests, DX evaluation, final reviews) move into workstream M and gate G-M.
- New final order: G4 (integration) → G-M (maturity stop condition) → G5 (all KPIs).

**§3, add units** (table in 5A.9).

**§4.2:** tier V5 additionally runs one maturity round when the workstream is in M3.

**§6, add scripts** (table in 5A.10).

**§7, add state:** `STATE.json` gains `maturity: {round, taxonomy_version, open_bugs, consecutive_clean_rounds}`.

**§9, add risks** (5A.11).

**§10, add to step 5:** spawn Fable M-F1 (taxonomy) and Opus M-O1 (app specs) in parallel with O1, O2 and F1. F1 waits for M-O1's specs before freezing.


## 1. Scope and end-state architecture

### 1.1 Layers

```
application code
  └─ loco-rs            ctx.db: loco_orm::Db; re-exports loco_orm as loco_rs::orm
      └─ loco-orm       model, column, cond, query, relation, preload, persist,
         │              tx, validate, hooks, paginate, schema (DSL), migrate (runner)
         ├─ render/     the ONLY module that imports sea_query (DML and DDL)
         ├─ driver/     the ONLY module that imports sqlx and sea-query-sqlx
         └─ raw/        the named escape hatch (typed decoding of hand-written SQL)
      └─ loco-orm-macros   #[model], relation/scope macros, diagnostics
sea-query 1.0.2 · sea-query-sqlx 0.9.1 · sqlx 0.9.1   (versions already in L/Cargo.lock)
```

Borrowed:
- sea-query for DML and DDL rendering on three dialects.
- sea-query-sqlx for binding `Value` to sqlx (`R/sea-query-sqlx-0.9.1/Cargo.toml:94-100`).
- sqlx for driver and pool.

Owned: everything else, including the pieces that today come from elsewhere:
- The migration runner. Its reference is about 820 lines: `R/sea-orm-migration-2.0.4/src/migrator.rs` 300, `migrator/exec.rs` 332, `migrator/queries.rs` 191.
- The schema probes `has_table`, `has_column`, `has_index`, which come from sea-schema today (`R/sea-orm-migration-2.0.4/src/manager.rs:145-212`).
- The schema DSL, rebuilt from `L/src/schema.rs` (1,114 lines, 26 sea-orm references).

### 1.2 Crates

| Crate | Published | Contents |
|---|---|---|
| `loco-orm/` | yes | Runtime. Features `sqlite`, `postgres`, `mysql`. Guide in `loco-orm/docs/guide/*.md`, included as rustdoc modules so every code block is a doctest. Edition 2024 merges doctests into one binary. |
| `loco-orm-macros/` | yes | Proc macros. Depends on nothing of Loco. |
| `loco-orm-conformance/` | no | Oracle harness (Ruby), recorded traces, manifest, Rust ports. Workspace member; Postgres and MySQL tests are skipped unless `ORM_PG_URL` / `ORM_MYSQL_URL` is set. |

### 1.3 Layering rules (checked by `scripts/orm/layers.py`, a grep over `use` paths)

- `sea_query` appears only under `loco-orm/src/render/`.
- `sqlx` appears only under `driver/` and `raw/`.
- Module dependency order is one-way: model/relation/persist → query/cond → render → driver. `schema` and `migrate` depend only on render and driver.
- `loco-orm` never depends on `loco-rs`, axum or tokio task-locals.

### 1.4 API principles (binding on the spec in Phase 1)

**Model**
- One `#[model]` struct per table in the model file. It is the Rust-side source of truth for columns.
- There is no entity codegen. A drift check (`Db::check_schema::<M>()`, `cargo loco db check`, and a test helper) compares model metadata with the live schema.

**Columns and conditions**
- Columns are typed constants `Column<M, T>`.
- A condition carries its scope: `Cond<S>`. `Query<M, Scope>::filter` accepts only columns of models in scope; joins extend the scope. This closes p3, which fails only at runtime in Laravel-Rust (`E/laravel/REPORT.md` §2).

**Relations**
- No relation fields on the model.
- Preloading returns a typed wrapper whose accessors exist only for relations that were loaded. An unloaded read is a compile error.
- Matching inside the preloader uses typed maps such as `HashMap<Id<User>, Vec<Post>>`.
- Polymorphic targets are a closed enum generated by the macro with per-variant typed fields. No `TypeId` map; the pattern to avoid is `X/rust-framework/crates/database/src/model/morph.rs:366-369`.

**Writes**
- Create takes a generated shape in which required columns cannot be omitted (compile error).
- Update takes a typed changeset and writes only changed columns plus `updated_at`. The model stays plain data; there is no hidden dirty state.

**Execution and errors**
- Every operation takes `&impl Executor` (pool, transaction, savepoint). No ambient connection. Recorded exception (D3822, D3824): a terminal without `.on(..)` resolves a task-local `Db::scope` executor, then a process default held weakly (it never keeps a pool alive); explicit `.on(..)` always wins.
- One `Result`-returning method per operation. One `#[non_exhaustive]` error enum with typed variants: not found, unique / foreign-key / not-null / check violation, validation, stale, unsupported on this backend, decode, database. No borrowed type is exposed.
- All public futures are `Send`, so they work in axum handlers.
- Rows decode by index through macro-generated code, not by name lookup.

**Excluded by design**
- Lazy loading, dynamic finders, string or hash conditions.
- STI, `default_scope` (soft delete is a built-in feature instead).
- Implicit per-save transactions, object-graph autosave and nested attributes, runtime schema reflection.

**Naming**
- ActiveRecord / Laravel vocabulary where the concept is the same: `find`, `find_by`, `filter`, `order_by`, `with`, `has_many`, `belongs_to`, `create`, `update`, `delete`, `transaction`, `paginate`.
- The closed verb table lives in the spec and is linted (§7).

### 1.5 Migrations

- A migration is a Rust file under `src/migrations/` in the app. The generator maintains the `mod` list, and `cargo loco doctor --wiring` reports unregistered files, consistent with `L/AGENTS.md` rule 1.
- A migration records typed operations: create/drop table, add/remove/rename column, add/remove index, add/remove reference, enum types, raw SQL.
  - Reversible operations invert automatically.
  - Others need explicit `up`/`down`, or rollback returns `Error::Irreversible`.
- Operations render through sea-query DDL.
- The runner owns: the versions table, up/down/status/redo/reset, one transaction per migration where the dialect allows, and a lock against concurrent runners.
- `cargo loco generate migration` also edits the model struct. `cargo loco db entities` is deleted.

## 2. Phases and gates

Each gate lists exit criteria (all required) and no-go conditions with the predefined response.

### Phase 0 — bootstrap and oracle (no ORM code)

Exit G0:
1. `scripts/orm/bootstrap.sh` passes on a fresh container.
2. Arel traces exist for 3 dialects.
3. ActiveRecord traces exist on SQLite for every in-scope file. Each test is recorded as pass, fail or skip in Rails itself; only tests passing in Rails enter the manifest as portable.
4. Postgres traces exist if the `pg` gem builds. `libpq-fe.h` is absent, so this needs `apt-get install libpq-dev` (**unverified**). Otherwise Postgres runs are compared against SQLite traces and the dashboard flags it.
5. Manifest is frozen with every row `untriaged`.
6. `TRACES.sha256` is written.
7. Guard scripts exist and are reviewed.

No-go: the Rails suite cannot be run at all, on both the tag and the clone. Response: stop and report to the owner. The fallback (agents write Ruby scenario scripts, AR runs them) is weaker, because agents would then choose what is asserted. It needs owner sign-off.

### Phase 1 — spec and type proofs

Exit G1:
1. BRIEF scenario (`E/BRIEF.md`) runs on SQLite and Postgres through the owned crate, and its 10 values equal `E/activerecord/out.json`.
2. Probes p1–p7 are never silent and never panic. At least 6 are compile errors; the target is 7. The first error line names column and type, and the error is at most 30 lines (Laravel-Rust's p1 is 25, `E/laravel/REPORT.md` §2).
3. Proofs PA–PG compile (§3, unit F2).
4. API scan is clean.
5. Guide chapters "basics", "querying" and "associations" exist as the spec.
6. The API card has been sent to the owner.

No-go and fallbacks:

| Proof that fails | Fallback |
|---|---|
| PB, typed loaded state | The tuple shape `Vec<(User, Vec<Post>)>`, which DECISION §8 names as proven |
| PA, scoped conditions | A `Result` at query build time (loud, never silent); logged as a KPI-5 miss for p3 |
| PC, polymorphic without `dyn Any` | Polymorphic preload ships as one query per variant through explicit per-variant calls |

If two or more proofs fall back, Fable re-plans the API before W1.

### Phase 2 — build waves

| Wave | Content | Anchor area (alpha-clone counts) | Gate |
|---|---|---|---|
| W1 | Query core and rendering: conditions, select/projection, order, limit, joins, group/having, aggregates, subqueries, set operations, CTEs, locking, insert/update/delete statements, capability table | Arel 754 | G2 |
| W4 | Schema DSL, migration operations, runner, schema dump, drift check, probes. Runs parallel to W1; it depends only on the kernel. | migrations 1,077 | G3-mig |
| W2 | Persistence: create, update, delete, changesets, timestamps, defaults, bulk insert, upsert, optimistic and pessimistic locking, transactions, savepoints, error mapping | persistence 739, transactions 153 | G3-persist |
| W3 | Associations and preloading: all association kinds, nested preload, relation joins, counter cache, dependent delete, polymorphic | associations 2,461 | G3-assoc |
| W5 | Querying breadth and lifecycle: finders, calculations, batches, pagination, scopes, validations, hooks, enums, soft delete, JSON, UUID, composite keys, multiple databases, replicas | querying 2,915 minus Arel, validations 142, callbacks 95 | G3-query |
| W6 | Loco integration | Loco's own suite | G4 |
| W7 | Hardening | all KPIs | G5 |

**G2 exit**
- Arel list 100% triaged.
- 100% of applicable cases pass on 3 dialects (MySQL by text comparison, plus execution if a server exists).
- The share needing `Expr::cust*` or an upstream patch is counted.
- Every one of sea-query's 90 `panic!`/`unimplemented!` sites (grep over `R/sea-query-1.0.2/src`) is listed in `render/PANIC_AUDIT.md` as unreachable or guarded by a capability check with a test.

**G2 no-go**
- If more than 10% of applicable cases need `cust` or a patch, or a rendering bug cannot be worked around inside `render/`: Fable re-plans toward an owned renderer (DECISION §7).
- The owner is told through the KPI-1 line.

**G3-x exit, per area**
- 100% triaged; n/a audit disagreement ≤5%.
- ≥98% of applicable pass on SQLite and Postgres, with the rest `deferred` to a named feature.
- KPIs 4, 5 and 6 at target; mutation sample ≥80%.
- Guide chapter for the area complete.
- Fable coherence review has zero open must-fix items.

**G3-x no-go**
- Applicable pass rate under 90% after 3 fix rounds: Opus root-cause report, then Fable decides between redesigning the module and continuing.

**G4 exit**
- `cargo tree -p loco-rs --all-features` and the tree of a freshly generated app show none of sea-orm, sea-orm-migration, sea-orm-cli, sea-schema.
- The generated app has no `migration` crate.
- `loco-rs`, `loco-gen` and `loco-new` suites and the golden apps are green on SQLite and Postgres.
- The starter `users.rs` (382 lines today) is rewritten on the new API.
- Skills, `AGENTS.md` and the API index are regenerated; `skills/loco/sea-orm-index.md` is removed, along with its entry at `L/xtask/src/agent_skill.rs:56`.

**G5 exit:** all 12 KPIs at target, or listed as missed with the measured value.

## 3. Work units and model routing

**D80 overrides every Model cell in the table below.** The work is split strongly towards Sonnet:
- **Sonnet is the default for every unit**, including implementation units (I1–I6), pilot and mass ports, triage, fixes, guide drafts and scripts. A unit goes to Sonnet unless it is on the short list below.
- **Opus** only orchestrates (kept lean: diagnosis and merging also go to Sonnet), writes unit briefs, does one context-free review per gate (not three), and takes the second escalation step.
- **Fable** only takes the gate coherence review (FR) and the last escalation step.
- **Escalation ladder:** Sonnet → Sonnet again with the failure notes → Opus → Fable.
- **Measured:** `scripts/orm/model_split.py --since <cycle start>` reports the output-token split each cycle; Sonnet must be at least 70% of output tokens. If it is under, the next cycle reroutes before starting new work.

The table records the original routing and the reason for each unit; read its Model column through D80.

| ID | Unit | Model | Why |
|---|---|---|---|
| C0 | Bootstrap, disk cleanup, state files, cargo wrapper, parking | coordinator (Opus) | Small, needs judgement about the machine |
| O1 | Ruby oracle harness: recording plugin, per-file runner, schema and fixture dumps | Opus | Trust-critical metaprogramming |
| O2 | `manifest.py` (Prism enumerator), `kpi.py`, `ratchet.py`, `api_scan.py`, `layers.py`, `oracle_lint.py`, `guide_cov.py` | Opus | Guards must be right |
| O3 | Rails-guide heading extraction; model column skeletons from the schema dump; fixture-name constants | Sonnet | Mechanical; output is diffable against dumps |
| F1 | `SPEC.md`: scope, API contract (all public signatures), verb table, guide chapters basics/querying/associations | **Fable**, single shot | API taste and precision; one voice |
| F2 | Kernel, macros and proofs: `Model`, `Column`, `Cond`, `Query`, scope typing, `Executor`, row decode, error enum, `#[model]`, trybuild cases p1–p7 with variants, proofs PA–PG, BRIEF scenario | **Fable**, single shot | The three unverified claims in DECISION §8 live here; macros and traits must be written by the same author |
| P1 | API card for the owner (scenario plus up to 3 forks, from F1) | Opus | Summarising |
| T1 | Triage of every manifest row against F1's scope and the closed reason list | Sonnet, parallel | Volume |
| T2 | Triage audit: independent re-judgement of a random 10% per area (minimum 30 rows) | Opus, context-free | Independence |
| I1 | Render lowering (query → sea-query), capability table, panic audit | Opus | Contract plus Arel oracle specify it tightly |
| I2 | Persistence, changesets, transactions | Opus | Well-specified |
| I3 | Associations and preloader, including polymorphic | **Fable**, single shot | Hardest typing; a nested type-state |
| I4 | Schema DSL, migration operations, runner, drift check | Opus | Reference implementation exists (`L/src/schema.rs`, sea-orm-migration) |
| I5 | Validations, hooks, scopes, batches, pagination, enums, soft delete, composite keys, multiple databases | Opus, 2–3 units | Breadth, moderate difficulty |
| I6 | Loco integration, split by directory (see below) | Opus for src; Sonnet for templates, snapshots, docs | Mixed |
| PP | Pilot ports: 5% of an area's applicable tests (minimum 20, maximum 60), spread across files | Opus | They become the worked examples for Sonnet |
| MP | Mass ports: one Rails file or ≤40 tests per agent | Sonnet, ≤8 concurrent | Volume; the oracle checks the result |
| FX-t | Test-side compile fixes from the compiler's JSON output, bucketed per file | Sonnet | Mechanical |
| FX-i | Implementation fixes | the module's author model | Context |
| RV | Three context-free reviewers per gate (§8) | Opus | Independence |
| FR | Gate coherence review: reads only API index, guide and decision log | **Fable** | Big picture |
| EV | Fresh-agent usability tasks: author 20 tasks plus Ruby scenarios (Opus); solve them (Sonnet, guide only) | Opus / Sonnet | The solver must be the weaker model with no context |
| G | Guide chapters beyond F1 | Opus drafts, Fable edits at gates | Voice consistency |

**Proofs in F2**

| Proof | What must compile |
|---|---|
| PA | Scoped conditions, including a joined scope |
| PB | Typed loaded state, nested two levels |
| PC | Polymorphic preload with a closed enum |
| PD | Create shape that rejects a missing required column and `None` into non-null |
| PE | One executor path for pool, transaction and savepoint on three backends, with `Send` futures |
| PF | Typed projections and grouped aggregates, e.g. `Vec<(Id<User>, i64)>` |
| PG | Diagnostic wording through `#[diagnostic::on_unimplemented]` |

**I6 units**
There are 389 lines referencing `sea_orm`, `sea_query` or `sqlx::` under `L/src` (grep, 2026-12-02).
- (a) `app.rs`, `db/connect.rs`, `errors.rs`, `prelude.rs`, `boot.rs`, `cli.rs`.
- (b) `db/migrate.rs`, `db/seed.rs`, `db/introspect.rs`; delete `db/entities.rs`.
- (c) `cache/drivers/db.rs`, `auth/session_store/db.rs`.
- (d) `model/` (query DSL, paginate, tenant), `validation.rs`, `controller/extractor/valid.rs`.
- (e) `testing/db.rs`, `tests_cfg/`.
- (f) `loco-gen` templates, column mapping, snapshots.
- (g) `loco-new/base_template` (no `migration/`, new `users.rs`), golden apps.
- (h) skills, `AGENTS.md`, website docs, `examples/demo`, `evals/tasks`.
- `bgworker` keeps raw sqlx through `loco_orm::raw`.

**Escalation ladder:** see D80 at the top of this section.

**Fable is also called for:** any re-plan trigger in §9, and the G2 flip decision.

## 4. Cadence

### 4.1 The cycle

```
design      Opus/Fable write or update the contract for the units in this cycle;
            coordinator freezes it (commit).
stretch     NO compiling. Units written in parallel:
              implementation of wave n+1  ∥  mass ports of wave n
            Static checks (V0) allowed. WIP commits pushed for durability.
verify      one pass, coordinator only: V0 → V1 → V2 → V3 → V4 (+V5 at gates)
fix         bounded rounds (§4.4), then KPI update, ratchet, commit, push.
```

The first cycle of a wave has no mass ports, only the implementation and the pilot ports (D10).

### 4.2 Verify tiers

| Tier | What | When |
|---|---|---|
| V0 | No cargo: `rustfmt --check` on files, `layers.py`, `oracle_lint.py`, manifest lint, banned-pattern grep, `guide_cov.py`, trace checksums | Any time, by any agent, on its own files |
| V1 | `cargo check` on the three ORM crates with all backend features, `--tests` | Every verify |
| V2 | clippy with the workspace flags, plus deny `panic`, `unwrap_used`, `expect_used`, `todo`, `unimplemented` in runtime crates | Every verify |
| V3 | Unit tests, trybuild, guide doctests, conformance on SQLite twice (`reverse_unordered_selects` off and on, as Rails does, `X/rails/activerecord/test/config.example.yml:83-89`), then the perturbation run for KPI 4 | Every verify |
| V4 | Conformance on Postgres (local cluster 16 `main`, started with `pg_ctlcluster`) | Every verify |
| V5 | MySQL live; mutation sample; rustdoc-JSON API scan and diff; 3× repeat; `loco-rs`, `loco-gen`, `loco-new` suites (from W6); fresh-agent eval | Gates only |

A tier runs only if the previous one passed. V1 failures go straight to fix.

### 4.3 Batch sizes

- Implementation unit: one module family whose public contract is at most about 400 lines of signatures. Split larger ones.
- Port unit: one Rails test file, or 40 tests if the file is larger.
- Mass-port batch per cycle starts at 1,000 manifest rows.
  - Doubles when fewer than 10% of files in the previous batch failed the first `cargo check`.
  - Halves when more than 40% did.
- At most 8 Sonnet agents at once. Each writes only its own files: one Rust test file and one manifest shard per Rails file. Mass ports therefore need no worktrees.
- Parallel implementation units (W1 ∥ W4) use git worktrees. The coordinator merges them.

### 4.4 Fix rounds

- Verify dumps `cargo check --message-format=json` to `state/verify/N/check.json`. `scripts/orm/bucket.py` groups errors by file.
- **Test-side errors:** Sonnet fixers get the file plus its errors and fix without building. The coordinator re-checks. Maximum 4 rounds; files still failing are quarantined (`deferred: port-broken`) and stay in the KPI denominator.
- **Implementation errors:** one fixer (the author model) holds the build permit and may loop on `cargo check -p loco-orm`. This is the only tight compile loop allowed. Maximum 6 rounds, then escalate.
- **Runtime mismatches:** Opus classifies each as impl-bug, port-bug, normalisation, or intentional divergence. The last needs a decision-log entry and reason R17.

### 4.5 Build and disk tactics

Measured: 4 cores, 15 GB RAM, 9.3 GB free, `L/target` 28 GB, `S/orm-bench` 8.8 GB.

1. **Once:** `cargo clean` in `L/`, and delete `S/orm-bench/target*`. Frees about 37 GB.
2. **Single target dir.** `bootstrap.sh` writes `~/.cargo/config.toml`, which does not exist today:
   - `[build] target-dir = "/home/user/loco/target"`
   - `[profile.dev] debug = 0`, `[profile.test] debug = 0`
   - lld as linker (**unverified** that everything links; remove the flag if not)
   - The wrapper `scripts/orm/cargo.sh` exports `CARGO_INCREMENTAL=0` and `RUST_BACKTRACE=0` (the baseline found a test that fails with backtraces on), runs `cargo +1.98`, and takes `flock target/.orm.lock`.
   - All worktrees share the directory through the absolute path.
3. **No builds during stretches, enforced.** `scripts/orm/park.sh` renames `target` to `target.parked` and creates a plain file named `target`. Any cargo build then fails immediately in every worktree. `unpark` reverses it.
   - Every subagent brief carries a NO-BUILD clause.
   - `disk.sh` reports any new `CACHEDIR.TAG` elsewhere on disk as a violation in the ledger.
4. **Disk budget.** Before each verify, free space must be ≥8 GB. Otherwise `disk.sh` removes `target/doc`, trybuild's `target/tests`, and nightly artifacts. Below 4 GB: stop, and run `cargo clean`.
5. **Test binaries.** One per conformance area (8 total), not one per file.
6. **Tools.**
   - No nextest; libtest output is parsed.
   - `cargo-mutants` is installed once before G2, run `--in-place` under the lock. A prebuilt binary is tried first (**unverified**), else `cargo install`.
7. **Mutation sample sizing.** Time the first 20 mutants, then pick a shard that fits 3 hours of wall time, with a floor of 150 mutants. If the floor does not fit, restrict the test command to unit tests plus SQLite conformance.

### 4.6 Commits

- Stretch commits are `wip(orm): <unit>` and are pushed. They are not claimed green.
- Each verify commits `state/verify/N/` whether green or not.
- A green verify commit carries the trailer `Orm-Verify: N green` and updates `STATE.json.last_green`.
- Push after every unit merge and after every verify.

## 5. The test anchor

### 5.1 Recording (Ruby, `loco-orm-conformance/oracle/`)

- **Environment.**
  - Ruby 3.3.6 and Prism are present.
  - Gems `activerecord 8.1.4.1`, `sqlite3`, `minitest` and `pg` are installed into `oracle/vendor/bundle` (gitignored).
  - Rails tests come from the pinned checkout in `oracle/vendor/rails`, with the SHA in `oracle/RAILS_PIN`.
- **Arel.** The Arel tests need no database: they run on `FakeRecord` (`X/rails/activerecord/test/cases/arel/support/fake_record.rb`) and contain 356 `assert_like` SQL assertions (grep).
  - The plugin prepends to `Arel::Visitors::Visitor#accept`.
  - For every top-level compile it records the node's SQL from the test's own visitor and from the PostgreSQL, MySQL and SQLite visitors.
  - Every SQL-producing test therefore yields three dialect strings, not only the 45 + 25 + 8 dialect-specific tests.
- **ActiveRecord.** One process per test file, on a fresh database with the Rails test schema (`test/schema/schema.rb`: 1,521 lines, 248 `create_table`). Only that file's declared fixtures are loaded, so state does not depend on file order. The plugin wraps the Minitest assertions and records per assertion:
  - Key: test id, source line, occurrence.
  - Kind: equal, nil, raises, difference, query count, and so on.
  - Value, through a fixed serializer. Scalars, arrays and hashes pass through; a record becomes its attribute hash; times become UTC ISO-8601; anything else becomes `{"__opaque": Class}` and is not portable.
  - The statements seen on `sql.active_record` are stored alongside.
- **Stability.** Each file runs twice. Assertions whose values differ are marked `volatile` and are not checkable.
- **Dumps.** Produced by Rails and applied on the Rust side with raw sqlx, never through the ORM under test:
  - Per-adapter DDL (`oracle/schema/{sqlite,postgres}.sql`).
  - Per-table fixture rows with exact ids (`oracle/fixtures/*.json`).
  - Fixture-name constants are generated from these.
- **Integrity.** `oracle/TRACES.sha256` covers every trace and dump. V0 verifies it. Regeneration is allowed only through the harness with a decision-log entry.

### 5.2 Manifest (`loco-orm-conformance/manifest/`)

One TOML shard per Rails file; one row per test. `manifest.py` enumerates tests with Prism, so the list is not hand-made.

Each row holds:
- `id`, source `file:line`, `area`, the dialects it ran on in Rails.
- `status`: one of `untriaged`, `port`, `compile-fail`, `na(<reason>)`, `deferred(<feature>)`.

Pass or fail is never stored. `kpi.py` derives it by joining the manifest with libtest output, because each ported test function is named by its manifest id.

Closed reason list (`manifest/reasons.toml`):

| Code | Reason |
|---|---|
| R01 | lazy loading |
| R02 | dynamic finder / `method_missing` |
| R03 | string or hash condition is the subject of the test |
| R04 | runtime coercion with no single expression to make fail |
| R05 | STI |
| R06 | `default_scope` / `unscoped` |
| R07 | ambient connection handling |
| R08 | implicit transaction around save |
| R09 | Ruby object protocol (dup, freeze, inspect, marshal, ractor) |
| R10 | runtime schema reflection |
| R11 | dynamic attribute API / serialized coders / store |
| R12 | Arel node internals |
| R13 | instrumentation, explain, query cache, Rails' async thread-pool configuration |
| R14 | Rails framework coupling (I18n, GlobalID, signed ids, encryption) |
| R15 | adapter feature outside the supported set |
| R16 | deprecated Rails behaviour |
| R17 | intentional divergence (needs a decision id) |
| R18 | object-graph autosave / nested attributes |
| R19 | duplicate run of a shared module |

Adding a reason needs a decision-log entry, and the dashboard shows it.

A test that merely uses a string condition is not R03. It is ported with typed columns. A test asserting Ruby coercion becomes `compile-fail`: for example `where(votes: "ten")` binding NULL (`E/activerecord/REPORT.md` §2).

The n/a share is expected to be large and is unknown until triage. That is why KPI 3 exists, and why KPIs 7 and 8 are anchors that do not depend on it.

### 5.3 Rust ports

- Tests use only `oracle::check(key, &value)`, `oracle::check_err(key, &result)` and `oracle::check_sql(key, &query)`.
- `oracle_lint.py` rejects any `assert!` or `assert_eq!` and any literal expected value in conformance tests.
- Translation of Ruby outcomes is a fixed table, `oracle/mappings.toml`: nil → `None`; exception classes → error variants, e.g. `RecordNotFound` → `Error::NotFound`. There are no per-test overrides.
- Isolation: a fresh in-memory SQLite database per test; on Postgres a transaction rolled back per test, and a template-cloned database for the transactions area.
- **KPI 4.** With `ORACLE_PERTURB=1` the oracle library corrupts every expected value it serves. Every ported test must then fail; one that passes is hollow.
- Secondary indicator, not a KPI: statement count per test against Rails' recorded count, to spot N+1 regressions.

### 5.4 SQL comparison (Arel)

1. **`identical`**: equal after normalising whitespace, keyword case, quote style and placeholder style.
2. **`equivalent`**: not identical, but both statements return the same rows on a discriminating dataset on that dialect. Fragments are wrapped in a `SELECT … WHERE`. An entry goes in `manifest/sql-equivalences.toml` with a reason from a closed list: redundant parentheses, explicit `AS`, explicit `ASC`, bind against inline literal (the bound value must equal the literal, D73), star against the full column list, `!=` against `<>`, result-type cast around an aggregate (D74), an unqualified column of the statement's only table against the qualified one, and the select list of an `EXISTS` subquery (D79). MySQL entries are `equivalent-unexecuted` until a server is available.
3. Otherwise fail.

The dashboard reports the split.

### 5.5 Tests Loco writes itself (no Rails equivalent)

- Type round-trip matrix: every supported column type × dialect × edge values.
- Property tests: random typed query trees render and execute without syntax error or panic.
- Capability table: every construct × dialect is either a snapshot or `Err(Unsupported)`.
- Migration operation inversion: apply up then down, and the schema is unchanged.
- Soft delete, multi-tenancy, drift check.

## 5A. Maturity workstream (M)

All files live under `L/loco-orm-corpus/` unless stated. `L/` is `/home/user/loco`, `X/` is `/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/ext`.

### 5A.1 The model

Maturity is defined here as four measurable things:
1. **Coverage:** the share of an explicit space that has been executed and passed (KPI 12).
2. **Agreement:** zero unexplained differences from independent oracles on that space (KPIs 13, 14, 15).
3. **Sensitivity:** proof that the instruments detect defects when they exist (KPI 8).
4. **Saturation:** the rate of new defects per fixed unit of new exploration falls to about zero (KPI 16).

A library that scores on 1 to 3 but still yields defects is not mature. A flat curve without 1 to 3 is meaningless. All four are required.

### 5A.2 The taxonomy file

`maturity/taxonomy.toml`, versioned. Six axes; values are ids.

| Axis | Values | Source of the list |
|---|---|---|
| **F** feature | One id per leaf operation of the public API | Generated from the API index by `scripts/orm/taxonomy_features.py`, so it cannot omit a public method. Regenerated at every gate. |
| **D** dialect | sqlite, postgres, mysql | fixed |
| **S** data shape | empty table; single row; NULL-heavy; duplicate sort keys (ties); unicode (NFC/NFD pairs, emoji, RTL, zero-width, combining marks); string edge (empty, whitespace-only, quotes, backslash, `%` and `_` in LIKE, 1 MB); integer boundaries (min, max, min−1 and max+1 rejected, 0, −1 for i16/i32/i64); decimal (max precision and scale, trailing zeros, negative zero, rounding at scale); float (NaN, ±inf, −0.0, subnormal); time (DST gap and overlap, leap day, year 1 and 9999, microseconds, non-UTC offsets, date-only); blobs (empty, 0x00, 1 MB); JSON (null vs SQL NULL, deep nesting, duplicate keys, big numbers); IN list of 0, 1, and over the bind limit; reserved-word and mixed-case identifiers; key kinds (integer, uuid, string, composite of 2 and 3); large cardinality (10^5 and 10^6 rows); deep trees (eager load depth 1 to 6, self-reference depth 50); wide table (120 columns) | Fable M-F1, extended by the bug-class catalogue |
| **C** execution context | pool; transaction; savepoint depth 1, 2, 5; concurrent tasks 2, 8, 32; read replica; statement timeout set; future cancelled mid-operation; pool size 1 | fixed, extended by Fable |
| **E** failure mode | none; connection dropped before statement, mid-statement, mid-result, mid-transaction, during commit; deadlock; serialization failure; lock wait timeout; statement timeout; SQLite busy; unique-violation race; foreign-key race; pool exhausted; server restart; migration interrupted | fixed, extended by Fable |
| **A** app archetype | the 12 apps of 5A.3 | fixed |

**Coverage definition.** The full product is too large to enumerate usefully, so coverage has three levels:
- **1-way:** every value of every axis.
- **2-way:** every applicable pair of values from two different axes.
- **3-way, designated:** F × D × S only.

`maturity/applicability.toml` marks pairs that cannot occur, each with a reason from a closed list:
- the dialect lacks the feature;
- the shape is meaningless for the feature;
- the fault cannot be injected on this dialect;
- the context does not apply.

**How a cell becomes covered.** With `maturity-trace` on, each test or workload step writes a line `{run, step, F:[…], D, S:[…], C:[…], E, A, outcome}`.
- F tags come from the query nodes and operations the ORM actually executed.
- D and C come from the executor.
- S comes from the dataset generator that seeded the run.
- E comes from the fault proxy.
- A comes from the app module.

`scripts/orm/coverage.py` joins traces with the taxonomy and writes `state/maturity/coverage.json`: per level, covered-and-passing over applicable. A cell counts only if at least one run that touched it passed its oracle.

**Growth rule.** The taxonomy may only grow. Any new value needs a decision-log entry and immediately lowers coverage until tests reach it. The file ends with an `omitted` section listing what is deliberately outside: schema sizes beyond 10^6 rows, operating-system faults, multi-region replication, dialect versions other than those installed.

### 5A.3 The corpus

Ten apps are specified in Phase 0. Two hold-out apps are specified later by a context-free agent told only "choose a domain not in this list".

| App | What it stresses |
|---|---|
| saas | tenant scoping on every query, roles, soft delete, audit log, per-tenant uniqueness |
| commerce | money as decimal, inventory decrement under concurrency, orders and line items, optimistic locking, idempotency keys |
| cms | polymorphic comments, tags and attachments, tree of pages, versions, publishing states, JSON metadata |
| social | self-join follows, many-to-many through, feeds, counter caches, blocks, keyset pagination |
| analytics | events table, group by and time buckets, CTEs, window functions, large scans in batches, read replica |
| jobs | queue table, `SKIP LOCKED`, status transitions, retries, concurrent workers |
| legacy | reserved-word and odd identifiers, non-`id` keys, composite keys, no timestamps, fixed-width chars, nullable foreign keys, views |
| ledger | double-entry invariant, serializable transactions with retry, savepoints |
| booking | time zones and DST, overlap queries, uniqueness races, date arithmetic |
| messaging | uuid keys, append-heavy, unread counts, bulk insert and upsert, deep preload |

Each app is a directory `apps/<name>/` with:
- **`SPEC.md`**: ORM-neutral. Tables, relations, invariants (for example "ledger entries sum to zero per transaction"), and 30 to 60 named workload steps in prose with inputs.
- **`ruby/`**: the ActiveRecord implementation. Each step prints one JSON line `{step, value}`.
- **`src/`** (Rust module): migrations in Loco's schema DSL, models, and the same steps printing the same lines.
- **`gen.rs`**: deterministic seed-data generator taking `(seed, scale, shape-set)`. It writes rows through raw sqlx, never through the ORM under test, so both sides read identical data.
- **`invariants.sql`**: queries that must return zero rows at any quiescent point.

**Schema ownership.** Loco's migrations create the schema. ActiveRecord connects to that database and declares models only. This exercises Loco's migrations on 12 real schemas and removes schema drift between the two sides.

**Diff procedure** (`loco-orm-corpus/scripts/corpus_diff.py`):
- Read-only steps: both sides run on the same database snapshot.
- Writing steps: each side runs on its own clone (Postgres template database; SQLite file copy; MySQL dump and restore). Then the step outputs and a canonical dump of every table are compared.
- Rows are compared as multisets unless the step declares a total order.

**Classifying a difference.** Each is one of: Loco defect; Ruby-side error (fixed, not counted); spec ambiguity (spec fixed, not counted); intentional divergence (decision id required).

**Who writes what, and why it matters**
- Opus writes `SPEC.md` and the Ruby side first. Ruby needs no compile, so this runs during any stretch.
- A context-free Sonnet agent writes the Rust side from `SPEC.md` and the Loco guide only. Its compile-fix rounds and every "the guide did not tell me how" note go into `maturity/friction.jsonl`. These are counted as discoveries of class `api-gap` or `doc-gap`. This is the "codebases" part of exposure: 12 independent first uses of the API.

### 5A.4 Edge and adversarial generators

`edge/` holds one generator per S value. Each produces values plus the expected classification: stored exactly, rejected with a named error, or normalised in a declared way.

**Round-trip matrix.** Every column type × every applicable S value × every dialect: insert through Loco, read back through Loco and through raw SQL, compare. ActiveRecord performs the same round trip, and its results are recorded as the reference for cross-ORM agreement.

**Operation sweep.** Every F value that takes a value or a collection is run against the S values relevant to it. Specific required cases:
- Empty IN list returns no rows and sends valid SQL; negated empty IN returns all rows.
- IN list above the bind limit is chunked or returns `Unsupported`, never a driver error.
- Comparison with NULL follows three-valued logic. `ne(x)` does not silently include or exclude NULL rows differently from ActiveRecord's `where.not`, or the divergence is logged.
- Integer overflow on write is a typed error on all dialects, including SQLite, which would otherwise store it differently.
- Decimal values survive without passing through a float.
- Times are stored in UTC and returned equal to the microsecond. Dialects with lower precision are declared in the capability table.
- Reserved-word tables and columns work in every clause, including DDL and migrations.
- Result sets of 10^6 rows stream in batches with bounded memory. The check is peak RSS from `/proc/self/status` under a stated ceiling. This is a correctness check for streaming, not a performance criterion.
- Eager-load trees to depth 6 issue the expected number of statements and attach every child to the right parent with composite and string keys.

### 5A.5 Fault and concurrency workloads

**Injection tools**
- **`faultproxy/`**: a small TCP proxy written for this purpose with tokio. toxiproxy is not installed. It sits between the pool and Postgres or MySQL, with a control channel: pass, delay, cut after N bytes, cut on the next message of a given type, blackhole, close all.
- **Server-side:** `pg_terminate_backend`, `lock_timeout`, `statement_timeout`, isolation levels.
- **SQLite:** a second connection holding a write lock, and `busy_timeout`. Network faults are marked not applicable.
- **Choreography:** concurrent scenarios use explicit barriers between tasks so that deadlocks, write skew and unique races happen deterministically. A second mode uses seeded random schedules.
- **Cancellation:** a wrapper polls an operation's future k times and then drops it, for every k from 1 up to the number of polls the operation needs. This is specific to Rust and has no ActiveRecord counterpart.

**Scenario list.** `maturity/faults.toml` is one row per (operation class × E value × applicable dialect). Operation classes: single read, streamed read, single write, bulk write, transaction with several writes, nested savepoint, preload, migration.

**Pass criteria for every scenario** (all mechanical):
1. No panic.
2. Completion or error within a bounded time; a hang is a failure.
3. The error is one of the variants the scenario lists, and `is_retryable()` matches the list.
4. The app's `invariants.sql` returns zero rows.
5. The database state equals either "the operation fully happened" or "it did not happen". For a connection cut during commit, either is accepted and the error must say the outcome is unknown.
6. The pool serves a fresh query afterwards.
7. No session is left idle in a transaction (checked in `pg_stat_activity` or the MySQL process list).
8. After a cancelled future, the connection returns to the pool with no open transaction.

Where ActiveRecord has the same scenario (deadlock, serialization failure, lock timeout, statement timeout, unique race), the Ruby side runs it too. The error class is compared through the mapping table in `oracle/mappings.toml`.

### 5A.6 Random differential testing

**Query generator** (`qgen/`): produces random well-typed queries over the corpus schemas as a neutral JSON tree. Covered: filters with nested and/or/not, comparisons, IN, LIKE, NULL tests, joins along declared relations, order, limit and offset, group and aggregate, having, distinct, subquery, exists, preload sets. A second generator produces random write sequences: create, update, delete, upsert, inside and outside transactions.

**Two interpreters** of the tree: one builds a Loco query through the public typed API, one builds an ActiveRecord relation.

**Three oracles**
1. **ActiveRecord:** same tree, same snapshot, compare results. The generator's total-order flag decides multiset or sequence comparison.
2. **Cross-dialect:** the same tree on SQLite, Postgres and MySQL must agree after declared normalisations (collation and float formatting, listed in a closed file).
3. **Metamorphic identities** that need no second implementation:
   - A query equals the union of itself filtered by `p`, by `not p`, and by `p is null`.
   - `count` equals the length of the full result; `exists` equals `count > 0`.
   - The concatenation of all pages equals the whole; batches equal the whole; keyset pagination equals offset pagination under a total order.
   - Preload equals join equals one query per parent.
   - Insert then find returns what was inserted.
   - An update touches exactly the rows a select with the same filter returned (table dump difference).
   - Migration up then down leaves the schema dump unchanged.
   - Soft-deleted rows never appear in default queries.

**Failure handling.** A failing case is shrunk by the generator, then stored in `maturity/regressions/` as the JSON tree plus seed. It becomes a permanent test.

**Volume per round.** Initial setting: 20,000 read trees and 2,000 write sequences per dialect, fresh seeds each round. The numbers are recalibrated once from measured throughput in M1 and then frozen in `maturity/round.toml`, so rounds are comparable.

### 5A.7 Mining the distilled record

Two sources of real-world failure classes:
1. **The Rails test suite.** Already the anchor (§5). Each manifest row also gets taxonomy tags during triage, so the suite contributes to KPI 12.
2. **Rails ActiveRecord changelogs.**
   - The 8.2 changelog in the clone has 217 entries, 80 starting with "Fix" (`X/rails/activerecord/CHANGELOG.md`). It points to the `8-1-stable` branch for earlier ones.
   - The clone is shallow with no tags, so the changelogs of the stable branches 4-2 through 8-1 must be fetched as single files (**unverified**; if unavailable, only the on-disk file and the pinned tag's file are used, and the catalogue records that).
   - Sonnet classifies every "Fix" entry into `maturity/bug-classes.toml` with fields: class id, short statement of the failure, taxonomy cells, and one of:
     - `scenario:<id>` (a test exists that would catch this class in Loco);
     - `na:<closed reason>` (the reasons of §5.2);
     - `structurally-impossible:<why>` (for example "typed columns prevent it"), each backed by a compile-fail test.
   - Opus audits a 10% sample.
   - Gate requirement: 100% of entries classified; every class has one of the three dispositions.

**Optional third source, attempted once:** issue titles labelled as bugs in the public trackers of sqlx, Diesel and SeaORM, for Rust-specific classes such as cancellation, pool starvation and decode mismatches. Access is **unverified**. Only public pages are read, and nothing about this project is sent.

### 5A.8 Rounds, the curve and the stop condition

**Defect log.** `maturity/bugs.jsonl`, one line per distinct root cause. The fixer assigns the root cause; two reports fixed by the same change are one defect. Fields: `id`, `round`, `instrument` (corpus, holdout, qgen-ar, qgen-dialect, qgen-meta, edge, fault, cancel, changelog-class, friction, reviewer), `cells`, `severity`, `fix_commit`, `regression_test`.

**Severity**
- **S1:** wrong result, lost or corrupted data, schema damage.
- **S2:** panic, hang, leaked connection or transaction, wrong error class on a fault.
- **S3:** wrong or unhelpful error on misuse, API gap, documentation gap, unnecessary `Unsupported`.

**A round** (`scripts/orm/round.sh N`) is fixed in size by `maturity/round.toml`:
1. Full corpus diff on all apps, with new data seeds and all shape sets.
2. Query generator at the frozen volume with new seeds.
3. Full fault matrix, plus new random schedules.
4. Edge matrix.
5. One **novelty item**, alternating between:
   - a new app specified and written by context-free agents (the first two are the hold-out apps; later ones are additional);
   - a Fable "what are we not looking at" review that must add at least one taxonomy value or instrument, or state in the decision log why none is needed.
6. Fix everything found; every fix carries a regression test.
7. `curve.py` appends to `state/maturity/curve.jsonl` and redraws the table in `KPI.md`.

Rounds start once W5 has passed its gate. Before that, the same instruments run per wave on what exists, and their defects are logged as round 0. Round 0 is excluded from the stop condition.

**Residual estimate.** Each round, defects are split by which instrument family found them: (a) oracle-diff families (corpus, holdout, qgen-ar), (b) self-consistency families (qgen-meta, qgen-dialect, edge, fault). After a round, every defect is re-tested against the other family's instruments at the pre-fix commit to see whether they would also have caught it. With n_a and n_b found and m found by both, the Lincoln–Petersen estimate of total defects is n_a·n_b/m. Hidden = estimate − found. With m = 0 the estimate is undefined and the round cannot count as clean.

**Stop condition for gate G-M.** All of:
1. Three consecutive rounds with zero S1 and S2 defects and at most one S3 each.
2. Each of those rounds contained its novelty item, and at least one of the three was a new app.
3. KPI 12 at target on the current taxonomy version.
4. Both hold-out apps pass. Defects found by the hold-outs are reported separately as the generalisation figure.
5. Sensitivity: mutation sample run with the maturity instruments as the test command, ≥90% caught. In addition, a list of 30 hand-written defect patches, one per major bug class in `bug-classes.toml`, is 100% caught.
6. Residual estimate below 1 over the last three rounds combined.

**If the curve does not fall:**
- Fable reads `bugs.jsonl` grouped by module after any round in which S1 + S2 defects exceed the previous round's.
- A module that produced more than 30% of all S1 and S2 defects across two rounds is redesigned, not patched.
- If six rounds pass without three clean ones, Fable re-plans and the owner sees the curve in KPI 16 as it is.

### 5A.9 Units and model routing

| ID | Unit | Model | Why |
|---|---|---|---|
| M-F1 | Taxonomy v1: axes, values, applicability rules, the `omitted` section | **Fable** | This is the model of maturity itself; what is left out matters as much as what is in |
| M-O1 | 10 app specs (schema, invariants, workload steps), ORM-neutral | Opus, 2 agents × 5 apps | Needs domain realism; must precede the API spec |
| M-O2 | ActiveRecord implementations of the apps | Opus | It is the oracle side |
| M-O3 | Query generator, JSON tree, shrinker, Ruby and Rust interpreters, metamorphic checks | Opus | Trust-critical |
| M-O4 | Fault proxy, choreography helpers, cancellation wrapper, `faults.toml` | Opus | Concurrency reasoning |
| M-S1 | Rust implementations of the apps, from spec and guide only | Sonnet, context-free, one agent per app | Their friction is data; a stronger or informed model would hide it |
| M-S2 | Edge generators, one per S value; seed-data generators | Sonnet | Volume, checked by round trip |
| M-S3 | Changelog classification | Sonnet, audited by Opus | Volume |
| M-S4 | Regression tests for every fixed defect | Sonnet | Mechanical |
| M-O5 | Round triage: root cause, severity, cross-family re-test | Opus | Judgement |
| M-FX | Fixes | the module's author model | Context |
| M-H | Hold-out apps: spec by context-free Opus, both sides written by context-free agents | Opus + Sonnet | Independence from everything seen during development |
| M-F2 | Per-round novelty review; redesign decisions; stop-condition sign-off | **Fable** | Rethinking, not executing |

**Fit with the cadence**
- All Ruby work (M-O1, M-O2, the Ruby interpreter, changelog mining) and all spec work needs no Rust build. It is scheduled during no-compile stretches from Phase 0 onward.
- `loco-orm-corpus` compiles only in verify passes.
- Rounds run in V5, under the single build permit.

### 5A.10 Scripts and files

| Path | Role |
|---|---|
| `maturity/taxonomy.toml`, `applicability.toml` | The space |
| `maturity/faults.toml`, `round.toml`, `bug-classes.toml` | Scenario list, round size, mined classes |
| `maturity/bugs.jsonl`, `friction.jsonl`, `regressions/` | Defect log, usability findings, shrunk cases |
| `scripts/orm/taxonomy_features.py` | Regenerates axis F from the API index |
| `scripts/orm/coverage.py` | KPI 12 |
| `loco-orm-corpus/scripts/corpus_diff.py` | KPI 13 |
| `scripts/orm/round.sh`, `curve.py` | Runs a round; KPIs 14 to 16, residual estimate |
| `E/state/maturity/{coverage.json, curve.jsonl, round-N/}` | Results, committed after each round |

`ratchet.py` additionally fails if:
- the taxonomy shrinks;
- `round.toml` changes after it is frozen;
- a `bugs.jsonl` line is edited or removed;
- a regression case is deleted.

### 5A.11 Risks added

| Risk | Trigger | Response |
|---|---|---|
| Ruby and Rust app sides diverge by mistake, drowning real defects | More than half of a round's differences classified as Ruby-side or spec errors | Opus rewrites that app's spec with tighter step definitions before the next round |
| Pairwise coverage target unreachable because of applicability gaps | Applicable-pair count shrinks by more than 20% through `applicability.toml` | Fable audits the exclusions |
| Fault proxy itself is flaky | A scenario's outcome differs between two runs with the same seed | The scenario is quarantined and counted as failing until made deterministic |
| MySQL unavailable | No server at round time | Axis D reports MySQL cells as "not measured"; KPI 12 is published with and without them |
| Residual estimate undefined | m = 0 | Round not clean; add cross-instrument overlap (for example, run corpus steps under the metamorphic checks) |
| Instruments saturate while defects remain | Hold-out apps or reviewers find S1/S2 defects after two clean rounds | Clean-round counter resets; the finding's class becomes a new taxonomy value and instrument |

## 6. KPI machinery

All under `L/scripts/orm/`. Outputs go to `E/state/`.

| Script | Produces |
|---|---|
| `verify.sh N` | Runs the tiers; writes `state/verify/N/{check.json, clippy.txt, tests-<suite>-<dialect>.txt, perturb.txt, summary.json}` |
| `kpi.py` | Joins manifest and results; writes `state/KPI.md` (the owner's 12 rows with current values) and appends `state/kpi-history.jsonl` |
| `ratchet.py` | Fails if any (area, dialect) pass count dropped, if n/a grew without matching decision ids, if `reasons.toml`, `mappings.toml`, traces or guard scripts changed without a decision id, or if the API index changed without one |
| `api_scan.py` | From rustdoc JSON (nightly, as `L/xtask/src/agent_skill.rs` already does): fails on `sea_query`, `sea_orm`, `sqlx` types outside `raw`, on `dyn Any`/`TypeId`, on `&str`/`String` in column, table or relation positions, on `Deref` impls for relation types, and on verb-table violations |
| `banned.sh` | Grep for `task_local!`, `thread_local!`, static connections, `Expr::cust` and `Alias::new` outside `render/`; the D3824 exception covers exactly two declarations in `src/exec.rs` |
| `guide_cov.py` | Checks `guide-coverage.toml`: every frozen Rails-guide heading maps to a Loco guide anchor or a closed-reason n/a, and anchors exist. Source guides: basics, migrations, validations, callbacks, associations, querying, composite keys, multiple databases (`X/rails/guides/source/`). |
| `features.py` | Checks `features.toml`: each of the 33 features (`E/CRITERIA.md` §13) names passing tests and a guide anchor |
| `mutants.sh` | Runs the sampled shard and writes the score |
| `eval.sh` | Compiles and runs the fresh-agent solutions against hidden tests |

## 7. State files and resuming

| File | Content |
|---|---|
| `E/PLAN.md` | This document. Changed only by a re-plan (§9), with a decision id. |
| `E/state/STATE.json` | `phase`, `wave`, `cycle`, `step` (design/stretch/verify/fix/gate), per-unit status (pending/assigned/written/merged/verified) with owner model and file list, `parked` flag, fix-round counters, `last_green` SHA, batch-size setting, open decisions, probe results (Docker, MySQL, `pg` gem, lld) |
| `E/state/LEDGER.md` | Append-only: timestamp, action, commit SHA |
| `E/state/DECISIONS.md` | Numbered decisions with rationale; every API change, n/a reason change, divergence and guard change |
| `E/state/KPI.md`, `kpi-history.jsonl` | Dashboard and history |
| `E/state/verify/N/` | Raw verify output |
| `loco-orm/SPEC.md`, `loco-orm/docs/guide/` | Contract and guide |

**Resume protocol for a fresh coordinator**
1. Read `PLAN.md`, then `STATE.json`, then the last 50 ledger lines.
2. Run `scripts/orm/bootstrap.sh`. It writes the cargo config, creates or parks the target dir according to `STATE.parked`, starts Postgres, checks toolchains, and reinstalls gate tools only if the next step is a gate.
3. Continue at `STATE.step`.
   - A unit marked `assigned` with no commit is re-assigned.
   - A verify that was interrupted is re-run from V0.

`STATE.json` and the ledger are committed and pushed after every unit merge and around every verify.

## 8. Review structure

**At every gate, three context-free Opus reviewers.** Each sees only the API index, guide and source, not the conversation:
1. **Typing and Ruby-idiom hunter.** Looks for runtime typing, stringly APIs, nil-style returns, hidden state, and method pairs that mimic `save`/`save!`.
2. **Rails-veteran DX reviewer.** Reads the guide as a Rails developer and reports where a concept is missing, renamed without reason, or more verbose than it needs to be.
3. **Layering reviewer.** Looks for ball-of-mud symptoms: cross-module reach, duplicated concepts, leaked internals.

Findings are must-fix or note. The gate needs zero open must-fix items.

**Fable coherence review.** After the three, Fable reads the index, guide and decision log, and returns a must-fix list.

**Guard review.** Guard scripts and the oracle harness are reviewed once by a context-free Opus reviewer before G0. Later changes go through `ratchet.py`.

**Owner.** Sees `KPI.md` and the API card. Nothing else is asked of them.

## 9. Risks and re-plan triggers

| Risk | Trigger | Response |
|---|---|---|
| Rails suite will not run here | G0 no-go | Stop and report (§2) |
| Type proofs fail | G1 fallbacks; two or more | Fable re-plans the API |
| sea-query's closed `Expr` or rendering bugs block conformance | G2: more than 10% need `cust` or a patch | Fable re-plans toward an owned renderer |
| Blind writing produces unfixable volume | An implementation unit exceeds 6 fix rounds, or a port batch has more than 40% of files failing twice in a row | Halve unit and batch sizes. If it repeats, allow one compile check mid-stretch per implementation unit, and log it. |
| n/a share makes the anchor hollow | Applicable share under 25% in any area after audit | Fable reviews scope: which excluded features should exist in typed form |
| Triage is unreliable | Audit disagreement above 5% | Re-triage the area with corrected guidance, then re-audit |
| Disk | Under 4 GB free | `cargo clean`, rebuild |
| MySQL never measurable | No Docker and no CI at G5 | KPI 2 shows "not measured"; MySQL is documented as rendering-verified only |
| Trace volume too large to commit | Over 100 MB compressed (measured at G0) | Commit in-scope areas only, gzip per file |
| `pg` gem cannot be built | Phase-0 probe | Postgres compared against SQLite traces, flagged |
| Guard tampering or drift | Any `ratchet.py` failure on a guarded path | Revert, then investigate before continuing |
| Owner picks non-default API forks late | After G1 | Rename-only forks are applied mechanically by Sonnet; structural forks are accepted only before W3 starts |

**Not approximable:** production exposure. The crate ships as `0.x` preview. The first dogfood is Loco's own starter, golden apps and `examples/demo`, in W6.

## 10. First concrete steps for the coordinator

1. Commit this file as `E/PLAN.md`. Create `E/state/` with `STATE.json` (phase 0, step C0), an empty `LEDGER.md`, and `DECISIONS.md` seeded with D1–D10. Push.
2. Free disk: `cargo clean` in `L/`, `rm -rf S/orm-bench/target*`. Record `df` in the ledger.
3. Write `scripts/orm/{bootstrap.sh, cargo.sh, park.sh, disk.sh}` and run bootstrap.
4. Probe and record in `STATE.json`:
   - (a) `pg_ctlcluster 16 main start`, then create role and database `orm_test`.
   - (b) Start `dockerd` and `docker pull mysql:8.4`. Docker was up earlier in this sandbox and hit Docker Hub rate limits (`S/baseline/REPORT.md`).
   - (c) `apt-get install -y libpq-dev`, then `gem install pg`.
   - (d) Fetch the Rails tag `v8.1.4.1`.
   - (e) Link a hello-world with lld.
5. Spawn in parallel:
   - Opus O1: oracle harness, Arel first, then one AR file end to end (`finder_test.rb`), then all in-scope files.
   - Opus O2: guard scripts.
   - Fable F1: the spec. Inputs:
     - `E/DECISION.md`, this plan §1.4–1.5, `E/BRIEF.md`.
     - The Rails guides in the pinned checkout.
     - `X/rust-framework/docs/` if still present. If not, the facts are in `E/laravel/REPORT.md`.
     - `R/sea-query-1.0.2/src`, `L/src/schema.rs`, `L/skills/loco/doctrine.md`.
6. When F1 lands: commit and freeze `SPEC.md`. Then spawn in parallel:
   - Fable F2: kernel, macros, proofs. Parked target, no builds.
   - Sonnet T1: triage of all manifest rows, 8 agents, one shard each.
   - Sonnet O3: skeletons and constants.
   - Opus P1: API card.
7. When F2 lands: unpark, run verify 1 (V0–V4), then fix rounds with Fable holding the build permit.
8. Run Opus T2 (triage audit) and the three reviewers. Evaluate G1. Send the owner `KPI.md` and the API card.
9. Start cycle 2: design for W1 and W4. Stretch: Opus I1 ∥ Opus I4 in worktrees ∥ Opus PP for Arel.

If the owner enables the scripted Workflow tool, use it for the T1 and MP fan-outs: one deterministic agent per manifest shard. Otherwise spawn them in groups of 8.

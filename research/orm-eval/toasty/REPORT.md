# Toasty: design report

**Setup**
- Clone: `ext/toasty` at HEAD `02c8619d9f5995258be6bccf214ba03c2dab80d1`. This is 0.11.0 plus `[Unreleased]` changes (`crates/toasty/CHANGELOG.md:8-10`), used as a **path dependency**, not the crates.io release.
- Toolchain 1.98. SQLite driver.
- `<T>` = the clone, `$C` = `$BENCH/toasty`.
- Build-time measurements: **skipped per maintainer.**

## 1. What the user writes per table

- **One type in one file per table.** A `#[derive(toasty::Model)]` struct in `$C/src/models.rs`, which holds both models in 48 lines (§12).
  - Relations are fields on the struct: `#[has_many] posts: toasty::Deferred<Vec<Post>>`, and `#[index] user_id: i64` plus `#[belongs_to] user: toasty::Deferred<User>`.
- **The derive generates:**
  - the query, create and update builders and the field-path struct (`<T>/crates/toasty-macros/src/model/expand/model.rs:138-146`);
  - the `Load` impl that decodes rows (`model.rs:131-133`, `:557-600`);
  - `get_by_*` / `filter_by_*` methods, only for indexed access patterns (`<T>/README.md:107-108`).
- Models are registered with `toasty::models!(bench_toasty::*)` (`$C/src/main.rs:14`).
- **Migration SQL is generated from the models.**
  - The CLI was built into `$C/.cli/bin/toasty`. I ran `migrate generate --flavor sqlite --name initial --bin bench-toasty`.
  - It wrote `$C/toasty/migrations/0000_initial.sql`, `snapshots/0000_snapshot.toml` and `history.toml`.
  - These are embedded with `toasty::embed_migrations!()` (`$C/src/scenario.rs:10`).
- **The DDL loses information from the model.**
  - `#[default(0)] votes` gets no `DEFAULT`.
  - `belongs_to` gets no FK constraint.
  - Timestamps are stored as `TEXT` (all three seen in `0000_initial.sql`; roadmap items #642 and #366, `<T>/docs/dev/roadmap.md:30,32`).

## 2. Compile-time vs runtime checks (probe outputs in `$C/probes/out/`)

| Probe | Attempt | Result |
|---|---|---|
| p1 | `votes().gt("10")` | Fails to compile: `error[E0277]: the trait bound \`&str: IntoExpr<i64>\` is not satisfied` (24 lines) |
| p2 | `Post::fields().subject()` | Fails to compile: `error[E0599]: no method named \`subject\` found for struct \`models::_::PostFields<__Origin, __Target>\` in the current scope` (8 lines) |
| p3 | `Post::filter(User::fields().email().eq("a@x.test"))` | **Compiles and runs silently wrong**: `rows=0`. SQL: `... FROM "posts" AS tbl_0_0 WHERE tbl_0_0."user_id" = ?1;` (2-line output) |
| p4 | create with no `title` | Runtime error: `Error: validation failed: insert missing non-nullable field \`title\` in model \`Post\`` (1 line; raised at `<T>/crates/toasty/src/engine/lower/insert.rs:374`). Acknowledged in `<T>/docs/dev/design/static-assertions-create-macro.md:3-6` |
| p5 | `post.user.get()` on an unloaded relation | Runtime panic: `panicked at probes/p5.rs:7:30: deferred field not loaded` (`<T>/crates/toasty/src/schema/deferred.rs:56-57`) |
| p6 | `update!(p { title: Option::<String>::None })` | Fails to compile: `error[E0277]: the trait bound \`Option<std::string::String>: Assign<std::string::String>\` is not satisfied` (32 lines) |
| p6b | `.title(Option::<String>::None)` on a create builder | Fails to compile: `...Option<std::string::String>: IntoExpr<std::string::String>` (27 lines). The docs say this works (`<T>/docs/guide/src/defining-models.md:265-268`) |
| p7 | `published_at().gt(5)` | Fails to compile: `error[E0277]: the trait bound \`{integer}: IntoExpr<Option<toasty::stmt::Timestamp>>\` is not satisfied` (26 lines) |

Why p3 compiles: the filter type does not record which model it belongs to.
- `Query::filter(self, filter: Expr<bool>)` takes any `Expr<bool>` (`<T>/crates/toasty/src/stmt/query.rs:139`).
- `Expr<T>` is just an untyped `stmt::Expr` plus a `PhantomData` (`stmt/expr.rs:20-23`).
- `build_filter` drops the field's origin model (`stmt/path.rs:133-138`).
- A core path is a `ModelId` root plus a field *index* (`<T>/crates/toasty-core/src/stmt/path.rs:66-86`). User field 1 (`email`) therefore turns into Post field 1 (`user_id`).
- The exact lowering line is unverified.

## 3. Relations

- **Declaration.** The fields shown in §1; the FK column name was inferred automatically.
- **Eager loading.**
  - `.include(User::fields().posts())` (`$C/src/scenario.rs:79,92`) runs one query per relation level: 2 SELECTs per direction (`out.json` → `sql.eager`).
  - The children query batches the parent keys: `WHERE EXISTS (SELECT ?3 AS column1 FROM (VALUES (?1), (?2)) AS tbl_1_0 WHERE tbl_1_0.column1 = tbl_0_0."user_id")`.
  - Nested includes appear in tests (`<T>/crates/toasty-driver-integration-suite/src/tests/relation_preload.rs:514`, `.include(User::fields().todos().steps())`). I did not run them.
- **Unloaded access.** `Deferred::get()` calls `.expect("deferred field not loaded")` and panics (`deferred.rs:56-57`; probe p5). The guide describes `.get()` as reading in-memory data (`<T>/docs/guide/src/preloading-associations.md:12`).

## 4. Connection

- **Passed explicitly.** `exec(self, executor: &mut dyn Executor)` (`query.rs:508`; `<T>/crates/toasty/src/sql.rs:233`).
- `Db` and `Transaction` are both executors. `Db` is `Clone` (`<T>/crates/toasty/src/db.rs:48`) and wraps a pool (`db/pool.rs:174`).
- Each pooled connection is owned by a tokio task, reached over mpsc with a oneshot reply (`db/connection_task.rs:1-9`).
- `transaction()` needs `&mut Db` (`db/tx.rs:178`). Dropping an uncommitted transaction sends a fire-and-forget rollback (`tx.rs:219-241`).

## 5. Writes

- **Create.**
  - `toasty::create!(User {..}).exec(db)` (`scenario.rs:22-24`).
  - Through a relation: `create!(in alice.posts() {..})` (`scenario.rs:28-32`).
  - Bulk: `Post::create_many().item(..)` (`$C/src/bin/bench.rs` seed; `<T>/docs/guide/src/batch-operations.md:186-206`).
  - Inserts use `VALUES (NULL, ...) RETURNING "id"` (`out.json` → `sql.txn`).
- **Update.**
  - `toasty::update!(post { title: "A1-edited" })` (`scenario.rs:72`) produces `UPDATE "posts" AS tbl_0_0 SET "title" = ?1, "updated_at" = ?2 WHERE "id" = ?3;` (`out.json` → `sql.update`).
  - Only the fields you set are written, plus `#[auto] updated_at`; the guide says the statement "includes only the fields you set" (`updating-records.md:435`).
  - This comes from what you pass to the builder; struct-level dirty tracking is unverified.
- **Delete.** `Post::filter(..).delete()` (`scenario.rs:153`).

## 6. Row decoding path

1. The rusqlite `Row` value is converted to `toasty_core::stmt::Value`, keyed by `stmt::Type` (`<T>/crates/toasty-driver-sqlite/src/value.rs:22-35`; called per row at `lib.rs:392-397`).
2. Rows are collected into a `ValueStream` inside an `ExecResponse` (`lib.rs:411`).
3. The generated `Load::load(value: stmt::Value)` (`<T>/crates/toasty/src/schema/load.rs:14`; `model.rs:131-133`) takes apart a `Value::Record` by position: `<Ty as Load>::load(record[i].take())` (`model.rs:572-574`).

So every row goes through a dynamic `Value`/`Record`. Lookups are positional, not string-keyed.

## 7. Dynamic representations on the hot path

- **Value enum.** The `stmt::Value` enum is used for every cell and parameter (`toasty-core/src/stmt/value.rs:36`).
- **dyn dispatch.**
  - `&mut dyn Executor` (`query.rs:508`)
  - `Box<dyn Driver>` (`db/pool.rs:174`, `db/connect.rs:10`)
  - `Box<dyn Connection>` (`connection_task.rs:99,134`)
- **Runtime planning.** Typed queries become an untyped AST (`expr.rs:20-23`), which is lowered and planned at runtime (`engine/lower/*`). Plan caching is a roadmap item (#266, `roadmap.md:71`), so no cache exists yet (unverified beyond the roadmap).
- **Channel hop.** Every operation crosses an mpsc channel to the connection task (`connection_task.rs:103`).
- **SQL noise.** Each column is aliased `columnN`, and unfiltered queries bind `WHERE ?1` (`out.json` → `sql.paginate`).

## 8. Migrations, async, backends

### Migrations
- Snapshot diff, then SQL files, embedded and applied with `MigrationSet::apply` (`<T>/crates/toasty/src/migration/embed.rs:56`).
- `apply` calls `conn.apply_migration` directly, so the DDL emits no `toasty::query` event (`out.json` → `sql.migrate = []`).
- `push_schema()` is available for tests (`$C/src/lib.rs`).
- CLI commands include `migrate drop` and `migrate reset` (`<T>/docs/guide/src/schema-management.md:56-57`). I found no down migrations (grep only).

### Async and backends
- Async only, on tokio.
- Backends: SQLite/Turso, PostgreSQL, MySQL/MariaDB and DynamoDB (`<T>/README.md:33,102-103`).

### Effect of DynamoDB/NoSQL on the query API
- **README policy.** Generated query methods cover only indexed patterns. On SQL backends, "Toasty might allow arbitrary additional query constraints"; on NoSQL, "only constraints that the specific target database can execute" (`README.md:107-113`).
- **SQL backends accept arbitrary filters and ordering.** `filter(any Expr<bool>)`, `order_by`, `limit`, `offset` and `paginate` all work on unindexed columns. My scenario filters on `votes`/`published_at` and orders by `published_at` (`scenario.rs:56-63`). The result `["B1","A2"]` is correct.
- **Limits are enforced at runtime by each driver, not in the types.** On DynamoDB (`<T>/docs/guide/src/dynamodb.md:80-85`):
  - no LIKE (`.like()` panics in the driver, `filtering-with-expressions.md:436-438`);
  - no `!=` on the primary key;
  - no backward pagination;
  - no ORDER BY on a full scan;
  - no interactive transactions and no migrations;
  - no auto-increment, UUID v7 instead (`dynamodb.md:171`);
  - `#[unique]` is emulated with an index table plus TransactWriteItems, and there are no composite uniques (`dynamodb.md:183-207`).
- **Tests are gated by capability.** For example `#[driver_test(requires(backward_pagination))]` (`crud_composite_key_pagination.rs:340`); 363 `driver_test` attributes carry `requires`/`skip`.

### Stability
- The README and guide state no stability guarantee (grep for experimental/stable/production found only Turso's own flags).
- 12 releases between 0.2.0 on 2026-03-30 (`CHANGELOG.md:393`) and 0.11.0 on 2026-09-24 (`:10`).
- `grep -ci breaking crates/toasty/CHANGELOG.md` → 23.
- The roadmap is "work the maintainers have accepted as worth doing", not a statement of what is missing (`roadmap.md:3-5`).

## 9. Size

- **Lines of Rust** (`find <T>/crates/<dir> -name '*.rs' | xargs cat | wc -l`):

  | Crate | Lines |
  |---|---|
  | toasty | 45,473 |
  | toasty-core | 40,425 |
  | toasty-macros | 13,463 |
  | toasty-sql | 11,224 |
  | toasty-driver-sqlite | 1,066 |
  | **Total** | **111,651** |

  Not counted: the CLI, the other drivers and the test suite.
- **Proc-macro crates:** `toasty-macros` and `toasty-driver-integration-suite-macros` (`grep -l 'proc-macro *= *true' crates/*/Cargo.toml`).
- **Cargo.lock:** 444 packages (`grep -c '^name = ' $C/Cargo.lock`).

## 10. Tests

- **Counts.**
  - `grep -rE '#\[driver_test' <T>/crates/toasty-driver-integration-suite/src/tests | wc -l` → 936; each runs once per backend.
  - `grep -rE '#\[(tokio::)?test' <T>/crates | wc -l` → 1641.
- **CI** (`<T>/.github/workflows/ci.yml`) runs against:
  - SQLite, plus sqlcipher and doc tests (164-184)
  - `mysql:26` (188-217)
  - a MariaDB matrix (221-248)
  - `postgres:19` including TLS (252-291)
  - Postgres over a unix socket (295-317)
  - `amazon/dynamodb-local` with `--test-threads 1` (321-336)
  - Turso (340-357)

## 11. Friction hit

1. **No GROUP BY or aggregates.** The grouped count used raw `toasty::sql::query`, with `Value::Record` matched by hand (`scenario.rs:104-120`; `raw-sql.md:28-49`).
2. **Migration bootstrap.** I had to hand-write `toasty/history.toml` (`version = 1, migrations = []`) before `embed_migrations!()` would compile ("missing field `migrations`"). The CLI needs `--bin` when the package has several binaries.
3. **SQL tracing gaps.**
   - Migration DDL and BEGIN/COMMIT/ROLLBACK bypass the `toasty::query` event (`toasty-driver-sqlite/src/lib.rs:433-447`).
   - `sql.txn` only shows my `beginning transaction` marker (`tx.rs:147`).
   - The drop-rollback is fire-and-forget, so no rollback marker appears.
4. **`&mut Db` reborrows.** Calls need explicit `&mut *db` reborrows. A closure-based timing harness failed with `error: captured variable cannot escape \`FnMut\` closure body`, so I used an inline macro.
5. **Doc gap.** `Option<String>` setters don't compile, contrary to the guide (p6b).
6. **Silent wrong query** (p3).
7. **Not expressible natively:** a grouped count. `Page` has no total, so I ran a separate `count()` (`scenario.rs:129`).

## 12. LOC

`wc -l src/scenario.rs src/models.rs` → 156 + 48 = 204.

## 13. Feature matrix vs ActiveRecord

| Feature | Toasty |
|---|---|
| belongs_to | yes: `#[belongs_to]` (`belongs-to.md:3-4`) |
| has_one | yes (`has-one.md`) |
| has_many | yes (`has-many.md`) |
| has_many :through | yes, read-only: `#[has_many(via = memberships.group)]` (`many-to-many.md:10,30`) |
| many-to-many | yes, through a join model (`many-to-many.md:15`) |
| polymorphic | no: roadmap with a design doc only (`roadmap.md:87`) |
| self-referential | yes: tests `relation_belongs_to_self_referential.rs:5` and `relation_many_to_many.rs:251` |
| nested eager loading | yes in tests (`relation_preload.rs:514`), unverified by me; filtering inside an include is roadmap (`roadmap.md:89`) |
| scopes | partial: relation-scoped queries (`has-many.md:233`); no named reusable scopes found (grep, unverified) |
| validations | no (grep found none; unverified) |
| callbacks/hooks | no (grep found none; unverified) |
| enums | yes: `#[derive(toasty::Embed)]` enums (`embedded-types.md:283-285`) |
| auto timestamps | yes: `#[auto]` (`field-options.md:178-194`; visible in `out.json`) |
| soft delete | no: roadmap #462 |
| optimistic locking | yes: `#[version]` (`concurrency-control.md:4-9`) |
| upsert | yes: `upsert_by_*` (`upserting-records.md:10`) |
| bulk insert | yes: `create_many` (`batch-operations.md:186`; used in the bench seed) |
| find_each batch iteration | partial: cursor `paginate` only (`sorting-limits-and-pagination.md:191`); streaming is roadmap #324 |
| pagination | yes: `limit`/`offset` (`query.rs:279,307`) and cursor pages |
| aggregates | partial: `count()` only (`query.rs:533`); no sum/avg/group/having pub fns in `query.rs` (grep) |
| subqueries | partial: `.any()` on associations becomes `IN (SELECT ...)` (`filtering-with-expressions.md:24,546`); general subquery comparisons are roadmap |
| typed joined select | partial: `.select()` returns field or tuple projections (`querying-records.md:209-215`); joined-column projection via relations is mentioned at `has-one.md:386`, not tested by me |
| raw SQL with typed decode | partial: raw SQL returns dynamic `Vec<Value>` (`raw-sql.md:28-49`) |
| nested transactions / savepoints | yes (`transactions.md:162-165`) |
| JSON columns | yes: `toasty::Json<T>` (`json-encoding.md:3`) |
| UUID keys | yes (`keys-and-auto-generation.md:81-95`) |
| composite keys | yes (`keys-and-auto-generation.md:249-252`); "full support across drivers" is still roadmap (`roadmap.md:22`) |
| counter cache | no (grep found nothing) |
| dirty tracking | partial: updates write the fields given to `update!` (§5); no struct-level tracking (unverified) |
| migrations with DSL and rollback | partial: generated from models, no DSL; `migrate drop`/`reset` exist, no down migrations found |
| multiple databases | yes by construction: separate `Db` instances (inference) |
| read replicas | no (no "replica" anywhere in the guide) |
| pool configuration | yes: `max_pool_size`, `pool_wait_timeout` (`database-setup.md:106-120`; `db/builder.rs:96`) |

## 14. Reliability evidence

### Bug-fix volume (last 12 months)
- `git log --since=2025-12-02 --format=%s | grep -ciE 'fix|bug'` → **153** of 762 commits (`git log --since=2025-12-02 --oneline | wc -l`).
- Recent examples:
  - "fix(engine): keep non-equality predicates in belongs_to subquery instead of dropping them (#1358)"
  - "keep ordering filters inside belongs_to subqueries (#1356)"
  - "fix(sqlite): store auto-increment integer keys at their full width (#1339)"
- The first two are silent wrong-result bugs.
- CHANGELOG: **67** entries under `### Fixed`, in 10 Fixed sections, all within 2026 (counted with an awk script over `crates/toasty/CHANGELOG.md`).

### Correctness markers
Command: `grep -rEo '<pat>' crates/{toasty,toasty-core,toasty-macros,toasty-sql,toasty-driver-sqlite}/src | wc -l`. These counts include test modules.

| Marker | Count |
|---|---|
| `todo!(` | 199 (toasty 105, core 49, macros 10, sql 29, sqlite 6) |
| `unimplemented!(` | 3 |
| `panic!(` | 255 |
| `unreachable!(` | 88 |
| `.unwrap()` | 334 |
| FIXME/XXX/HACK | 1 |
| TODO | 51 |

`todo!()` calls sit in public-facing types, for example:
- `stmt/query.rs:115` `todo!("stmt={stmt:#?}")`
- `stmt/create_many.rs:128`
- `stmt/association.rs:161,209`
- `engine/exec/nested_merge.rs:299,421`

Whether these are reachable is unverified. Reachable by design: `Deferred::get` panics (`deferred.rs:56-57`) and `.like()` panics on DynamoDB.

### Backends in CI
Real services for every backend (§10). Behaviour is tested per backend through `#[driver_test]` with capability gates (e.g. `crud_composite_key_pagination.rs:340`).

### Bugs I hit
- **Silent wrong SQL (p3).** Repro: `$C/probes/p3.rs`. `Post::filter(User::fields().email().eq("a@x.test"))` yields `WHERE tbl_0_0."user_id" = ?1` and 0 rows, with no error.
- **Runtime panic (p5)** on an unloaded relation.
- **Runtime-only missing-field error (p4).**
- **Doc/behaviour mismatch (p6b).**

## Benchmark (`$C/bench.json`; release build, WAL + synchronous=NORMAL, median of 5 runs, µs/op)

| Op | Median µs/op |
|---|---|
| b1 find post by pk | 20.1 |
| b2 list 100 posts | 320.8 |
| b3 insert one post | 108.2 |
| b4 update one column | 80.7 |
| b5 eager-load 100 users with posts | 92,823 |
| extra: b5 with only the 1,000 seeded posts | 5,074 |

- b5 ran with 26,000 posts in the table, because b3's 5 × 5,000 inserts all go to user 1 (`posts_in_table_during_b5`).
- The raw per-run values are in `bench.json` → `runs`. Run-to-run variance is high (for example b4 40–123 µs in the first run), probably because other agents' builds shared the 4 cores.
- b4 also writes `updated_at` (§5).

## Summary (10 lines)

Same as the 10-line summary at the top of this message.

## 10-line summary

1. One `#[derive(toasty::Model)]` struct per table is the source of truth; the CLI generates migration SQL from it, but the DDL has no FK constraints and no DB defaults.
2. All 10 scenario operations ran. The grouped count needed raw SQL, which returns dynamic `Vec<Value>`, because there is no GROUP BY/SUM/AVG API.
3. Typing is strong for column names, value types and nullability: p1, p2, p6, p6b and p7 fail to compile.
4. Correctness bug: a filter on another model's field compiles and silently runs the wrong SQL (p3, `WHERE user_id = ?` instead of a join, 0 rows).
5. Two runtime-only checks: a missing required field is a runtime error (p4), and reading an unloaded relation panics (p5).
6. Updates write only the fields you set plus `updated_at`. Eager loading is one batched query per relation. Pagination is keyset (cursor) based.
7. Bench (µs/op): b1 20.1, b2 320.8, b3 108.2, b4 80.7, b5 92,823. With the b3 rows removed, b5 is 5,074, still slow for 100 users and 1,000 posts.
8. Every row passes through a dynamic `stmt::Value::Record`, a runtime lowering/planning step, `dyn` executor/driver dispatch and an mpsc hop to a connection task.
9. Features are broad: has_many via, self-referential relations, upsert, `#[version]` optimistic locking, savepoints, JSON, UUID and composite keys. Missing: aggregates, polymorphic associations, validations, callbacks, soft delete, typed raw SQL.
10. It is pre-1.0 (0.2 → 0.11 in about 6 months, 23 "breaking" mentions), with 153 fix/bug commit subjects in the last 12 months, 199 `todo!()` and 255 `panic!()` in its core crates, and recent fixes for queries that silently dropped predicates. It does not yet meet the "no bugs" bar.

**Unverified items**
- The exact lowering line that ignores a filter path's root model (p3). The cause is inferred from the code structure and the SQL produced.
- No statement or plan cache, and no struct-level dirty tracking: I didn't see them in what I read, but didn't fully confirm.
- Nested preloading: I only saw it in tests (`relation_preload.rs:514`) and did not run it.
- Absence of validations, callbacks, counter cache, read replicas, named scopes and down migrations: based on grep only.
- Whether the `todo!()` sites are reachable from public API.
- "Multiple databases = multiple `Db` instances" is my inference.

**Other notes**
- Build times were not measured at all, so per the maintainer's change that section just says "skipped per maintainer".
- b5's payload is inflated: b3 runs 5 × 5,000 inserts into user 1, so 26,000 posts exist during b5 (recorded in `bench.json`). I added `extra_b5_clean_1000_posts` (b5 re-run after deleting those rows) so the ORMs can be compared fairly. Other ORMs' benches likely have the same artifact.
- The roadmap describes itself as accepted work, not a list of what is missing (`docs/dev/roadmap.md:3-5`). Some listed items (many-to-many, upsert, bulk insert, nested preload) already exist. I only call something missing where the code or DDL shows it.

---

# Toasty: design report

**Setup**
- Clone: `ext/toasty` at HEAD `02c8619d9f5995258be6bccf214ba03c2dab80d1`. This is 0.11.0 plus `[Unreleased]` changes (`crates/toasty/CHANGELOG.md:8-10`), used as a **path dependency**, not the crates.io release.
- Toolchain 1.98. SQLite driver.
- `<T>` = the clone, `$C` = `$BENCH/toasty`.
- Build-time measurements: **skipped per maintainer.**

## 1. What the user writes per table

- **One type in one file per table.** A `#[derive(toasty::Model)]` struct in `$C/src/models.rs`, which holds both models in 48 lines (§12).
  - Relations are fields on the struct: `#[has_many] posts: toasty::Deferred<Vec<Post>>`, and `#[index] user_id: i64` plus `#[belongs_to] user: toasty::Deferred<User>`.
- **The derive generates:**
  - the query, create and update builders and the field-path struct (`<T>/crates/toasty-macros/src/model/expand/model.rs:138-146`);
  - the `Load` impl that decodes rows (`model.rs:131-133`, `:557-600`);
  - `get_by_*` / `filter_by_*` methods, only for indexed access patterns (`<T>/README.md:107-108`).
- Models are registered with `toasty::models!(bench_toasty::*)` (`$C/src/main.rs:14`).
- **Migration SQL is generated from the models.**
  - The CLI was built into `$C/.cli/bin/toasty`. I ran `migrate generate --flavor sqlite --name initial --bin bench-toasty`.
  - It wrote `$C/toasty/migrations/0000_initial.sql`, `snapshots/0000_snapshot.toml` and `history.toml`.
  - These are embedded with `toasty::embed_migrations!()` (`$C/src/scenario.rs:10`).
- **The DDL loses information from the model.**
  - `#[default(0)] votes` gets no `DEFAULT`.
  - `belongs_to` gets no FK constraint.
  - Timestamps are stored as `TEXT` (all three seen in `0000_initial.sql`; roadmap items #642 and #366, `<T>/docs/dev/roadmap.md:30,32`).

## 2. Compile-time vs runtime checks (probe outputs in `$C/probes/out/`)

| Probe | Attempt | Result |
|---|---|---|
| p1 | `votes().gt("10")` | Fails to compile: `error[E0277]: the trait bound \`&str: IntoExpr<i64>\` is not satisfied` (24 lines) |
| p2 | `Post::fields().subject()` | Fails to compile: `error[E0599]: no method named \`subject\` found for struct \`models::_::PostFields<__Origin, __Target>\` in the current scope` (8 lines) |
| p3 | `Post::filter(User::fields().email().eq("a@x.test"))` | **Compiles and runs silently wrong**: `rows=0`. SQL: `... FROM "posts" AS tbl_0_0 WHERE tbl_0_0."user_id" = ?1;` (2-line output) |
| p4 | create with no `title` | Runtime error: `Error: validation failed: insert missing non-nullable field \`title\` in model \`Post\`` (1 line; raised at `<T>/crates/toasty/src/engine/lower/insert.rs:374`). Acknowledged in `<T>/docs/dev/design/static-assertions-create-macro.md:3-6` |
| p5 | `post.user.get()` on an unloaded relation | Runtime panic: `panicked at probes/p5.rs:7:30: deferred field not loaded` (`<T>/crates/toasty/src/schema/deferred.rs:56-57`) |
| p6 | `update!(p { title: Option::<String>::None })` | Fails to compile: `error[E0277]: the trait bound \`Option<std::string::String>: Assign<std::string::String>\` is not satisfied` (32 lines) |
| p6b | `.title(Option::<String>::None)` on a create builder | Fails to compile: `...Option<std::string::String>: IntoExpr<std::string::String>` (27 lines). The docs say this works (`<T>/docs/guide/src/defining-models.md:265-268`) |
| p7 | `published_at().gt(5)` | Fails to compile: `error[E0277]: the trait bound \`{integer}: IntoExpr<Option<toasty::stmt::Timestamp>>\` is not satisfied` (26 lines) |

Why p3 compiles: the filter type does not record which model it belongs to.
- `Query::filter(self, filter: Expr<bool>)` takes any `Expr<bool>` (`<T>/crates/toasty/src/stmt/query.rs:139`).
- `Expr<T>` is just an untyped `stmt::Expr` plus a `PhantomData` (`stmt/expr.rs:20-23`).
- `build_filter` drops the field's origin model (`stmt/path.rs:133-138`).
- A core path is a `ModelId` root plus a field *index* (`<T>/crates/toasty-core/src/stmt/path.rs:66-86`). User field 1 (`email`) therefore turns into Post field 1 (`user_id`).
- The exact lowering line is unverified.

## 3. Relations

- **Declaration.** The fields shown in §1; the FK column name was inferred automatically.
- **Eager loading.**
  - `.include(User::fields().posts())` (`$C/src/scenario.rs:79,92`) runs one query per relation level: 2 SELECTs per direction (`out.json` → `sql.eager`).
  - The children query batches the parent keys: `WHERE EXISTS (SELECT ?3 AS column1 FROM (VALUES (?1), (?2)) AS tbl_1_0 WHERE tbl_1_0.column1 = tbl_0_0."user_id")`.
  - Nested includes appear in tests (`<T>/crates/toasty-driver-integration-suite/src/tests/relation_preload.rs:514`, `.include(User::fields().todos().steps())`). I did not run them.
- **Unloaded access.** `Deferred::get()` calls `.expect("deferred field not loaded")` and panics (`deferred.rs:56-57`; probe p5). The guide describes `.get()` as reading in-memory data (`<T>/docs/guide/src/preloading-associations.md:12`).

## 4. Connection

- **Passed explicitly.** `exec(self, executor: &mut dyn Executor)` (`query.rs:508`; `<T>/crates/toasty/src/sql.rs:233`).
- `Db` and `Transaction` are both executors. `Db` is `Clone` (`<T>/crates/toasty/src/db.rs:48`) and wraps a pool (`db/pool.rs:174`).
- Each pooled connection is owned by a tokio task, reached over mpsc with a oneshot reply (`db/connection_task.rs:1-9`).
- `transaction()` needs `&mut Db` (`db/tx.rs:178`). Dropping an uncommitted transaction sends a fire-and-forget rollback (`tx.rs:219-241`).

## 5. Writes

- **Create.**
  - `toasty::create!(User {..}).exec(db)` (`scenario.rs:22-24`).
  - Through a relation: `create!(in alice.posts() {..})` (`scenario.rs:28-32`).
  - Bulk: `Post::create_many().item(..)` (`$C/src/bin/bench.rs` seed; `<T>/docs/guide/src/batch-operations.md:186-206`).
  - Inserts use `VALUES (NULL, ...) RETURNING "id"` (`out.json` → `sql.txn`).
- **Update.**
  - `toasty::update!(post { title: "A1-edited" })` (`scenario.rs:72`) produces `UPDATE "posts" AS tbl_0_0 SET "title" = ?1, "updated_at" = ?2 WHERE "id" = ?3;` (`out.json` → `sql.update`).
  - Only the fields you set are written, plus `#[auto] updated_at`; the guide says the statement "includes only the fields you set" (`updating-records.md:435`).
  - This comes from what you pass to the builder; struct-level dirty tracking is unverified.
- **Delete.** `Post::filter(..).delete()` (`scenario.rs:153`).

## 6. Row decoding path

1. The rusqlite `Row` value is converted to `toasty_core::stmt::Value`, keyed by `stmt::Type` (`<T>/crates/toasty-driver-sqlite/src/value.rs:22-35`; called per row at `lib.rs:392-397`).
2. Rows are collected into a `ValueStream` inside an `ExecResponse` (`lib.rs:411`).
3. The generated `Load::load(value: stmt::Value)` (`<T>/crates/toasty/src/schema/load.rs:14`; `model.rs:131-133`) takes apart a `Value::Record` by position: `<Ty as Load>::load(record[i].take())` (`model.rs:572-574`).

So every row goes through a dynamic `Value`/`Record`. Lookups are positional, not string-keyed.

## 7. Dynamic representations on the hot path

- **Value enum.** The `stmt::Value` enum is used for every cell and parameter (`toasty-core/src/stmt/value.rs:36`).
- **dyn dispatch.**
  - `&mut dyn Executor` (`query.rs:508`)
  - `Box<dyn Driver>` (`db/pool.rs:174`, `db/connect.rs:10`)
  - `Box<dyn Connection>` (`connection_task.rs:99,134`)
- **Runtime planning.** Typed queries become an untyped AST (`expr.rs:20-23`), which is lowered and planned at runtime (`engine/lower/*`). Plan caching is a roadmap item (#266, `roadmap.md:71`), so no cache exists yet (unverified beyond the roadmap).
- **Channel hop.** Every operation crosses an mpsc channel to the connection task (`connection_task.rs:103`).
- **SQL noise.** Each column is aliased `columnN`, and unfiltered queries bind `WHERE ?1` (`out.json` → `sql.paginate`).

## 8. Migrations, async, backends

### Migrations
- Snapshot diff, then SQL files, embedded and applied with `MigrationSet::apply` (`<T>/crates/toasty/src/migration/embed.rs:56`).
- `apply` calls `conn.apply_migration` directly, so the DDL emits no `toasty::query` event (`out.json` → `sql.migrate = []`).
- `push_schema()` is available for tests (`$C/src/lib.rs`).
- CLI commands include `migrate drop` and `migrate reset` (`<T>/docs/guide/src/schema-management.md:56-57`). I found no down migrations (grep only).

### Async and backends
- Async only, on tokio.
- Backends: SQLite/Turso, PostgreSQL, MySQL/MariaDB and DynamoDB (`<T>/README.md:33,102-103`).

### Effect of DynamoDB/NoSQL on the query API
- **README policy.** Generated query methods cover only indexed patterns. On SQL backends, "Toasty might allow arbitrary additional query constraints"; on NoSQL, "only constraints that the specific target database can execute" (`README.md:107-113`).
- **SQL backends accept arbitrary filters and ordering.** `filter(any Expr<bool>)`, `order_by`, `limit`, `offset` and `paginate` all work on unindexed columns. My scenario filters on `votes`/`published_at` and orders by `published_at` (`scenario.rs:56-63`). The result `["B1","A2"]` is correct.
- **Limits are enforced at runtime by each driver, not in the types.** On DynamoDB (`<T>/docs/guide/src/dynamodb.md:80-85`):
  - no LIKE (`.like()` panics in the driver, `filtering-with-expressions.md:436-438`);
  - no `!=` on the primary key;
  - no backward pagination;
  - no ORDER BY on a full scan;
  - no interactive transactions and no migrations;
  - no auto-increment, UUID v7 instead (`dynamodb.md:171`);
  - `#[unique]` is emulated with an index table plus TransactWriteItems, and there are no composite uniques (`dynamodb.md:183-207`).
- **Tests are gated by capability.** For example `#[driver_test(requires(backward_pagination))]` (`crud_composite_key_pagination.rs:340`); 363 `driver_test` attributes carry `requires`/`skip`.

### Stability
- The README and guide state no stability guarantee (grep for experimental/stable/production found only Turso's own flags).
- 12 releases between 0.2.0 on 2026-03-30 (`CHANGELOG.md:393`) and 0.11.0 on 2026-09-24 (`:10`).
- `grep -ci breaking crates/toasty/CHANGELOG.md` → 23.
- The roadmap is "work the maintainers have accepted as worth doing", not a statement of what is missing (`roadmap.md:3-5`).

## 9. Size

- **Lines of Rust** (`find <T>/crates/<dir> -name '*.rs' | xargs cat | wc -l`):

  | Crate | Lines |
  |---|---|
  | toasty | 45,473 |
  | toasty-core | 40,425 |
  | toasty-macros | 13,463 |
  | toasty-sql | 11,224 |
  | toasty-driver-sqlite | 1,066 |
  | **Total** | **111,651** |

  Not counted: the CLI, the other drivers and the test suite.
- **Proc-macro crates:** `toasty-macros` and `toasty-driver-integration-suite-macros` (`grep -l 'proc-macro *= *true' crates/*/Cargo.toml`).
- **Cargo.lock:** 444 packages (`grep -c '^name = ' $C/Cargo.lock`).

## 10. Tests

- **Counts.**
  - `grep -rE '#\[driver_test' <T>/crates/toasty-driver-integration-suite/src/tests | wc -l` → 936; each runs once per backend.
  - `grep -rE '#\[(tokio::)?test' <T>/crates | wc -l` → 1641.
- **CI** (`<T>/.github/workflows/ci.yml`) runs against:
  - SQLite, plus sqlcipher and doc tests (164-184)
  - `mysql:26` (188-217)
  - a MariaDB matrix (221-248)
  - `postgres:19` including TLS (252-291)
  - Postgres over a unix socket (295-317)
  - `amazon/dynamodb-local` with `--test-threads 1` (321-336)
  - Turso (340-357)

## 11. Friction hit

1. **No GROUP BY or aggregates.** The grouped count used raw `toasty::sql::query`, with `Value::Record` matched by hand (`scenario.rs:104-120`; `raw-sql.md:28-49`).
2. **Migration bootstrap.** I had to hand-write `toasty/history.toml` (`version = 1, migrations = []`) before `embed_migrations!()` would compile ("missing field `migrations`"). The CLI needs `--bin` when the package has several binaries.
3. **SQL tracing gaps.**
   - Migration DDL and BEGIN/COMMIT/ROLLBACK bypass the `toasty::query` event (`toasty-driver-sqlite/src/lib.rs:433-447`).
   - `sql.txn` only shows my `beginning transaction` marker (`tx.rs:147`).
   - The drop-rollback is fire-and-forget, so no rollback marker appears.
4. **`&mut Db` reborrows.** Calls need explicit `&mut *db` reborrows. A closure-based timing harness failed with `error: captured variable cannot escape \`FnMut\` closure body`, so I used an inline macro.
5. **Doc gap.** `Option<String>` setters don't compile, contrary to the guide (p6b).
6. **Silent wrong query** (p3).
7. **Not expressible natively:** a grouped count. `Page` has no total, so I ran a separate `count()` (`scenario.rs:129`).

## 12. LOC

`wc -l src/scenario.rs src/models.rs` → 156 + 48 = 204.

## 13. Feature matrix vs ActiveRecord

| Feature | Toasty |
|---|---|
| belongs_to | yes: `#[belongs_to]` (`belongs-to.md:3-4`) |
| has_one | yes (`has-one.md`) |
| has_many | yes (`has-many.md`) |
| has_many :through | yes, read-only: `#[has_many(via = memberships.group)]` (`many-to-many.md:10,30`) |
| many-to-many | yes, through a join model (`many-to-many.md:15`) |
| polymorphic | no: roadmap with a design doc only (`roadmap.md:87`) |
| self-referential | yes: tests `relation_belongs_to_self_referential.rs:5` and `relation_many_to_many.rs:251` |
| nested eager loading | yes in tests (`relation_preload.rs:514`), unverified by me; filtering inside an include is roadmap (`roadmap.md:89`) |
| scopes | partial: relation-scoped queries (`has-many.md:233`); no named reusable scopes found (grep, unverified) |
| validations | no (grep found none; unverified) |
| callbacks/hooks | no (grep found none; unverified) |
| enums | yes: `#[derive(toasty::Embed)]` enums (`embedded-types.md:283-285`) |
| auto timestamps | yes: `#[auto]` (`field-options.md:178-194`; visible in `out.json`) |
| soft delete | no: roadmap #462 |
| optimistic locking | yes: `#[version]` (`concurrency-control.md:4-9`) |
| upsert | yes: `upsert_by_*` (`upserting-records.md:10`) |
| bulk insert | yes: `create_many` (`batch-operations.md:186`; used in the bench seed) |
| find_each batch iteration | partial: cursor `paginate` only (`sorting-limits-and-pagination.md:191`); streaming is roadmap #324 |
| pagination | yes: `limit`/`offset` (`query.rs:279,307`) and cursor pages |
| aggregates | partial: `count()` only (`query.rs:533`); no sum/avg/group/having pub fns in `query.rs` (grep) |
| subqueries | partial: `.any()` on associations becomes `IN (SELECT ...)` (`filtering-with-expressions.md:24,546`); general subquery comparisons are roadmap |
| typed joined select | partial: `.select()` returns field or tuple projections (`querying-records.md:209-215`); joined-column projection via relations is mentioned at `has-one.md:386`, not tested by me |
| raw SQL with typed decode | partial: raw SQL returns dynamic `Vec<Value>` (`raw-sql.md:28-49`) |
| nested transactions / savepoints | yes (`transactions.md:162-165`) |
| JSON columns | yes: `toasty::Json<T>` (`json-encoding.md:3`) |
| UUID keys | yes (`keys-and-auto-generation.md:81-95`) |
| composite keys | yes (`keys-and-auto-generation.md:249-252`); "full support across drivers" is still roadmap (`roadmap.md:22`) |
| counter cache | no (grep found nothing) |
| dirty tracking | partial: updates write the fields given to `update!` (§5); no struct-level tracking (unverified) |
| migrations with DSL and rollback | partial: generated from models, no DSL; `migrate drop`/`reset` exist, no down migrations found |
| multiple databases | yes by construction: separate `Db` instances (inference) |
| read replicas | no (no "replica" anywhere in the guide) |
| pool configuration | yes: `max_pool_size`, `pool_wait_timeout` (`database-setup.md:106-120`; `db/builder.rs:96`) |

## 14. Reliability evidence

### Bug-fix volume (last 12 months)
- `git log --since=2025-12-02 --format=%s | grep -ciE 'fix|bug'` → **153** of 762 commits (`git log --since=2025-12-02 --oneline | wc -l`).
- Recent examples:
  - "fix(engine): keep non-equality predicates in belongs_to subquery instead of dropping them (#1358)"
  - "keep ordering filters inside belongs_to subqueries (#1356)"
  - "fix(sqlite): store auto-increment integer keys at their full width (#1339)"
- The first two are silent wrong-result bugs.
- CHANGELOG: **67** entries under `### Fixed`, in 10 Fixed sections, all within 2026 (counted with an awk script over `crates/toasty/CHANGELOG.md`).

### Correctness markers
Command: `grep -rEo '<pat>' crates/{toasty,toasty-core,toasty-macros,toasty-sql,toasty-driver-sqlite}/src | wc -l`. These counts include test modules.

| Marker | Count |
|---|---|
| `todo!(` | 199 (toasty 105, core 49, macros 10, sql 29, sqlite 6) |
| `unimplemented!(` | 3 |
| `panic!(` | 255 |
| `unreachable!(` | 88 |
| `.unwrap()` | 334 |
| FIXME/XXX/HACK | 1 |
| TODO | 51 |

`todo!()` calls sit in public-facing types, for example:
- `stmt/query.rs:115` `todo!("stmt={stmt:#?}")`
- `stmt/create_many.rs:128`
- `stmt/association.rs:161,209`
- `engine/exec/nested_merge.rs:299,421`

Whether these are reachable is unverified. Reachable by design: `Deferred::get` panics (`deferred.rs:56-57`) and `.like()` panics on DynamoDB.

### Backends in CI
Real services for every backend (§10). Behaviour is tested per backend through `#[driver_test]` with capability gates (e.g. `crud_composite_key_pagination.rs:340`).

### Bugs I hit
- **Silent wrong SQL (p3).** Repro: `$C/probes/p3.rs`. `Post::filter(User::fields().email().eq("a@x.test"))` yields `WHERE tbl_0_0."user_id" = ?1` and 0 rows, with no error.
- **Runtime panic (p5)** on an unloaded relation.
- **Runtime-only missing-field error (p4).**
- **Doc/behaviour mismatch (p6b).**

## Benchmark (`$C/bench.json`; release build, WAL + synchronous=NORMAL, median of 5 runs, µs/op)

| Op | Median µs/op |
|---|---|
| b1 find post by pk | 20.1 |
| b2 list 100 posts | 320.8 |
| b3 insert one post | 108.2 |
| b4 update one column | 80.7 |
| b5 eager-load 100 users with posts | 92,823 |
| extra: b5 with only the 1,000 seeded posts | 5,074 |

- b5 ran with 26,000 posts in the table, because b3's 5 × 5,000 inserts all go to user 1 (`posts_in_table_during_b5`).
- The raw per-run values are in `bench.json` → `runs`. Run-to-run variance is high (for example b4 40–123 µs in the first run), probably because other agents' builds shared the 4 cores.
- b4 also writes `updated_at` (§5).

## Summary (10 lines)

1. One `#[derive(toasty::Model)]` struct per table is the source of truth; the CLI generates migration SQL from it, but the DDL has no FK constraints and no DB defaults.
2. All 10 scenario ops ran; the grouped count needed raw SQL returning dynamic `Vec<Value>` (no GROUP BY/SUM/AVG).
3. Column names, value types and nullability are compile-checked: p1, p2, p6, p6b, p7 fail to compile.
4. Correctness bug: filtering `Post` on a `User` field compiles and silently runs wrong SQL (p3: `WHERE user_id = ?`, 0 rows).
5. Missing required field is a runtime error (p4); reading an unloaded relation panics (p5).
6. Updates write only fields set plus `updated_at`; eager load = one batched query per relation level; cursor pagination.
7. Bench median µs/op: b1 20.1, b2 320.8, b3 108.2, b4 80.7, b5 92,823 (26k posts) / 5,074 (clean 1,000 posts).
8. Every row passes through a dynamic `stmt::Value::Record`, runtime query planning, `dyn` executor/driver, and a channel hop.
9. Broad features (has_many via, self-ref, upsert, `#[version]`, savepoints, JSON, UUID, composite keys); missing aggregates, polymorphic, validations, callbacks, soft delete, typed raw SQL.
10. Pre-1.0 (12 releases in 6 months, 23 "breaking"), 153 fix/bug commits in 12 months, 199 `todo!()`, 255 `panic!()`, recent silent-predicate-drop fixes: does not meet the "no bugs" bar.

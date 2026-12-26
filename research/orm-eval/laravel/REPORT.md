(Saved by the lead from the laravel agent's hand-back.)

# Laravel for Rust ORM (`crates/database` + `#[model]`) — evaluation

Clone: `ext/rust-framework` at commit 3693a2dc (2026-12-01), workspace version 0.1.3, used as a path dependency (facade `laravel-rust`, `default-features = false, features = ["database-sqlite"]`). Toolchain: `cargo +1.99`, rustc 1.99.1, installed without problems.

History (figures you supplied, not re-derived): first commit 2026-10-05. `#[model]` was added 2026-11-03 by the Amp coding agent. Of 2369 commits, 1802 are authored by Amp and 555 by Taylor Otwell. `crates/database` itself was only split out on 2026-11-21 (`git log --reverse -- crates/database`: "Split the framework into crates that compile in parallel (#276)").

## 1. Per-table code and counts
- `src/models.rs` (29 lines) defines `#[model] User { id, email, name, created_at, #[has_many] posts: HasMany<Post> }` and `#[model] Post { id, user_id, title, body: Option<String>, #[default] votes, published_at: Option<Timestamp>, created_at, updated_at, #[belongs_to] user: BelongsTo<User> }`.
- There are 2 migration files under `database/migrations/` (`tx.schema().create(..)` DSL).
- `wc -l src/scenario.rs src/models.rs` gives 137 + 29 = 166 lines.
- Scenario results (`out.json`):

| Op | Result |
|---|---|
| migrate | exit 0, 21 statements |
| seed | users [1, 2] |
| find | by_pk alice@x.test, by_email id 2 |
| filter | ["B1", "A2"] |
| update | "A1-edited" |
| eager | correct, 4 SQL statements (1 per relation per direction) |
| count | [{1, 3}, {2, 1}] |
| paginate page 2 | [A3, B1], total 4 (2 statements: count, then `limit 2 offset 2`) |
| txn | rolled back; carol and C1 both absent (BEGIN, 2 inserts, ROLLBACK) |
| delete | 3 posts remain |

## 2. Compile-time vs runtime checks (probes, `cargo check`)
- **p1** (`Post::votes.gt("10")`): compile error, ``error[E0277]: a `i64` column can't be compared with `&str` `` (25 lines).
- **p2** (unknown column `Post::subject`): compile error, ``error[E0599]: no associated function or constant named `subject` found for struct `Post` `` (7 lines).
- **p3** (`Post::query().filter(User::email.eq(..))`): **compiles**. Columns are not tied to the model being queried. At runtime it returns `Err` with "no such column: users.email … SQL: select `posts`.* from `posts` where `users`.`email` = ?" (`probes/p3.run.txt`). The failure is loud, not silent, but it is not caught at compile time.
- **p4** (create without required `title`): compile error, ``error[E0080]: evaluation panicked: can't create a `Post` without `title` `` (17 lines). This is a const-eval check, documented in docs/models.md "Required columns".
- **p5** (unloaded relation): see §4.
- **p6** (`None` into a non-null column, in both create and update): 2 compile errors, ``a `laravel::model::Null<_>` can't fill a `std::string::String` column`` and ``… can't update …`` (51 lines). The diagnostic includes a misleading note, "multiple different versions of crate `laravel` in the dependency graph". It appears because every internal crate is named `laravel` as a library.
- **p7** (`Option<Timestamp>` compared with `i64`): compile error, ``error[E0277]: a `std::option::Option<laravel::time::Timestamp>` column can't be compared with `i64` `` (27 lines).

## 3. Relations
- Relations are declared with field attributes: `#[has_many]`, `#[belongs_to]`, `#[has_one]`, `#[belongs_to_many]`, `*_through`, and `morph_*` (docs/model-relationships.md:94-1468).
- Relations are never lazy-loaded (model-relationships.md:86). Eager loading uses one query per relation with `where fk in (…)` and `posts.user_id as laravel_through_key` (`out.json` `sql.eager`).
- Results are matched to parents through a `HashMap` (crates/database/src/model/relation.rs:1922).
- Eager loads can be constrained: `User::posts.query(|q| …)` needs `Relation` in scope (see §11).

**Question (c), unloaded access:** `BelongsTo<T>`/`HasMany<T>` implement `Deref`. `deref` is `#[track_caller]` and calls `not_loaded(self.relation, …)` (crates/database/src/model/loaded.rs:487-496). `not_loaded` panics (loaded.rs:49-53). Probe p5 confirms this at runtime (`probes/p5.run.txt`, exit 101):
```
loaded? false
thread 'main' panicked at probes/p5.rs:14:24:
Post::user isn't loaded; add `.with(Post::user)` to the query
   2: laravel::model::loaded::not_loaded
   3: <laravel::model::loaded::BelongsTo<laravel_bench::models::User> as core::ops::deref::Deref>::deref
```
`is_loaded()` lets code check first. Plain field access on an unloaded relation is a runtime panic, not a `Result`.

## 4. Connection resolution — question (a)
- The connection comes from ambient state stored in a tokio task-local. `CURRENT: Context` is declared in crates/core/src/context/mod.rs:31-33.
- `db::manager()` calls `container::built("laravel::db::manager()")` (crates/database/src/db.rs:786-788). That calls `Context::expect`, which panics outside the application (crates/core/src/container/mod.rs:369-380).
- Model queries carry `On::Default` or `On::Named` (crates/database/src/model/query.rs:20-34). These are resolved when the query executes, through `On::connection()` → `db::default_connection()` (crates/database/src/db/builder.rs:203-220).
- I found no public way to hand a model query an explicit connection object. The only option is `.connection(name)`, by name (builder.rs:744).
- `DatabaseManager` is registered by the framework's database service provider (src/db/provider.rs:12-16).

**Minimum that worked for models:** `Application::configure().replace_env(Env::from_iter([DB_CONNECTION, DATABASE_URL])).with_migrations(..).create()`, then running everything inside `app.scope(async || …)` (src/lib.rs `configure_quiet`). `Application::scope` calls `boot_or_panic` and then `Context::new(..).scope(..)` (src/foundation/mod.rs:174-178). So **the whole application boots, with all framework providers**, not just the database. `Context::new` sits behind an `Internals` trait the facade does not export (context/mod.rs ~296).

**Without an Application** (probe p0_no_app, `probes/p0_no_app.run.txt`):
- A hand-built `Database` config plus `DatabaseManager::new(&config, dir)`, then `manager.connection("sqlite")` and `conn.table("users").count()`, returns `Ok(2)`. Untyped query builder access on an explicit connection works with no app.
- Building `User::query()` outside a scope works, but running it panics at crates/database/src/db/builder.rs:215:30 with: "`laravel::db::manager()` can only be used inside the application: while it handles a request or runs a command, in `Application::scope`, or in a task spawned with `laravel::task::spawn`".
- A plain `tokio::spawn` loses the context, which is why that panic was observed inside a spawned task.

## 5. Extracting `crates/database` — question (b)
- crates/database/src/lib.rs:16-17 has `#[doc(hidden)] pub use laravel_core::*;`. That re-exports every `laravel_core` module: auth, clock, config, container, context, cookie, crypt, db, embed, error, errors, event, foundation, hash, html, http, lottery, mail, notification, numeric, str, stream, task, testing, time, tls, type_map, validation (crates/core/src/lib.rs `pub mod` list). They become part of the database crate's namespace, so `crate::X` inside it resolves into core.
- crates/database/Cargo.toml has a non-optional `laravel_core.workspace = true`, and every DB feature forwards to `laravel_core/database*`.
- Hard uses inside the crate, as counts of `crate::<mod>` paths under crates/database/src that point at core modules (grep):

| Core module | Uses | Example location |
|---|---|---|
| error | 127 | |
| time | 29 | |
| context | 15 | factory.rs, faker.rs, db/callbacks.rs:14, db/defaults.rs:8 |
| foundation | 14 | db/transaction.rs, migrations/refresh.rs |
| config | 13 | |
| mail | 10 | `Recipients` in model/loaded.rs ~498-515 |
| numeric | 9 | |
| str | 7 | |
| notification | 5 | `Notifiables`, model/loaded.rs |
| hash | 5 | |
| container | 4 | `crate::container::Inject`, db.rs:33 |
| validation | 4 | |
| errors | 3 | |
| auth | 2 | |
| crypt | 2 | |
| clock | 1 | |
| event | 1 | lifecycle.rs |

- The macro side ties it to the facade as well. `#[model]` emits unconditional impls of `::laravel::url::RouteParam`, `::laravel::routing::RouteModel` and `::laravel::axum::extract::FromRequestParts`. It also calls `::laravel::model::__bind/__find_in_route/__find_by_route_key` (macros/model/src/model.rs:942-1005), which live in the facade (src/model/route.rs:17,23,71) and in laravel_http (crates/http/src/lib.rs:19-26).
- **Verdict:** not extractable as-is. A model cannot compile against `crates/database` + `laravel_core` alone; it needs the facade, the HTTP crate and axum. Connection lookup needs core's Context and container. Extracting it means removing the routing impls from the macro and replacing the task-local Context/container lookup with an explicit handle.

## 6. Writes and changed columns
- `update!(post { title: … })` produced `` update `posts` set `title` = ?, `updated_at` = ? where `posts`.`id` = ? `` (`out.json` `sql.update`). Only the changed column is written, plus `updated_at` (also docs/models.md "Updating models").
- Inserts use `returning *`.
- `created_at`/`updated_at` are set by the ORM (docs/models.md:203-207).

## 7. Row decoding path
- `#[model]` generates `from_row(&AnyRow)` with `__laravel_row.try_get::<Ty>("name")?` per field (macros/model/src/model.rs:293, 630).
- `AnyRow` is an enum over native sqlx rows (crates/database/src/db/neutral/row.rs:144).
- `try_get` does a name lookup per column per row, then a NULL check, then `Decode` (row.rs:198-210).

## 8. Dynamic representations on the hot path
- Bindings go through the `Value<'a>` enum (crates/database/src/db/neutral/value.rs:47).
- Eager loaders are stored as `Vec<Arc<dyn Loader<M>>>` (model/query.rs:129).
- Backend dispatch goes through `AnyQuery` and a `Pin<Box<dyn Future…+Send>>` (frames 9-12 of the backtrace in `probes/p3.run.txt`).
- Each executed query resolves the connection from the task-local (builder.rs:203-220).
- Three nested `TaskLocalFuture`s wrap every scope: Context, callbacks::Scope and db::defaults::Defaults (p5 backtrace).

## 9. Migrations, async, backends
- Migrations are Rust files using the schema DSL, collected with `db::migrations!("database/migrations")` and run with the app binary's `migrate` command (src/db/commands.rs:138). It needs `--force` when no APP_ENV is set.
- There is no public in-process migrator. `Migrator` is in a `#[doc(hidden)]` module (crates/database/src/db.rs:13-14) and the facade only exports `Migrations` (src/db/mod.rs:40-60). My scenario and bench therefore re-run their own binary as `migrate --force`.
- Migrations are forward-only, with no `down` and no rollback (docs/migrations.md:95).
- The ORM is async on sqlx 0.9 and tokio. Backends are PostgreSQL, MySQL/MariaDB and SQLite (features `database-postgres/mysql/sqlite`).

## 10. Size and tests
- Build/compile times: skipped per maintainer.
- Lines of code (`find <dir> -name '*.rs' | xargs cat | wc -l`): crates/database 38,105; macros/model 4,955; macros/database 1,707; ORM total 44,767. The required crates/core adds 20,101.
- There are 6 proc-macro crates (macros/{core,database,http,model,queue,validation}).
- Our Cargo.lock has 398 packages. `cargo tree -e normal,build` shows 322 unique packages.
- Tests:
  - 385 test attributes in the modules of the `database` test target (tests/suite_database.rs: database*, migrations, model_*, models, pagination, refresh_database, schema_dump, seeders, testing_database). Counted with `grep -cE '#\[(tokio::)?test\b|#\[laravel::test|#\[test\]'` per module file.
  - 29 inline tests in crates/database/src, macros/model/src and macros/database/src.
  - 2,289 test attributes repo-wide under tests/.
- CI (.github/workflows/ci.yml) runs `cargo test --all-features --test database -- --include-ignored --skip search_engines::live::` with service containers postgres 18 (pgvector), mysql 8.4 and mariadb 11.7 (ci.yml:146-204).

## 11. Friction
1. The `Relation` trait must be imported for `User::posts.query(..)`, otherwise E0599. The docs example relies on the prelude (src/prelude.rs:38).
2. There is no in-process migrate API (§9), so I had to re-execute the binary.
3. `timestamps()` creates nullable columns (docs/schema.md:149). Non-null created_at/updated_at must be declared by hand.
4. Model queries cannot `select` (docs/model-relationships.md:752). GROUP BY needs `db::table(..)` with tuple decoding.
5. Every model query needs the ambient app Context. A plain `tokio::spawn` panics; you must use `laravel::task::spawn`.
6. `#[model]` drags in the HTTP and routing layer.
7. Columns are not scoped to the queried model (p3).
8. Unloaded relation access panics instead of returning an error (p5).
9. The misleading "multiple versions of crate `laravel`" note in compiler errors (p6).

## 12. Benchmark (`--release`, `bench.json`)
Setup: fresh SQLite file with WAL and synchronous=NORMAL set through the URL (docs/database.md:84-87, parsed at crates/database/src/db/backend.rs:253-281). Seeded with 100 users × 10 posts in one transaction; each figure is the median of 5 runs. Load average was 4.66 during the run because other agents' processes were running, so treat the numbers as noisy.

| Test | Median, µs per op |
|---|---|
| b1 find post by pk ×10,000 | 29.5 |
| b2 list 100 posts ordered by id ×1,000 | 632.5 |
| b3 insert one post, no txn ×5,000 | 71.7 |
| b4 update one column of a loaded post ×5,000 | 45.8 |
| b5 load 100 users with posts eager ×200 | 10,839.7 |

- b2 and b5 work out to about 6–10 µs per decoded row, which is high. I suspect the per-row, per-column name lookup and the `Timestamp` decoding (§7), but that is unverified.
- Correction to my own first run: b3 inserts initially went to user 1, which made b5 load 26,000 posts (172 ms per op). I diagnosed this with `probes/p8_eager_timing.rs`. b3 now inserts for a 101st user, and b5 asserts that exactly 1,000 posts are loaded.

## 13. Feature matrix vs ActiveRecord

| Feature | Status | Evidence / what is missing |
|---|---|---|
| belongs_to | yes | `#[belongs_to]` (model-relationships.md:133) |
| has_one | yes | `#[has_one]` (model-relationships.md:94-121) |
| has_many | yes | `#[has_many]` (model-relationships.md:94-128) |
| has_many :through | yes | `#[has_one_through]` / `#[has_many_through]` (model-relationships.md:283-345) |
| many-to-many | yes | `#[belongs_to_many]`, `#[join_row]` (model-relationships.md:165, 1037) |
| polymorphic | yes | `#[morph]`, `morph_many`, `morph_one`, many-to-many morphs (model-relationships.md:1358-1766) |
| self-referential | yes (declared; not run by me) | `parent: BelongsTo<Option<Category>>` (tests/model_relations.rs:101; tests/model_databases.rs:71) |
| eager loading, nested | yes | model-relationships.md:622 |
| scopes | yes | models.md:605 |
| validations | partial | Validation is on input/fill structs (`#[validate(..)]`, models.md:899-916), not on the model. Required columns are checked at compile time. |
| callbacks/hooks | yes | `#[model(hooks)]`, `creating`/`updating` (models.md:1517-1545), events (models.md:1567) |
| enums | yes | models.md:210 |
| timestamps auto-set | yes | models.md:203-207, observed in `out.json` |
| soft delete | no | Only the schema column helper `soft_deletes()` exists (schema.md:150). `grep -ril "soft_delet\|trashed\|deleted_at" crates/database/src/model macros/model/src` finds nothing. |
| optimistic locking | no | `grep -ril "optimistic\|lock_version"` finds nothing. Pessimistic locking only (queries.md:926). |
| upsert / ON CONFLICT | yes | `User::upsert(rows, [User::email], [User::name])` (models.md:1153-1169); query builder (queries.md:809) |
| bulk insert | yes | models.md:1121, `create_many` (model-relationships.md:908) |
| batch iteration | yes | `chunk`, `lazy_by_id`, streaming (models.md:664-680; queries.md:153-178) |
| pagination | yes | models.md:590, observed |
| aggregates incl. group/having | yes | models.md:543, queries.md:591-597. group/having only via `db::table`, since model queries cannot select. |
| subqueries | yes | models.md:564, queries.md:350 |
| joins with typed select of joined columns | partial | `db::table(..).join(..)` into `#[derive(db::FromRow)]` structs (queries.md:45, 636). Model queries cannot select joined columns (model-relationships.md:752). |
| raw SQL with typed decoding | yes | database.md:205-410 (`FromRow`, `Decode`), native sqlx access (database.md:1082) |
| transactions with nested savepoints | yes | database.md:771, 846-852; rollback observed |
| JSON columns | yes | models.md:238, queries.md:412 |
| UUID keys | yes | `Uuid` (v7) / `Ulid` keys (models.md:147-148) |
| composite primary keys | no | Macro error "a model has one key; mark only one field `#[key]`" (macros/model/src/model.rs:1487). Composite foreign keys exist at schema level only (schema.md:383). |
| counter cache | no | Nothing found. Query-time `with_count` exists (model-relationships.md:679). |
| dirty tracking / changed columns | yes | `Changes<Self>` in hooks (models.md:1542); only changed columns written (§6) |
| migrations with schema DSL + rollback | partial | DSL yes (schema.md); no rollback (migrations.md:95) |
| multiple databases | yes | database.md:91-113, 860-919; `#[model(connection = "..")]` (models.md:127) |
| read replicas | yes | database.md:960-1048, queries.md:923 |
| connection pool config | yes | `.max_connections(20)` / `DB_MAX_CONNECTIONS`, default 10 (database.md:106-116) |

## 14. Reliability evidence
- **Bug-fix volume.** The 12-month window is the whole history, since the first commit is 2026-10-05.
  - `git log --since=2025-12-02 --format='%s' | grep -ciE 'fix|bug'` → 99 of 2369 commits.
  - Including bodies, `git log --since=2025-12-02 -i -E --grep='fix|bug' | wc -l` → 230.
  - Of the 99 subject matches, 20 also mention model/query/db/migration/relation/sql/schema/transaction/pagination. Examples: "Fix work beside nested transactions, canceled queries, and transaction cursors", "Fix distinct model counts and cursor edge cases", "Fix huge page offsets, null cursors, and the unselected-column error", "Fix MySQL JSON null checks with binary collations", "Fix duplicate relation markers and when children hold their parent".
  - Path-limited to crates/database, macros/model and macros/database: 5 fix commits out of 77, but that only covers history since the 2026-11-21 split.
  - There is no CHANGELOG file (`ls CHANGELOG*` finds none).
- **Correctness markers** (`grep -rE <pat> crates/database/src macros/model/src macros/database/src --include=*.rs | wc -l`):

| Pattern | Count |
|---|---|
| `todo!` | 0 |
| `unimplemented!` | 0 |
| FIXME / XXX / HACK | 0 |
| `unreachable!` | 26 |
| `panic!` | 27 |
| `.unwrap()` | 25 |
| `.expect(` | 64 |

  `panic!` calls reachable from the public API by design:
  - unloaded relation, count, exists or aggregate (model/loaded.rs:51-147)
  - a non-relation passed as a relation (model/relation.rs:218)
  - an invalid through-relation (relation.rs:2154)
  - a queued listener reading old values (model/lifecycle.rs:333)
  - faker range misuse (model/faker.rs:257-294)
  - bad `appends` in pagination (pagination/mod.rs:197)
  - the panic outside app context (container/mod.rs:369-380, observed in p0)
- **Backends tested for real.**
  - The default suite database is `sqlite::memory:` (tests/support/mod.rs:191).
  - Per-backend tests are `#[ignore = "requires LARAVEL_TEST_<DB>_URL …"]` and run in CI with `--include-ignored` against service containers (ci.yml:146-204). Counts: 46 Postgres, 27 MySQL, 2 MariaDB (`grep -rhE '#\[ignore = "requires LARAVEL_TEST_<DB>_URL' tests | wc -l`).
  - So most ORM behaviour is exercised on SQLite. Postgres and MySQL get targeted tests (tests/database.rs:1006, 1090, 1157, 1426…), not the whole suite per backend.
- **Correctness issues I hit:**
  1. p3 — a column from another model is accepted by the type system and fails at runtime with a SQL error. Loud, not silent. Reproduce with `probes/p3.rs` and `cargo run --example p3`.
  2. p5 — unloaded-relation field access panics instead of returning an error. Documented behaviour. Reproduce with `probes/p5.rs`.
  3. p0 — a model query inside a plain `tokio::spawn` panics. Reproduce with `probes/p0_no_app.rs`.
  4. No silent wrong results appeared in scenario ops 1-10. All SQL was as expected (`out.json` `sql`).

## 15. Unverified
- The cause of the roughly 6-10 µs per row decode cost.
- Whether `.connection(name)` accepts connections added at runtime.
- Self-referential eager loading (declarations exist in the tests; I did not run them).
- How much CPU contention from other agents' processes affected the benchmark numbers.

## Summary (10 lines)
1. The ORM is typed and Laravel-like: `#[model]` structs, typed columns, `create!`/`update!` macros, eager `.with`, and pagination. Scenario ops 1-10 all passed.
2. Five of seven probes are caught at compile time with clear messages (type mismatch, unknown column, missing required column, NULL into non-null, Option vs i64).
3. Two gaps: columns are not scoped to the queried model (p3 is a runtime SQL error), and unloaded relations panic through `Deref` (p5, confirmed at loaded.rs:487-496 → `not_loaded`).
4. (a) Models need the full Application booted plus `app.scope`. The connection is resolved from a tokio task-local Context and the container on every query. A hand-built `DatabaseManager` only gives untyped `conn.table(..)`.
5. (b) `pub use laravel_core::*` re-exports all of core. The database crate depends hard on core (error, time, context, container, config, mail, notification, …), and `#[model]` emits axum/routing impls, so it cannot be extracted as-is.
6. Writes touch only changed columns plus `updated_at`. Eager loading is one query per relation. Rollback and savepoints work.
7. Features are broad: polymorphic, through, upsert, chunking, replicas, JSON, UUID, savepoints. Missing: soft delete, optimistic locking, composite primary keys, counter cache and migration rollback.
8. Benchmark (noisy): find 29.5 µs, list-100 632 µs, insert 71.7 µs, update 45.8 µs, eager 100+1000 rows 10.8 ms. Row decoding is relatively slow.
9. Reliability: there are 385 ORM-related suite tests, mostly on SQLite, plus 75 targeted Postgres/MySQL/MariaDB tests in CI. 99 of 2369 commit subjects are fixes. The crate is 2 months old.
10. The ORM is 44.8k lines plus 20.1k of core, written mostly by the Amp coding agent (1802 of 2369 commits). Build times were skipped per maintainer.

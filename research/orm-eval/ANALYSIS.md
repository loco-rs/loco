# Loco model layer: keep Sea-ORM, adopt another ORM, or build our own

(Saved by the lead from the Fable analyst's hand-back; the subagent could not write files. First pass — written before Sea-ORM/Laravel/Toasty benchmarks and Sea-ORM probes existed.)

Status: written 2026-12-02 from source reading only. Benchmark and probe results come from the other agents' files and are **partial** (section 5).

## Executive summary

1. Recommendation: (d) hybrid, staged. Keep Sea-ORM 2.0 as the installed engine and migration tool; run a two-week gated spike of a Loco-owned model front-end.
2. Do not adopt Laravel's crate, Toasty or Diesel wholesale.
3. Cut point: own everything between the user API and the driver for model CRUD. Borrow sea-query only for DDL, migrations and an escape hatch.
4. Use Sea-ORM's `ConnectionTrait` only as the interop adapter; `DatabaseTransaction.conn` is private, so shared transactions must go through it.
5. Port Arel's layering (composable query, small AST, dialect writer, bind collector), not its untyped nodes. sea-query is the closest Rust equivalent but its sink accepts only `Value`.
6. "Control the whole stack" is half right: typed binds, direct decoding, compile time and error quality need ownership down to the driver's encode/decode traits. Pooling, protocol, DDL and migration bookkeeping can be borrowed.
7. Measured probes: Diesel rejects 6 of 7 at compile time (p5 not expressible). Laravel rejects 5, with p3 a runtime 500 and p5 a panic. Toasty rejects 4, with p3 silently returning 0 rows, p4 a runtime error and p5 a panic.
8. No existing ORM makes "read an unloaded relation" a useful compile error; Sea-ORM's `HasMany::Unloaded` reads as empty.
9. Benchmark surprise on SQLite: raw sqlx b1 = 91 us, sync Diesel 3.65 us, ActiveRecord 59 us. Raw sqlx is also slower than ActiveRecord on b2 and b5.
10. That makes "near raw sqlx" a questionable target on SQLite, and the executor trait must not expose sqlx types. The sqlx build profile is unverified, so re-run before acting on it.
11. Laravel's database crate is not extractable: internal crate, `doc = false`, lib name `laravel`, `pub use laravel_core::*`, ambient connections, v0.1.3.
12. Toasty: no aggregates (its own scenario used raw SQL for the count), 187 `todo!`/`unimplemented!`, seven minor releases in five months, non-sqlx SQLite and Postgres drivers.
13. Loco uses none of Sea-ORM 2.0's typed surface yet; adopting it in the generators is cheap and worth doing regardless.
14. Sizing estimate: runtime 8-12k lines, macro 4-6k, tests 20-30k; scenario v0 in 2-3 agent-weeks, Sea-ORM parity in 8-12.
15. Missing evidence that could change this: Sea-ORM, Laravel and Toasty benchmarks, Sea-ORM probe outputs, any Postgres number, and a trybuild spike of the p3/p5 design.

### Evidence the recommendation depends on most

- sea-query forces `Value` on every bind: `sea-query/src/prepare.rs:7-8`, `sea-query/src/value.rs:261`.
- Sea-ORM decodes rows by prefixed column-name string: `sea-orm/src/executor/query.rs:74`, `sea-orm-macros/src/derives/from_query_result.rs:57`.
- Sea-ORM unloaded relations read as empty: `sea-orm/src/entity/compound/has_many.rs:47-69`.
- Pool sharing is public, transaction internals are not: `sea-orm/src/database/db_connection.rs:1244,1257`; `sea-orm/src/database/transaction.rs:62-68`.
- Laravel proves typed columns plus a runtime AST catch p1, p2, p4, p6, p7 with short errors: `orm-bench/laravel/probes/*.err.txt`.
- The SQLite benchmark gap (`orm-bench/{sqlx-raw,diesel,activerecord}/bench.json`).

### Unverified

- Compile behaviour of the proposed design, especially p3 (`Cond<S>`) and p5 (`With<M, L>`); nothing was compiled.
- Build profile and workload parity of the sqlx-raw benchmark (Diesel's is confirmed release; sqlx's notes do not say).
- That sqlx's SQLite worker-thread hop explains the gap; it is a mechanism in source, not a measured cause.
- Whether sea-query's own CI runs live databases; Laravel's CI database matrix.
- Stability of Rust default field values (the design does not rely on them).
- All sizing figures are estimates. Sea-ORM probe results and Sea-ORM/Laravel/Toasty benchmarks did not exist when the analyst finished.

## How to read the citations

- Clone roots are under `/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/ext/`. Prefixes: `T/` = `toasty/crates/`, `D/` = `diesel/`, `SO/` = `sea-orm/`, `SQ/` = `sea-query/`, `X/` = `sqlx/`, `L/` = `rust-framework/`, `R/` = `rails/activerecord/`, `loco/` = `/home/user/loco/`, `B/` = the `orm-bench/` directory.
- Clone heads: toasty 02c8619d, diesel 244d1b02, sea-orm bc259b8 (2.0.4), sea-query a662730 (1.0.2), sqlx af2b683 (0.9.1), rust-framework 3693a2dc (0.1.3), rails dde4894, loco 2d2f2a7c.
- Line counts are `find <dir> -name '*.rs' | xargs cat | wc -l` (Ruby: `*.rb`). Test counts are grep counts of test attributes or `test "`/`it "`/`def test_` lines and are approximate.
- **unverified** marks a claim not checked. **sketch** marks design code that has never been compiled.

# Part 1. Design-space map

## 1.1 Mechanisms, per ORM

### Sea-ORM 2.0.4 (what Loco ships today)

| Axis | Mechanism | Citation |
|---|---|---|
| Model declaration | `#[sea_orm::model] #[derive(DeriveEntityModel)] struct Model`, relations as fields `HasMany<Entity>` / `BelongsTo<..>` | `SO/README.md:91-122` |
| Source of truth | DB-first (`sea-orm-cli generate entity`) or, new in 2.0, entity-first with a registry and `sync` | `SO/src/entity/registry.rs`; `SO/src/schema/builder.rs:98` |
| Query AST | Runtime tree from sea-query: `struct SelectStatement { selects: Vec<..>, from, join, where, .. }`, `enum Expr` with boxed children | `SQ/src/query/select.rs:41-64`; `SQ/src/expr/enum.rs:21-38` |
| Column typing | Classic API takes any value: `fn eq<V: Into<Value>>`. 2.0 adds class-typed wrappers (`NumericColumn<E>`, `StringColumn<E>`) | `SO/src/entity/column.rs:13-21,135`; `SO/src/entity/column/types.rs:18-28,251-262` |
| Value binding | Every parameter becomes `sea_query::Value` (enum, const-checked to 32 bytes), then is matched again to bind into sqlx | `SQ/src/value.rs:261,396-407`; `SQ/src/prepare.rs:7-8`; `SQ/sea-query-sqlx/src/sqlx_sqlite.rs:19-43` |
| Row decoding | Rows wrapped in an enum over drivers; fields read by prefixed column-name string | `SO/src/executor/query.rs:30-48,74`; `SO/sea-orm-macros/src/derives/from_query_result.rs:57` |
| Eager loading | Entity Loader: join for 1-1, `IN` query plus hash-map merge for 1-N | `SO/README.md:125-137`; `SO/src/query/loader.rs:500,636` |
| Unloaded relation | `HasMany::Unloaded` reports `is_empty() == true`, `len() == 0`, `get() == None`; `HasOne::Unloaded.as_ref() == None`. Only `Index`/`unwrap` panic | `SO/src/entity/compound/has_many.rs:9-13,47-69,96-102`; `has_one.rs:5-12,43-47,74-79` |
| Partial update | `ActiveValue::{Set, Unchanged, NotSet}` per field; UPDATE writes only `Set` | `SO/src/entity/active_value.rs:55`; `SO/src/query/update.rs:108-117` |
| Connection | Explicit: `fn one<C: ConnectionTrait>(self, db: &C)` | `SO/src/executor/select.rs:550` |
| Transactions | `begin()` handle or closure; the inner sqlx connection is private | `SO/src/database/connection.rs:332,351`; `SO/src/database/transaction.rs:62-68` |
| Migrations | `sea-orm-migration`, table `seaql_migrations` | `SO/sea-orm-migration/src/seaql_migrations.rs:5` |
| Async | Async on sqlx; a separate `sea-orm-sync` tree exists (48,853 lines) | `SO/sea-orm-sync` |
| Compile cost | 12,870 lines of proc macros; three generated types per entity | line count; `SO/src/entity/DESIGN.md` |

### Diesel 2.4.0

| Axis | Mechanism | Citation |
|---|---|---|
| Source of truth | The database; `diesel print-schema` writes `table!` | `D/diesel_cli/src/cli.rs:6,33` |
| Query AST | Type-level: `SelectStatement<From, Select, Distinct, Where, Order, LimitOffset, GroupBy, Having, Locking>` | `D/diesel/src/query_builder/select_statement/mod.rs:69-79` |
| Column typing | Each column is a type; `Expression::SqlType`, `AppearsOnTable<QS>`, `SelectableExpression<QS>` | `D/diesel/src/expression/mod.rs:134,336,379` |
| Binding | `ToSql<A, DB>` into a `BindCollector` | `D/diesel/src/serialize.rs:322`; `D/diesel/src/query_builder/bind_collector.rs:24` |
| Decoding | Static, positional: `Queryable<ST, DB>` over `FromStaticSqlRow`; no value map | `D/diesel/src/deserialize.rs:309,576` |
| Relations | Child-to-parent only: "Diesel has no concept of `has many`"; `belonging_to` + `grouped_by` | `D/diesel/src/associations/mod.rs:3-5`; `belongs_to.rs:20,149` |
| Unloaded relation | Not expressible; no relation field | `B/diesel/probes/out/p5.txt` (E0609) |
| Partial update | `AsChangeset` or `.set(col.eq(v))`; `save_changes` writes all non-key columns and skips `None` silently | `D/diesel/src/query_builder/update_statement/changeset.rs:16`; `B/diesel/REPORT.md` items 5, 8 |
| Connection | Explicit `&mut conn`, synchronous | `D/diesel/src/query_dsl/mod.rs:1685,1812` |
| Async | Separate `diesel_async`; SQLite only through a sync wrapper | `D/diesel_async/Cargo.toml:84` |
| Compile cost | A two-column `table!` expands to 996 lines with 67 `impl` blocks. Measured cold debug build 30.6 s, `diesel` alone 15.14 s, under contention | `D/diesel_derives/src/tests/snapshots/diesel_derives__tests__table_1.snap`; `B/diesel/REPORT.md` item 6 |

### Toasty 0.11.0

| Axis | Mechanism | Citation |
|---|---|---|
| Model declaration | `#[derive(toasty::Model)]`; the struct is the source of truth | `toasty/README.md` |
| Query AST | Runtime statement IR with a compiler pipeline: normalise, verify, lower, plan, execute | `T/toasty/src/engine.rs:39-56` |
| Column typing | Typed paths: `Path<T, U>::eq(impl IntoExpr<U>) -> Expr<bool>` | `T/toasty/src/stmt/path.rs:37-40,157` |
| Filter scope | `filter(Expr<bool>)`: the condition does not carry its model | `T/toasty/src/stmt/query.rs:139` |
| Binding and decoding | Both through `stmt::Value`; each row is built as `Value::Record`, then `Load::load(value)` | `T/toasty/src/db/executor.rs:82-86`; `T/toasty/src/schema/load.rs:14-34` |
| Eager loading | Batched query per level plus in-memory hash merge | `T/toasty/src/engine/exec/nested_merge.rs:1-60` |
| Unloaded relation | `Deferred::get` panics "deferred field not loaded" | `T/toasty/src/schema/deferred.rs:55-57` |
| Partial update | `toasty::update!(user { name: .. })` writes named columns | `toasty/docs/guide/src/updating-records.md` |
| Connection | Explicit `&mut dyn Executor` | `T/toasty/src/stmt/query.rs:508` |
| Drivers | SQLite via rusqlite, Postgres via tokio-postgres, MySQL via sqlx | `T/toasty-driver-sqlite/Cargo.toml:31`; `T/toasty-driver-postgresql/Cargo.toml:44`; `T/toasty-driver-mysql/Cargo.toml:32` |
| NoSQL pressure | Driver contract is an `Operation` enum of key-value shapes (`GetByKey`, `QueryPk`, `FindPkByIndex`, `Scan`; `QuerySql` is one variant) | `T/toasty-core/src/driver/operation.rs` |

### Laravel for Rust 0.1.3

| Axis | Mechanism | Citation |
|---|---|---|
| Model declaration | `#[model]` struct; `Model: Hooks + FromRow + FillTarget + ..` with `const META` | `L/crates/database/src/model/mod.rs:109-110` |
| Column typing | `Column<User, String>` consts named after the field; `eq(impl ComparableTo<T>)` | `L/crates/database/src/model/column.rs:1,162` |
| Filter scope | `Condition` is not typed by model | `L/crates/database/src/db/builder/expr.rs:1204` |
| Decoding | By index against `enum AnyRow { Postgres, MySql, Sqlite }` | `L/crates/database/src/db/neutral/row.rs:144-154,321-331` |
| Unloaded relation | Panics on `Deref` | `L/crates/database/src/model/loaded.rs:491`; `B/laravel/probes/p5.run.txt` |
| Connection | Ambient: resolved at run time from a task-local, behind a mutex and a `String` clone; panics outside an app context | `L/crates/database/src/db.rs:575-582,646,802`; `L/crates/database/src/db/builder.rs:203-217` |
| Transactions | `transaction(AsyncFnOnce(&mut Transaction))`, plus ambient joining of the open transaction in the current task | `L/crates/database/src/db/connection.rs:217,334-339` |

### Rails ActiveRecord (the DX reference)

Hash conditions become Arel nodes at run time (4.7 traces `where(votes: 10)`); types are applied by a runtime type caster (`R/lib/arel/table.rb:122-126`); Rails keeps a statement cache "to avoid creating the AST again" (`R/lib/active_record/statement_cache.rb:3`).

## 1.2 Defining tradeoff of each

- **Sea-ORM**: one dynamic representation (`Value`, string-keyed rows, runtime AST) serves every backend, proxy, mock and sync variant. That generality is paid on every query and row, and it left typing to convention until 2.0.
- **Diesel**: the query is a type. Strongest checks measured, at the cost of compile time, error length (193 stderr lines for one wrong literal, `B/diesel/probes/out/p1.txt`) and no `has_many`.
- **Toasty**: one model API over SQL and DynamoDB. The price is a planner between user and SQL and a query API limited to what a key-value store can do; aggregates are still on the roadmap (`toasty/docs/dev/roadmap.md:58`), and the Toasty agent's scenario used a raw SQL string for the count (`B/toasty/out.json`, `sql.count`).
- **Laravel for Rust**: closest to ActiveRecord ergonomics, bought with ambient state. Its typed columns and error messages are the best measured here, but the crate is not separable (Part 3).
- **ActiveRecord**: everything is run-time; the DX comes from dynamism Rust does not have.

## 1.3 Forced by Rust, or chosen

| Decision | Forced? | Evidence |
|---|---|---|
| A macro must generate per-model code | Forced: no reflection | all four Rust ORMs use one |
| Separate "new record" shape from "loaded record" | Forced once fields are non-`Option` | Sea-ORM `ActiveValue::NotSet`, Diesel `NewPost` (`B/diesel/probes/out/p4.txt`), Laravel `type Create` |
| Unloaded relation must be some value | Forced; which value is a choice | panic (Laravel, Toasty), empty (Sea-ORM), absent (Diesel) |
| `Value` enum on the hot path | Chosen | Diesel and Laravel decode without one |
| String-keyed row decoding | Chosen | same |
| Type-level query AST | Chosen | Laravel and Toasty reject p1, p2, p6, p7 with runtime ASTs |
| Ambient connection | Chosen | Sea-ORM, Diesel, Toasty pass it explicitly |
| Dirty tracking by snapshot | Chosen | Toasty and Laravel write named columns from a builder (`L/crates/database/src/model/update.rs:1-4`) |

## 1.4 Decisions that matter most for the sweet spot

1. **Where types are checked.** Typed column constants over a runtime AST catch p1, p2, p6, p7. Only a model-scoped condition catches p3: Laravel returns a runtime 500 "no such column: users.email" (`B/laravel/probes/p3.run.txt`); Toasty compiles and returns `rows=0` where the probe expects one row (`B/toasty/probes/out/p3.txt`, `B/toasty/probes/p3.rs:8`).
2. **What an unloaded relation is.** The one probe no existing ORM turns into a useful compile error.
3. **Whether values and rows pass through an intermediate enum.** Cannot be changed later without owning the layer (4.8).
4. **Explicit or ambient connection.** Laravel's own probe panics outside an application scope (`B/laravel/probes/p0_no_app.run.txt`, at `builder.rs:215`).

# Part 2. The sweet-spot design (sketch; never compiled)

## 2.1 User-facing code for the BRIEF scenario

```rust
#[loco::model(table = "users")]
pub struct User {
    #[key] pub id: i64,
    #[unique] pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    #[has_many(Post, foreign_key = user_id)] posts: (),
}

#[loco::model(table = "posts")]
pub struct Post {
    #[key] pub id: i64,
    #[belongs_to(User)] pub user_id: i64,
    pub title: String,
    pub body: String,
    #[default(0)] pub votes: i64,
    pub published_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// create: required columns are a struct literal, optional ones are setters
let alice = User::create(NewUser { email: "alice@x.test".into(), name: "Alice".into() }).exec(db).await?;
let a1 = Post::create(NewPost { user_id: alice.id, title: "A1".into(), body: "b".into() })
    .votes(5).exec(db).await?;

// find
let u = User::find(1).one(db).await?;
let bob = User::find_by(User::email.eq("bob@x.test")).optional(db).await?;

// filter
let posts = Post::all()
    .filter(Post::votes.gt(10))
    .filter(Post::published_at.is_not_null())
    .order(Post::published_at.desc())
    .limit(10)
    .all(db).await?;

// update: only the named columns are written
let a1 = a1.update().title("A1-edited").exec(db).await?;

// eager load: the return type changes
let users = User::all().with(User::posts).all(db).await?;    // Vec<With<User, (Posts,)>>
for u in &users { let titles = u.posts(); }                  // does not exist on plain User

// transaction
db.transaction(async |tx| {
    let carol = User::create(NewUser { .. }).exec(tx).await?;
    Post::create(NewPost { user_id: carol.id, .. }).exec(tx).await?;
    Err(Error::msg("rollback please"))
}).await;
```

(Lead's note: the sketch declares `body: String` but the BRIEF schema has `body` NULL; it should be `Option<String>`.)

## 2.2 Core types and what the macro generates

```rust
pub trait Model: Sized + Send + Unpin + 'static {
    type Key;
    const TABLE: &'static str;
    const COLUMNS: &'static [&'static str];
    fn decode<R: Row>(row: &R, base: usize) -> Result<Self, Error>;   // positional
}
pub struct Column<M, T> { name: &'static str, _p: PhantomData<fn() -> (M, T)> }
pub struct Cond<S>  { node: CondNode, _scope: PhantomData<fn() -> S> }   // S = model or join scope
pub struct Query<M, S = M, L = ()> { .. }                                // L = loaded relations
pub struct With<M, L> { model: M, loaded: L }                            // Deref<Target = M>
pub trait Executor { /* owned by Loco; enum-backed */ }
```

Per model the macro emits: `impl Model` with a positional decoder; one `Column<M, T>` constant per field; `NewX` (required fields only) and a create builder with a setter per optional field; an update builder with a setter per column; a marker type per relation and an accessor trait gated on that marker being in `L`; static SQL per dialect for find-by-key, insert, delete, select-all.

## 2.3 Compile time versus run time, against the seven probes

| Probe | This design | Borrowed from | Measured precedent |
|---|---|---|---|
| p1 votes vs string | compile error | Laravel `ComparableTo<T>` | `B/laravel/probes/p1.err.txt`: "a `i64` column can't be compared with `&str`" |
| p2 nonexistent column | compile error | Laravel | `p2.err.txt` E0599 |
| p3 users column on posts | compile error via `Cond<S>` | Diesel `AppearsOnTable` idea, one type parameter instead of nine | Diesel E0271; **unverified** here |
| p4 create without title | compile error E0063 | Diesel `NewPost` literal | `B/diesel/probes/out/p4.txt` |
| p5 read unloaded relation | compile error (accessor absent) | new | **unverified**, needs trybuild |
| p6 `None` to non-null | compile error | Laravel `FillValue`, Toasty `Assign` | `p6.err.txt`, `B/toasty/probes/out/p6.txt` |
| p7 timestamp vs integer | compile error | Laravel, Toasty | `p7.err.txt`, `p7.txt` |

Laravel reaches p4 through a const-evaluation panic (E0080, `B/laravel/probes/p4.err.txt`). The struct literal is preferred: plain Rust, and the error names the field.

Run time by design: uniqueness and foreign-key violations, not-found, anything through the raw SQL escape hatch.

## 2.4 Hot path and the crates underneath

- **Fixed-shape statements**: SQL assembled once from static pieces; binds go straight into the driver's argument buffer through its `Encode` (`X/sqlx-core/src/encode.rs:30`); rows decode by index through `Decode` (`decode.rs:65`). No `Value`, no column-name lookup. sqlx's statement cache is keyed by SQL string (`X/sqlx-core/src/common/statement_cache.rs:6-8`), so stable strings hit it.
- **Composed queries**: a small owned AST written by a per-dialect writer into a collector that receives typed binds. This is Arel's visitor/collector split with the collector generic over the driver's argument type, which sea-query does not offer (`SQ/src/prepare.rs:7-8`).
- **Backend dispatch**: an enum, as Sea-ORM (`SO/src/database/db_connection.rs:130-143`) and Laravel (`neutral/row.rs:144-154`) do.
- **Driver**: sqlx first, because Loco and Sea-ORM already hold sqlx pools (`loco/Cargo.toml:175-178,280`). The `Executor` trait must be Loco's own and expose no sqlx types, because of the SQLite measurement in section 5 and the worker-thread hop (`X/sqlx-sqlite/src/connection/worker.rs:32,108-115`).
- **DDL and migrations**: stay on sea-query through `sea-orm-migration` (`loco/Cargo.toml:330`; `loco/src/schema.rs`, 1,114 lines).

## 2.5 Rails and Ruby idioms not to port

| Idiom | Why not | Evidence |
|---|---|---|
| Lazy loading on first access | Hidden queries; needs an ambient connection in Rust | `L/crates/database/src/db.rs:575-582` |
| Hash and string conditions | Run-time checked only | `R/lib/active_record/relation/query_methods.rb:2028-2060` |
| Dirty tracking by snapshot | A builder writes the same UPDATE | AR, Laravel and Toasty all emit `SET title, updated_at` (`out.json`, `sql.update`) |
| Implicit transaction per save | AR's one-column update is four statements | `B/activerecord/out.json` `sql.update` |
| Callbacks on the model trait | Makes every write path dynamic | Laravel `Model: Hooks` |
| Ambient connection and transaction joining | Panics outside a scope | `B/laravel/probes/p0_no_app.run.txt` |
| Dynamic finders, `default_scope`, STI, polymorphic relations | No static shape | Laravel's `model/morph.rs` is 1,441 lines |

## 2.6 Coexistence with Sea-ORM in existing Loco apps

- `AppContext.db` is a Sea-ORM `DatabaseConnection` (`loco/src/app.rs:261-266`). The new layer can take the same pool through `get_postgres_connection_pool()` / `get_sqlite_connection_pool()` (`SO/src/database/db_connection.rs:1244,1257`).
- Shared transactions are the hard part. `DatabaseTransaction.conn` is private (`SO/src/database/transaction.rs:62-68`), so a Sea-ORM transaction can be shared only by sending statements through `ConnectionTrait` (`SO/src/database/connection.rs:26-58`) and reading raw rows with `try_as_sqlite_row` / `try_as_pg_row` (`SO/src/executor/query.rs:293-313`). That path converts binds to `Value`, so mixed transactions lose the typed hot path.
- Migrations do not change (`loco/src/db/migrate.rs:44`).
- Loco already runs raw sqlx beside Sea-ORM for the SQLite queue (`loco/src/bgworker/sqlt.rs:273-280`).
- Blast radius of removing Sea-ORM instead: 221 `sea_orm` references in 27 files under `loco/src`, plus generators, templates and a 1,904-line skills index.

## 2.7 Anchoring the build so agents can do it

| Anchor | Size | Use |
|---|---|---|
| Rails Guides code blocks | 506 Ruby blocks across six Active Record guides (`rails/guides/source`) | each becomes a doctest or an explicit "not ported" entry |
| ActiveRecord tests | 453 files, about 11,422 test methods | conformance manifest: ported, not applicable, deferred |
| Arel tests | 61 files, about 754 cases, 7,407 lines (`R/test/cases/arel`) | SQL-string conformance for the dialect writer |
| Compile-fail suite | p1 to p7 plus variants | trybuild; error text is part of the contract (Diesel keeps 133 such cases, `B/diesel/REPORT.md` item 10) |
| Lint gates | clippy `disallowed-types` for `sea_query::Value` in the hot-path crate | keeps the mud out |
| API scan | rustdoc JSON, as `loco/skills/loco/api-index.md` already is | fails on public `dyn Any`, `Value`, or sqlx types |
| Performance budget | b1 to b5 against the raw driver in CI | see section 5 on the baseline |

## 2.8 Sizing (estimates)

Reference: Laravel's database crate is 38,105 lines plus 6,662 of macros, written in about eight weeks, mostly by an agent.

| Piece | Lines |
|---|---|
| Runtime | 8,000 to 12,000 |
| Macro | 4,000 to 6,000 |
| Tests and conformance | 20,000 to 30,000 |
| Loco integration | 3,000 to 5,000 |

Scenario-complete v0: two to three agent-weeks. Parity with current Loco usage of Sea-ORM: eight to twelve weeks. The long tail is open-ended.

# Part 3. Options

## (a) Keep Sea-ORM 2.0 as is

- Lowest cost. Loco uses none of the 2.0 surface: a grep for `sea_orm::model`, `schema-sync`, `entity-registry`, `COLUMN.` across `loco/src`, `loco-gen/src`, the starter template and the skills returned nothing.
- Cannot fix: `Value` per bind, string-keyed decode per row, unloaded relations that read as empty, the classic column API accepting any value type.
- Starter friction: the generated `users.rs` is 382 lines of `ActiveValue::Set(..)` and manual `begin`/`commit` (`loco/loco-new/base_template/src/models/users.rs:53-378,237-263`).
- Governance: 186 commits in twelve months, 123 from one person.

## (b) Adopt another ORM wholesale

- **Laravel's crate: no.** Self-described internal crate ("Depend on `laravel-rust` instead"), lib name `laravel`, `doc = false`, re-exports all of core (`L/crates/database/Cargo.toml`; `L/crates/database/src/lib.rs`), references about fourteen core modules by path. MIT, v0.1.3, eight weeks old, ambient connections.
- **Toasty: not now.** No aggregates, 187 `todo!`/`unimplemented!` in the three core crates, seven minor releases from 2026-04-27 to 2026-09-25, non-sqlx SQLite and Postgres drivers so Loco's pool cannot be shared. Most active project (769 commits in twelve months); re-evaluate at 1.0.
- **Diesel: no.** Sync core, async SQLite only via wrapper, no `has_many`, highest compile cost. It is the performance ceiling in the one benchmark available.

## (c) Loco-owned layer replacing Sea-ORM

Reaches every design goal, at the full 2.8 budget plus rewriting 221 references, generators and every app's models, and a migration replacement. Not justified before the spike produces numbers.

## (d) Hybrid, staged (recommended)

1. Now: move generators and the starter to Sea-ORM 2.0's typed surface.
2. Two-week spike: the Part 2 front-end for the BRIEF scenario on SQLite and Postgres, sharing the pool, with the 2.7 gates and the Part 4 cut.
3. Decide on evidence: continue to parity, or stop and keep step 1.

Risks: two model APIs during transition; mixed transactions fall back to the `Value` path; the p5 type-state design may produce unreadable errors.

# Part 4. Can we cut an existing ORM above its foundation?

Yes for one layer, no for the rest.

## 4.1 sqlx as the base

1. Boundary: `Executor` (`X/sqlx-core/src/executor.rs:53`), `Encode` (`encode.rs:30`), `Decode` (`decode.rs:65`), `FromRow` (`from_row.rs:309`), pools, transactions.
2. Public and documented. Version 0.9.1, so minors may break.
3. About 396 test attributes under `tests/`; CI runs Postgres, MySQL, MariaDB via docker-compose (`X/tests/docker-compose.yml`).
4. Forces: async; one type per database, so a backend enum; `sqlx::Error`; on SQLite every operation crosses a channel to a worker thread.
5. Saves: protocols, pooling, TLS, statement cache, type mapping (58,700 lines). No SQL generation.

Verdict: right base for Postgres. For SQLite see section 5.

## 4.2 sea-query

1. Boundary: statement structs and `build_any(&impl QueryBuilder) -> (String, Values)` (`SQ/src/query/traits.rs:7-12`).
2. Public, documented, 1.0.2.
3. 669 `#[test]` attributes and about 382 doc examples, all SQL-string assertions. Own live-database CI **unverified**; Sea-ORM's CI does run them (`SO/.github/workflows/rust.yml:448-596`).
4. Forces: every parameter is a `Value`; boxed expression tree; SQL string rebuilt per query; no preparable/retryable notion (`grep -rn "preparable\|retryable" SQ/src` = 0).
5. Saves: quoting, escaping, placeholders, `RETURNING`, `ON CONFLICT`, all DDL for three dialects (35,309 lines; 94 `prepare_*` methods).

Verdict: keep for DDL, migrations, escape hatch. Not on the model hot path.

## 4.3 Sea-ORM executor layer

Boundary `ConnectionTrait`, `Statement { sql, values, db_backend }`, `DatabaseConnection`, `DatabaseTransaction` (`connection.rs:26-58`; `statement.rs:14-23`). Public, robust. Forces `Values`, `DbErr` (`SO/src/error.rs:19`), `QueryResult`, and a pool acquire plus metric callback per statement (`SO/src/driver/sqlx_sqlite.rs:230-241`). Verdict: the interop adapter, not the primary base.

## 4.4 Diesel query builder and backend

Extension points are gated behind `i-implement-a-third-party-backend-and-opt-into-breaking-changes` (`D/diesel/Cargo.toml:108`; 272 occurrences). Sync; its type-level AST would dictate our public types. Reject.

## 4.5 toasty-core, toasty-sql, drivers

Serializer needs a Toasty schema (`T/toasty-sql/src/serializer.rs:42`); driver contract is key-value shaped; values are `stmt::Value`; 0.11 with breaking minors. Reject.

## 4.6 Laravel `db::builder`

21,096 lines inside an internal crate with ambient connection resolution. Reject as a dependency; mine for ideas.

## 4.7 Arel, as a design to port

From source:

- Size: 5,215 lines in 80 files; about 90 node classes declared with `class`, more generated by `const_set` (`R/lib/arel/nodes/binary.rb`, `unary.rb`).
- Table and Attribute: `Table#[]` returns an `Attribute`, a `Struct.new :relation, :name` with predications mixed in (`R/lib/arel/table.rb:102`; `attributes/attribute.rb:5-10`); about forty predicates (`predications.rb`); types come from a runtime type caster (`table.rb:122-126`).
- Visitors: `ToSql` is 1,088 lines; PostgreSQL 161, MySQL 122, SQLite 100 override a handful of methods each. The adapter picks the visitor (`R/lib/active_record/connection_adapters/sqlite3_adapter.rb:964`, `postgresql_adapter.rb:1365`).
- Binds and quoting: the visitor writes into a collector; a bind is `collector.add_bind(value, &bind_block)` (`to_sql.rb:792-806`), yielding `?` by default and `$n` on Postgres (`to_sql.rb:787`; `postgresql.rb:142-146`). Identifiers are quoted by the connection (`to_sql.rb:782-785,916-924`). Collectors total 160 lines and carry `preparable` and `retryable` flags (`collectors/sql_string.rb:8`).
- Where ActiveRecord sits: `where(votes: 10)` calls `_where!` (`relation/query_methods.rb:1322-1336`), then `build_where_clause` (2021), then for a Hash `predicate_builder.expand_from_hash` (2054). `PredicateBuilder#build` wraps the value in a `QueryAttribute` carrying the column's type caster and calls `attribute.eq(..)` (`relation/predicate_builder.rb:100-110,128-130`; `predicate_builder/basic_object_handler.rb:10-13`). Predicates accumulate in a `WhereClause` (`relation/where_clause.rb:10-19,67-73`). Nothing hits the database until `load` (`relation.rb:1241-1248`); `build_arel` then assembles the `SelectManager` (`query_methods.rb:2119-2131`) and `visitor.compile(arel, collector)` returns SQL and binds (`connection_adapters/abstract/database_statements.rb:23-45`).
- Status in Rails: private API (`module Arel # :nodoc: all`, `R/lib/arel/nodes/node.rb:3`).

Judgement:

1. **Is the layering right?** Yes as architecture. Two caveats from Rails itself: it needs a statement cache to skip AST construction, which supports building fixed-shape statements without an AST; and the lazy `Relation` that loads on enumeration is the idiom 2.5 rejects. Keep the composition, make execution explicit.
2. **Closest Rust crate?** sea-query. `SelectStatement`/`SelectCore` map to `SelectStatement`; `Binary`/`Unary`/`Function`/`Case`/`Window`/`With` map to `Expr::{Binary, Unary, FunctionCall, Case, WindowFunction}` and `query/{window,with}.rs`; `Visitors::ToSql` plus subclasses map to `QueryBuilder` plus backend impls (`SQ/src/backend/query_builder.rs:66`); `add_bind` maps to `SqlWriter::push_param`. sea-query adds `OnConflict`, `Returning` and DDL. It lacks Arel's best idea, the pluggable collector: its sink takes only `Value`, with no preparable/retryable flags. toasty-core is further away: its expressions include model-level nodes (`Reference`, `Project`, `Record`, `IsVariant`, `Let`, `Match`; `T/toasty-core/src/stmt/expr.rs:40-167`) and a `Source::Model` vs `Source::Table` split (`stmt/source.rs:26-32`); it is ActiveRecord and Arel fused, with a planner.
3. **What survives typing?** The layering, the dialect-override pattern (a trait with default methods, about one hundred lines per dialect) and the collector. `Attribute` becomes `Column<M, T>`; the runtime type caster disappears; predicates return `Cond<S>`; the node set shrinks to what the typed front-end can produce.
4. **Better anchor than adopting sea-query?** For the DML writer, yes: 5,215 lines, with SQL-string tests that port directly (about 754 cases; `to_sql_test.rb` 149, `postgres_test.rb` 45, `mysql_test.rb` 25, `sqlite_test.rb` 11). Limits: the tests build untyped nodes, so many need rewriting through the typed API or a test-only untyped builder, and Arel has no DDL (its managers are select, insert, update, delete only).

## 4.8 Does a tight ORM need the whole stack?

| Property | Layer that decides it | Borrowable? |
|---|---|---|
| Typed binds, no intermediate | user API down to the driver's `Encode` | No: sea-query, Sea-ORM and Toasty all insert a `Value` |
| Decoding, no intermediate | row trait and macro decoder | No |
| Compile time | macro output; no type-level AST | No |
| Error quality | the public traits, to carry `#[diagnostic::on_unimplemented]` as Laravel does (`L/crates/database/src/model/mod.rs:267`) | No |
| Dialect DDL, quoting | SQL writer | Yes: sea-query |
| Pooling, protocol, TLS, statement cache | driver | Yes: sqlx |
| Migration bookkeeping | runner | Yes: sea-orm-migration |

## 4.9 Ranked cut points

1. Own everything above the driver for model CRUD, with an Arel-shaped typed DML writer; sqlx behind a Loco-owned `Executor`.
2. sea-query for DDL, migrations and ad hoc queries.
3. Sea-ORM `ConnectionTrait` as the adapter for shared transactions and gradual migration.
4. Arel's test expectations as the writer's conformance suite (a design anchor, not a dependency).
5. Diesel internals, toasty-core, Laravel's builder: reject.

# 5. Evidence from the other agents (partial)

Files present at 14:08 on 2026-12-02:

| ORM | out.json | bench.json | probe outputs | REPORT.md |
|---|---|---|---|---|
| sqlx-raw | yes | yes | none | no |
| Diesel | yes | yes | p1 to p7 | yes |
| ActiveRecord | yes | yes | none | no |
| Sea-ORM | yes | no | sources only | no |
| Laravel | yes | no | p0 to p7 | no |
| Toasty | yes | no | p1 to p7 | no |

**Scenario**: all six give the same filter (`["B1","A2"]`), counts (alice 3, bob 1) and pagination (`["A3","B1"]`, total 4). Toasty's count is hand-written SQL. Eager loading is two statements per direction wherever the ORM drives it; Toasty uses `EXISTS (.. VALUES ..)` instead of `IN`.

**Benchmarks, SQLite, microseconds per operation (median of 5)**:

| | sqlx raw | Diesel (sync, release) | ActiveRecord |
|---|---|---|---|
| b1 find by key | 91.3 | 3.65 | 59.4 |
| b2 list 100 | 1,353 | 142 | 567 |
| b3 insert | 142 | 45.8 | 546 |
| b4 update one column | 118 | 16.7 | 350 |
| b5 eager, 100 users | 15,647 | 1,463 | 15,158 |

Raw sqlx is 25 times slower than Diesel on b1 and slower than ActiveRecord on b1, b2 and b5. Unresolved: Diesel's report says release build, sqlx's notes do not, and the shared `target/release/bench` had been overwritten, so the sqlx build profile is **unverified**; workload parity is also unconfirmed. The worker-thread hop is a plausible mechanism, not a shown cause.

**Probes** (C compile error, R runtime error, P panic, S silently wrong, N not expressible):

| | p1 | p2 | p3 | p4 | p5 | p6 | p7 |
|---|---|---|---|---|---|---|---|
| Diesel | C | C | C | C | N | C | C |
| Laravel | C | C | R | C | P | C | C |
| Toasty | C | C | S | R | P | C | C |
| Sea-ORM | pending | pending | pending | pending | pending | pending | pending |

Diesel variants: a column-tuple insert without title fails at run time (p4b), and `body = None; save_changes()` silently keeps the old value (p6b). Laravel also panics when a query runs outside an application scope (p0).

# Pending evidence

| Measurement | How it could change the recommendation |
|---|---|
| Re-run sqlx-raw b1 to b5 with a confirmed release build and Diesel's data | If the gap closes, sqlx stays the single base. If it holds, the spike must include a rusqlite-backed SQLite executor and "near raw sqlx" is the wrong SQLite target |
| Sea-ORM b1 to b5 | If within about 20 percent of raw sqlx, the performance case for owning the hot path disappears and step 1 of (d) may be enough |
| Laravel b1 to b5 | Shows what index decoding without `Value` costs in practice |
| Any Postgres benchmark | Everything measured is SQLite; network latency may hide all ORM overhead |
| Sea-ORM probes, classic and typed variants | If the 2.0 typed API rejects p1, p3, p7, option (a) plus step 1 closes most of the typing gap |
| trybuild spike of `Cond<S>` and `With<M, L>` | If p3 or p5 cannot be a readable compile error, fall back to `Result`-returning accessors and the design loses its main advantage over Laravel's |
| Clean and incremental compile time per ORM (only Diesel measured: 30.6 s cold, under contention) | Decides whether the macro budget in 2.8 is acceptable |
| Laravel CI database matrix; sea-query live-database CI | Both unverified; affect how far their behaviour can be trusted as a reference |

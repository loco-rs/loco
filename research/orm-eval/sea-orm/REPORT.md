# Sea-ORM 2.0.4 — Loco ORM evaluation

Crate: `$BENCH/sea-orm`, written as B below. Dependencies come from crates.io: `sea-orm = "=2.0.4"` and `sea-orm-migration = "=2.0.4"`, with features `sqlx-sqlite`, `runtime-tokio-rustls` and `macros` (`B/Cargo.toml`). These are the versions Loco uses.

Source citations use the 2.0.4 registry copy, written as R:
`R = /root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/sea-orm-2.0.4`

The clone at `ext/sea-orm` is newer than 2.0.4 (72 files differ), so I use it only for git history, CI and test counts. sea-query citations come from the `sea-query-1.0.2` registry copy.

Build times: skipped per maintainer.

## 1. What the user writes per table

There are two entity formats, and I implemented both.

**Compact format (what Loco generates).** This is what `cargo loco db entities` emits; the reference is `/home/user/loco/tests/golden/saas/src/models/_entities/*.rs`. Per table you get:
- a `Model` struct. Deriving `DeriveEntityModel` generates `Entity`, `Column`, `PrimaryKey` and `ActiveModel`.
- an `enum Relation`, plus one `impl Related<_>` per relation.
- one generated file per table in `_entities/`, plus `mod.rs` and `prelude.rs`.
- one hand-written wrapper in `models/<t>.rs` with the `ActiveModelBehavior` impl and any finders.

Line counts (`wc -l`):

| File | Lines |
|---|---|
| `B/src/models/_entities/users.rs` | 26 |
| `B/src/models/_entities/posts.rs` | 36 |
| `B/src/models/_entities/mod.rs` | 3 |
| `B/src/models/_entities/prelude.rs` | 2 |
| `B/src/models/users.rs` | 10 |
| `B/src/models/posts.rs` | 6 |
| `B/src/models/mod.rs` | 3 |

`posts.rs`:

```rust
#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Eq)]
#[sea_orm(table_name = "posts")]
pub struct Model {
    #[sea_orm(primary_key)] pub id: i64,
    pub user_id: i64, pub title: String,
    #[sea_orm(column_type = "Text", nullable)] pub body: Option<String>,
    pub votes: i64, pub published_at: Option<DateTimeWithTimeZone>,
    pub created_at: DateTimeWithTimeZone, pub updated_at: DateTimeWithTimeZone,
}
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(belongs_to = "super::users::Entity", from = "Column::UserId",
              to = "super::users::Column::Id", on_update = "Cascade", on_delete = "Cascade")]
    Users,
}
impl Related<super::users::Entity> for Entity { fn to() -> RelationDef { Relation::Users.def() } }
```

**Dense format (`#[sea_orm::model]`).** The 2.0 docs call this "the recommended way to define an entity in SeaORM 2.0" (`R/src/entity/mod.rs:24-26`). Relations are fields on the model:
- `B/src/dense/users.rs` (18 lines): `#[sea_orm(has_many)] pub posts: HasMany<super::posts::Entity>`
- `B/src/dense/posts.rs` (22 lines): `#[sea_orm(belongs_to, from = "user_id", to = "id", ...)] pub user: BelongsTo<super::users::Entity>`

The dense format also generates `ModelEx`, an `EntityLoader` and a typed `COLUMN` constant. The compact format has no `COLUMN` constant; probe p1c fails with `error[E0425]: cannot find value COLUMN`.

**Source of truth.** In Loco, the migrations are the schema (`B/src/migration/m20260101_00000{1,2}_*.rs`, 33 and 50 lines). Entities are then regenerated from the live database by sea-orm-cli. Sea-ORM 2.0 can also work the other way, syncing the schema from the entities (`R/README.md:184-198`). What Loco generates by default beyond the compact format is unverified.

## 2. Query API: what is checked at compile time vs runtime

- The classic column API (`ColumnTrait`) takes any `V: Into<Value>` (`R/src/entity/column.rs:13-21`, `135-138`, `180-183`), so any value type compiles against any column.
- The typed `COLUMN` constants restrict values with trait bounds such as `NumericValue` and `DateTimeLikeValue` (`R/src/entity/column/types.rs:123`, `259`, `298`).

| Probe | Classic API (compact, what Loco uses) | Typed `COLUMN` (dense) |
|---|---|---|
| p1: `votes > "10"` | Compiles. Returns `Ok(["A2","A3","B1"])`, correct only because SQLite's INTEGER affinity converts the string (`data/p1.run.txt`). | Compile error `E0277: the trait bound '&str: NumericValue' is not satisfied`, 33 lines (`data/p1t.build.txt`). |
| p2: `Column::Subject` | Compile error `E0599: no variant ... named 'Subject' found for enum ...posts::Column`, 8 lines. | Same. |
| p3: filter posts on `users::Column::Email` with no join | Compiles. Runtime error `SqliteError { code: 1, message: "no such column: users.email" }` (`data/p3.run.txt`). | Compiles; same runtime error (p3t). |
| p4: create post without `title` | Compiles. Runtime error `SqliteError { code: 1299, message: "NOT NULL constraint failed: posts.title" }` (`data/p4.run.txt`). | Same. |
| p5: read `post.user` | Compact: `E0609: no field 'user' on type ...posts::Model`, 10 lines. `find_related` always runs a query. | Dense: compiles. Without `.with(..)`, `user` is `Unloaded`, `as_ref()` returns `None` and `posts.len()` returns 0. **Silently wrong** (`data/p5d.run.txt`). |
| p6: `title = Set(None)` | Compile error `E0308: mismatched types`, 25 lines. | Same. |
| p6b: dynamic `am.set(Column::Title, Value::String(None))` | Compiles, then **panics**: `Failed to set value for (DynIden("posts"), DynIden("title")): Type("Value type mismatch")` (`data/p6b.run.txt`). | — |
| p7: `published_at > 5` | Compiles. Returns `Ok([])`; **silently wrong**, because the timestamp is stored as TEXT (`data/p7.run.txt`). | Compile error `E0277: the trait bound '{integer}: DateTimeLikeValue' is not satisfied`, 32 lines (`data/p7t.build.txt`). |

How p1 and p7 behave on Postgres is unverified.

## 3. Relations

- **Declaration.** Compact: a `Relation` enum plus `Related` impls. Dense: `HasMany`, `HasOne` and `BelongsTo` fields on the model.
- **Eager-loading query counts** (from `out.json` → `eager.statement_counts`):

| Method | Queries | Notes |
|---|---|---|
| `find_with_related` | 1 | LEFT JOIN, then orders by primary key (`R/src/query/join.rs:76-82`, `R/src/query/combine.rs:165-168`). The ORDER BY repeats a column: `"users"."id" ASC, "users"."id" ASC, "posts"."title" ASC`. |
| `LoaderTrait::load_many` | 2 | `WHERE "posts"."user_id" IN (1, 2)` (`R/src/query/loader.rs:99`). |
| `find_also_related` | 1 | |
| Dense `Entity::load().with(..)` | 3 | Same count in both directions. |

- **Nested levels** work through the dense loader or repeated `load_many`. I did not benchmark depth.
- **Reading an unloaded relation:**
  - Compact: a compile error.
  - Dense: it looks empty. `HasMany::is_empty` returns true, `len` returns 0 and `iter` is empty (`R/src/entity/compound/has_many.rs:48-53`, `64-69`, `183-190`). `BelongsTo::as_ref` returns `None` (`R/src/entity/compound/belongs_to.rs:108-113`). Only `is_loaded()` tells you it was never loaded.

## 4. Connection

The connection is always passed explicitly as `&C: ConnectionTrait`, e.g. `.one(db)` or `.insert(db)` in `B/src/scenario.rs`. There is no global connection. The sea-ql.org docs say "there is no singleton (global context) in SeaORM" (fetched before the no-browse rule). Transactions are closures over the same trait (`R/src/database/connection.rs:216-223`).

## 5. Writes

- **Create:** build `ActiveModel { field: Set(..), ..Default::default() }` and call `.insert(db)`. The SQL uses `RETURNING` for all columns (`out.json` → `sql.seed`).
- **Update:** `into_active_model()`, set the changed fields, then `.update(db)`. Each field has a state (Set, Unchanged or NotSet; `R/src/entity/active_value.rs:7-17`), and only Set fields are written:

  ```sql
  UPDATE "posts" SET "title" = 'A1-edited' WHERE "posts"."id" = 1 RETURNING "id", ...
  ```

  (`out.json` → `sql.update`). The `before_save` hook Loco generates would also add `updated_at` to every update; I left it out (`B/src/models/posts.rs`).
- **Bulk:** `insert_many` (`R/src/entity/base_entity.rs:706`), `update_many` (line 889) and `delete_many` (line 994).

## 6. Row decoding path

The derived `FromQueryResult` calls `try_get_nullable` with each column name as a string (`sea-orm-macros derives/model.rs:103-140`). That goes through `QueryResultRow::SqlxSqlite` (`R/src/executor/query.rs:31-48`) to sqlx's `row.try_get(name)`. There is no intermediate map of `Value`s. With a join prefix, each column name is built with `format!`, one allocation per column per row (`R/src/executor/query.rs:63-69`).

## 7. Dynamic representations on the hot path

- **Queries** are built as a sea-query syntax tree:
  - `SelectStatement` (sea-query `query/select.rs:41-53`)
  - the `Expr` enum (`expr/enum.rs:21`)
  - identifiers as `DynIden(Cow<'static, str>)` (`types/iden/core.rs:74`)
- **The SQL string is rebuilt on every call.**
- **Values** are a `Value` enum (`value.rs:241`) held in `Values(Vec<Value>)` (`value.rs:1050`). They are converted to sqlx bind values at execution (`R/src/driver/sqlx_sqlite.rs:329-334`).
- **ActiveModel** fields are `ActiveValue`s. The generic `set`/`get` go through `Value`, and that path can panic (p6b).
- **Row decoding** looks columns up by string (§6).

## 8. Migrations, async model, backends

- **Migrations** use sea-orm-migration. A `Migrator` lists `Box<dyn MigrationTrait>`, each with a DSL-based `up`/`down`, and applied versions are recorded in the `seaql_migrations` table.
  - `DeriveMigrationName` takes the name from the `file!()` stem (`sea-orm-macros derives/migration.rs:22`), so each migration must be in its own file.
- **Async model:** async only, on tokio or async-std via sqlx (`R/Cargo.toml:96-110`). The clone also has a generated blocking copy, sea-orm-sync.
- **Backends:** MySQL, MariaDB, Postgres and SQLite via sqlx, SQLite via rusqlite, plus mock and proxy backends (`R/Cargo.toml:79`, `91`, `114`, `134-146`).

## 9. Size

Counted with `find <dir> -name '*.rs' | xargs cat | wc -l` in the clone:

| Directory | Lines | Notes |
|---|---|---|
| `src` | 49,302 | |
| `sea-orm-macros/src` | 12,870 | proc-macro |
| `sea-orm-migration/src` | 2,718 | |
| `sea-orm-codegen/src` | 9,338 | |
| `sea-orm-cli/src` | 1,790 | |
| `sea-orm-sync/src` | 47,920 | generated |
| `sea-query/src` | 35,309 | |
| `sea-query-derive/src` | 2,339 | proc-macro |
| `sea-query-sqlx/src` | 1,246 | |

My example's `Cargo.lock` has 309 packages (`grep -c '^name = '`).

## 10. Tests

There are 561 test functions, not counting doctests:

```
grep -rE '^\s*#\[(tokio::test|test|async_std::test|smol_potat::test|sea_orm_macros::test)\]' --include=*.rs src tests sea-orm-macros sea-orm-migration sea-orm-codegen sea-orm-cli | wc -l
```

That is 375 `#[test]`, 166 `#[sea_orm_macros::test]` and 20 `#[tokio::test]`.

CI (`.github/workflows/rust.yml`, 620 lines) runs against:

| Backend | Lines |
|---|---|
| SQLite in memory | 333-364 |
| rusqlite | 366-390 |
| MySQL lts and 5.7 | 448-462 |
| MariaDB lts | 490-504 |
| Postgres 14 and 16 (nextest) | 582 onward |

Some runs are partial, selected by keywords in the commit message (lines 34-44, 86-93). Doctest counts are unverified.

## 11. Friction I hit

1. Two migrations in one file fail at runtime with `UNIQUE constraint failed: seaql_migrations.version`, because both get the name from `file!()`. Fixed by using one file per migration, which is Loco's layout anyway.
2. `EntityLoaderTrait` is not in the prelude. `filter_by_id` on the dense loader does not resolve until you add `use sea_orm::EntityLoaderTrait`.
3. Compact entities, which Loco generates, have no typed `COLUMN` constant (p1c). The compile-time safety in §2 only comes with the dense format.
4. `set_metric_callback` (`R/src/database/db_connection.rs:745-768`) never sees BEGIN, COMMIT or ROLLBACK (`R/src/database/transaction.rs` around lines 94-99 and 297-302). The `txn` SQL in `out.json` is therefore missing those statements.
5. On SQLite, timestamps are stored as TEXT (`'2026-01-01 00:00:00.000000 +00:00'`), which is why p7 is silently wrong.
6. Loco's `before_save` adds `updated_at` to every update. This comes from Loco, not Sea-ORM.
7. `migrate` ran `CREATE TABLE IF NOT EXISTS seaql_migrations` 4 times for 2 migrations (`out.json` → `sql.migrate`).
8. The bench's WAL file reached 315,418,992 bytes, meaning it was never checkpointed back down. The cause is unverified.

Nothing in the scenario was impossible.

## 12. Lines of code

| Part | Lines |
|---|---|
| `scenario.rs` | 245 |
| Compact entities | 67 |
| Model wrappers | 19 |
| Dense entities | 42 |
| Migrations | 101 |
| `lib.rs` | 19 |
| `main.rs` | 64 |
| `bench.rs` | 156 |
| **Total** | **713** |

## Benchmark (`B/bench.json`, --release, median of 5 runs, µs/op)

Settings: default `ConnectOptions`, WAL, `synchronous=NORMAL`. The SQLite pool defaults to one connection (`R/src/driver/sqlx_sqlite.rs:91-92`).

| Benchmark | µs/op |
|---|---|
| b1 find post by primary key | 66.9 |
| b2 list 100 posts | 588.2 |
| b3 insert one post | 110.5 |
| b4 update one column | 76.4 |
| b5 eager load, `load_many` | 155,016 |
| b5 variant: `find_with_related` | 289,717 |
| b5 variant: dense loader | 191,140 |

**Caveat on b5:** it runs after b3, so the posts table holds 26,000 rows across 100 users. A read-only sqlite3 check returned `(26000, 100, 1, 100)`. Each b5 op therefore decodes about 26,100 rows (about 5.9 µs per row), not 1,100.

Individual runs varied a lot because the machine was shared: b3 ranged 56.5–204.9 and b2 374.8–718.1 (`data/bench.stderr`).

## 13. Feature matrix vs ActiveRecord

| Feature | Status | Evidence / what is missing |
|---|---|---|
| belongs_to | yes | `belongs_to` relation / `BelongsTo` field |
| has_one | yes | `HasOne` (`R/src/entity/mod.rs:10-11`) |
| has_many | yes | `HasMany` (same lines) |
| has_many :through | yes | `Linked` (`R/src/entity/link.rs:18`); dense `has_many, via = ".."` |
| many-to-many | yes | junction table via `Related::via()` or dense `via =` |
| polymorphic | no | `grep` finds nothing |
| self-referential | yes | `Linked`, `load_self` (`R/src/query/loader.rs:39`) |
| eager loading, nested | yes | §3 |
| scopes | partial | no named-scope DSL; use plain functions on `Select<E>` or `Condition` |
| validations | no | none in Sea-ORM; Loco adds `Validatable` |
| callbacks | yes | `before_save`, `after_save`, `before_delete` (`R/src/entity/active_model.rs:1083`, `1092`, `1104`); no `after_commit` |
| enums | yes | `ActiveEnum` (`R/src/entity/active_enum.rs:112`) |
| timestamps auto-set | no | Loco's `before_save` sets `updated_at`; `created_at` is manual |
| soft delete | no | `grep` finds nothing |
| optimistic locking | no | `grep` finds nothing |
| upsert / ON CONFLICT | yes | `on_conflict` (`R/src/query/insert.rs:215`, `221`) |
| bulk insert | yes | `insert_many` (`R/src/entity/base_entity.rs:706`) |
| find_each | yes | `stream` (`R/src/database/connection.rs:87`), `cursor_by` (`R/src/executor/cursor.rs:388`), paginator |
| pagination | yes | `paginate` / `fetch_page` / `num_items` (`R/src/executor/paginator.rs:281`; `out.json`) |
| aggregates | yes | `select_only`, `column_as`, `group_by`, `having` (`R/src/query/helper.rs:29`, `91`, `314`); `out.json` → count |
| subqueries | yes | sea-query `in_subquery` (`expr/trait.rs:500`) |
| joins with typed select | yes | `find_also_related` returns `(A, Option<B>)`; `into_tuple` and `into_partial_model` (`R/src/executor/select.rs:536`, `316`) |
| raw SQL, typed decoding | yes | `from_raw_sql` (`R/src/executor/select.rs:266`); `into_json` (line 325) |
| nested transactions / savepoints | yes | `R/src/database/transaction.rs:32`, `140-147`; rollback exercised in `out.json` → txn |
| JSON columns | yes | `Json` (`R/src/entity/prelude.rs:26`) |
| UUID keys | yes | `Uuid` (`R/src/entity/prelude.rs:99`) |
| composite keys | yes | multiple `primary_key` fields give tuple keys; not exercised |
| counter cache | no | `grep` finds nothing |
| dirty tracking | yes | `ActiveValue` states, `is_changed` (`R/src/entity/active_model.rs:675`); §5 |
| migrations DSL + rollback | yes | `up`/`down`, `Migrator::down` (§8) |
| multiple databases | partial | several explicit connections; no per-model routing |
| read replicas | no | `grep` finds nothing; route manually |
| pool config | yes | `max_connections`, `min_connections`, `max_lifetime` (`R/src/database/mod.rs:310`, `321`, `368`) |

Beyond ActiveRecord: nested ActiveModel save (`R/README.md:163-182`), schema sync from entities (`README:184-198`) and Seaography GraphQL (`README:427-452`).

## 14. Reliability evidence

**Bug-fix volume.** The clone is shallow (`git rev-parse --is-shallow-repository` returns `true`) and has 186 commits starting 2026-06-07, so the 12-month window is truncated.
- `git log --since=2025-12-02 --until=2026-12-03 --oneline | wc -l` → 186
- `git log --since=2025-12-02 --until=2026-12-03 --oneline -i -E --grep='fix|bug' | wc -l` → **45**

CHANGELOG bug-fix bullets:

| Release | Fixes | Notes |
|---|---|---|
| Unreleased | 9 | `CHANGELOG.md:118-137` |
| 2.0.1 (2026-08-02) | 1 | |
| 2.0.2 (2026-08-12) | 1 | |
| 2.0.3 (2026-09-12) | 6 | |
| 2.0.4 (2026-09-27) | 4 | includes "chained left_join_linked wrong alias" |

That is 21 in total. The rc.20–rc.43 changelog files have 56 more bug-fix entries, but their dates cannot be checked in a shallow clone.

**Markers in the ORM crates** (2.0.4 `src`, `sea-orm-macros/src`, `sea-orm-migration/src`), counted with `grep -rn --include=*.rs -F '<marker>' | wc -l`:

| Marker | Count |
|---|---|
| `todo!` | 1 (`R/src/database/statement.rs:149`) |
| `unimplemented!` | 1 (`statement.rs:112`) |
| `unreachable!` | 40 |
| `panic!` | 53 |
| FIXME / XXX / HACK | 0 |
| `.unwrap()` | 194 |
| `.expect(` | 196 |

At least one panic is reachable from the public API: `ActiveModel::set` with a mismatched `Value` (p6b). I did not audit the other panics.

**Backends tested for real:** SQLite, rusqlite, MySQL lts and 5.7, MariaDB, Postgres 14 and 16 (lines in §10). The same `tests/` suite runs on each backend under feature flags. Whether CI asserts different behaviour per backend is unverified.

**Correctness problems I hit** (all reproducible in B):
1. **p7:** `PublishedAt.gt(5)` compiles and silently returns `Ok([])` on SQLite (`cargo run --example p7`, `data/p7.run.txt`).
2. **p1:** a string compared to `votes` passes the type check and is only right because SQLite converts it.
3. **p5d:** an unloaded dense relation silently reads as empty or `None` (`has_many.rs:48-69`, `belongs_to.rs:108-113`).
4. **p6b:** the public `set` panics on a type mismatch instead of returning an error.
5. **`find_with_related`:** the ORDER BY repeats `"users"."id" ASC` (`out.json` → `eager.sql`). Redundant SQL, but the result is correct.
6. **Metric callback:** it does not report BEGIN, COMMIT or ROLLBACK (§11.4).
7. **Migration names:** `DeriveMigrationName` collisions surface as a runtime unique-constraint failure, not a compile error (§11.1).

None of the SQL Sea-ORM generated produced a wrong result: every value in `out.json` matches the brief.

## Summary
1. Sea-ORM 2.0.4 runs the scenario correctly; updates write only changed columns, and inserts use `RETURNING`.
2. The three-type design is deliberate: `Model` for reads, `ActiveModel` with a per-field state for inserts and partial updates (`R/src/entity/mod.rs:13-19`, `active_value.rs:7-17`).
3. It is built for dynamic use: sea-query syntax tree, `Value` enum, string-keyed decoding, a dynamic module (`R/src/dynamic/mod.rs:1-8`) and Seaography (`README:427-452`).
4. Loco's compact entities use the untyped column API; p1 and p7 compile, and p7 is silently wrong on SQLite.
5. The 2.0 dense format has typed `COLUMN` constants (p1 and p7 become compile errors) and relation fields, but Loco does not generate it (p1c).
6. Dense unloaded relations silently read as empty or `None` (p5d); in compact format, reading one is a compile error (p5).
7. Eager loading takes 1, 2 or 3 queries; there is no N+1.
8. µs/op: find 66.9, list 100 588, insert 111, update 76.4; b5 is about 155 ms for about 26,000 rows (inflated by b3).
9. Broad ActiveRecord coverage. Missing: polymorphic associations, validations, soft delete, optimistic locking, counter cache, read replicas, automatic timestamps.
10. Reliability: 561 tests across 4 database engines in CI; 45 fix commits and 21 changelog fixes in the window; 1 `todo!`, 1 `unimplemented!` and 53 `panic!`, one of them reachable from the public API (p6b).

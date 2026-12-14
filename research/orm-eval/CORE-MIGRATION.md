# CORE migration: Loco on loco-orm only

Unit CORE, branch `claude/orm-unit-core`. Loco no longer depends on SeaORM,
sea-orm-migration or sea-query. The database layer is loco-orm (`loco-orm` and
`loco-orm-macros`, guide in `loco-orm/docs/guide/`) and nothing else.

## What changed

### Features (root `Cargo.toml`)

| Feature | Before | Now |
|---|---|---|
| `with-db` | SeaORM + sea-orm-migration (+ loco-orm alongside when `orm` was on) | `loco-orm` + `sqlx` and nothing else |
| `orm` | Turned on loco-orm beside SeaORM | **Kept as an alias for `with-db`** so `features = ["orm", ...]` manifests (the generators and starters unit's) keep building. New code should say `with-db`. |
| `db-sqlite` / `db-postgres` | SeaORM + sqlx drivers | loco-orm + sqlx drivers |
| `multi-tenancy` | SeaORM tenant entity traits | `with-db` + loco-orm tenant scoping |

`build.rs` no longer emits the `loco_orm_db` / `loco_any_db` cfgs: everything is
gated on `feature = "with-db"`.

### Module and API changes in `loco_rs`

| Area | Before | Now |
|---|---|---|
| ORM path | `sea_orm::*` from the prelude; loco-orm at `loco_rs::orm` | `loco_rs::orm` **is** `loco_orm` (`pub use loco_orm as orm`), unchanged path. The prelude globs `loco_orm::prelude::*` (`model`, `Db`, `Id`, `Timestamp`, `Cond`, `Uuid`, `Decimal`, ...). |
| `AppContext::db` | `sea_orm::DatabaseConnection` | `loco_orm::Db` |
| CLI entry | `cli::main::<App, Migrator>()` | `cli::main::<App>()` |
| Boot | `create_app::<H, M>()`, `run_db::<H, M>()` | `create_app::<H>()`, `run_db::<H>()` |
| Migrations | `M: MigratorTrait` type parameter, `migration/` crate | `Hooks::migrations() -> loco_orm::migrate::Migrations` (required; built with `loco_orm::migrations!`) |
| `Hooks::truncate` | required | default: `DatabaseTasks::truncate_all` (every table except `schema_migrations`) |
| `Hooks::seed` | required | default: seeds nothing (logs) |
| `Hooks::dump` | `--dump-tables` via introspection | override `Hooks::dump`; default errors with a clear message |
| `Hooks::connect_workers`, `Hooks::register_tasks` | required | defaults (no workers, no tasks) |
| `Hooks` bound | `Send` | `Send + 'static` (the test helpers box the boot future) |
| `loco_rs::db` | SeaORM connect/migrate/seed/introspect/entities | `connect(config, &clock)`, `create`, `migrate`, `down`, `redo`, `reset`, `status`, `converge`, `dump_schema`, `truncate::<M>`, `seed::<M>`, `extract_db_name` |
| `loco_rs::model` | `ModelError::DbErr`, `query` DSL, `paginate`, `TenantEntity` | `ModelError::Orm(Box<loco_orm::Error>)` (and `Error::Orm(Box<loco_orm::Error>)`; `?` still converts); `From<loco_orm::Error>` files `NotFound` → `EntityNotFound`, `UniqueViolation` → `EntityAlreadyExists`, `Validation` → `Validation`. The query DSL and `paginate` are gone: use loco-orm's `Model::query()`, `Cond`, and `.paginate(page, per_page, db)` (or keyset `.page(..)`). `TenantModel` / `TenantQueryExt` replace the SeaORM tenant traits. |
| `Authenticable` | `find_by_*(db, key)` | `find_by_api_key(key, db)` / `find_by_claims_key(key, db)` with `db: &loco_orm::Db` |
| Extractors | `Db(db): Db` | removed: use `State(db): State<Db>` (`Db: FromRef<AppContext>`) |
| `Rules` (`ValidWith`) | `unique(field, Column, value)`, `exists(field, Column, value)`, `unique_except(field, Column, value, IdColumn, id)` | `unique(field, Cond)`, `exists(field, Cond)`, `unique_except(field, Cond, this: Cond)`, e.g. `r.unique("slug", Post::slug.eq(slug))`. A `NULL` value is no longer special-cased: build the condition you mean. |
| Errors | `Error::DB(DbErr)` | `Error::Orm(loco_orm::Error)`. `NotFound` → 404 (`not_found`), `UniqueViolation`/`Stale` → 409, `Aborted` → 422, validation → the configured validation response (body shape unchanged), the rest → 500. |
| `loco_rs::schema` | sea-query table-builder helpers | removed: migrations use the loco-orm migration DSL |
| Cache `db` driver, `db` session store | SeaORM statements | loco-orm `raw::execute` / `raw::query` with `.portable()` placeholders; same tables, same behaviour on SQLite and PostgreSQL |
| `doctor` | checked for `sea-orm-cli` | check removed; the DB check is `db::connect` + `Db::ping` |
| Test helpers | SeaORM truncate/seed | `testing::db::{seed, migrate}`, `boot_test_with_create_db[_from]` (see below) |

### Removed commands and features

* `cargo loco db entities` (and `src/db/entities.rs`): there are no generated
  entity files; the `#[model]` struct is the schema mapping.
* `cargo loco db seed --dump-tables <t..>` and the table introspection behind it
  (`src/db/introspect.rs`). `--dump` remains and calls `Hooks::dump`.
* `loco_rs::schema` (sea-query migration helpers).
* `loco_rs::model::query` (the SeaORM condition DSL, `date_range`, `paginate`).
* The `Db` extractor.
* The `sea-orm-cli` doctor check and the `sea-orm` min-version check.
* The `loco_orm_db` / `loco_any_db` build cfgs.
* Snapshot tests that pinned SeaORM error text.

### Ergonomics

* **(a) `Query` clash.** The prelude's `Query` is axum's extractor (an explicit
  import, so it beats the ORM glob). The ORM's query builder is in the prelude
  as **`ModelQuery<M>`** (`fn published() -> ModelQuery<Post>`), and always as
  `orm::Query`. The same rule covers `orm::Error`, `orm::Result`, `orm::Json`.
  `select` in the prelude is the SQL `select`; in `testing::prelude` it is the
  HTML selector (`loco_rs::orm::sql::select` stays reachable).
* **(b) Hooks defaults.** `truncate`, `seed`, `dump`, `connect_workers`,
  `register_tasks`, `boot` (calls `create_app`), `app_version`, `after_context`
  all have defaults. A db app writes `app_name`, `routes` and `migrations`.
* **(c) Logger defaults.** `logger.level` defaults to `info`, `logger.format`
  to `compact`; `override_filter` and `file_appender` default to none. `logger:
  { enable: true }` is a complete block.
* **(d) Shared test boot.** `loco_rs::testing::prelude::boot_test_with_create_db::<App>()`
  (config from `config/test.yaml`) and `boot_test_with_create_db_from::<App>(config)`
  boot the app on a database of its own: a fresh PostgreSQL database next to
  the configured one (dropped `WITH (FORCE)` when the returned value is
  dropped, even with the pool still open) or a SQLite file in a temp dir. The
  boot migrates it (`auto_migrate`). `request_with_create_db::<App, _, _>`
  wraps it with a `TestServer`. Covered by
  `tests/orm_seam` `shared_test_boot_makes_and_drops_a_database_of_its_own`
  on SQLite and PostgreSQL.

## Upgrade path for a SeaORM Loco app

1. **Cargo.toml**: drop `sea-orm`, `sea-orm-migration` and the `migration`
   workspace member/dependency. Keep `loco-rs` with `with-db` (default).
2. **Models**: for each `_entities/<name>.rs` + `models/<name>.rs` pair, write
   one `#[model]` struct (fields = columns, `Id<Self>` primary key,
   `Timestamp` for `created_at`/`updated_at`, `#[belongs_to]`/`#[has_many]`
   for relations, `#[validate(..)]` for validations). Move `impl Model` /
   `impl ActiveModel` methods onto the struct. Delete `_entities/`.
   Use `examples/orm_saas/src/models/` as the worked example.
3. **Queries**: `Entity::find().filter(Column::X.eq(v))` →
   `Model::filter(Model::x.eq(v))` (or `Model::query().filter(..)`); `.one(db)` →
   `.first(db)` / `Model::find_by(cond, db)`; `find_by_id(id)` →
   `Model::find(id, db)`; `ActiveModel { .. }.insert(db)` → the loco-orm write API
   (`loco-orm/docs/guide/writes.md`). `PaginatorTrait` → `.paginate(page, per_page, db)`.
   `ModelError::DbErr` arms → `ModelError::Orm` (boxed: match with
   `ModelError::Orm(e) if matches!(*e, loco_orm::Error::Deadlock)`).
   `ErrorDetail.errors` is now `Option<Box<serde_json::Value>>` (same JSON):
   with `with-db` on by default, loco-orm enables serde_json's
   `preserve_order`, which grew `loco_rs::Error` to 128 bytes and tripped
   `clippy::result_large_err` on every fn returning `loco_rs::Result`.
   The same feature means `serde_json::Value` maps keep insertion order
   instead of sorting keys: JSON snapshots of maps (e.g. job `task_data`,
   `cargo loco jobs dump`) may reorder; values are unchanged.
4. **Migrations**: port each `migration/src/m*.rs` to a loco-orm migration
   (`loco-orm/docs/guide/` migrations chapter) and list them in
   `src/migrations/mod.rs` with `loco_orm::migrations!`. Implement
   `fn migrations() -> Migrations { crate::migrations::all() }` on `Hooks`.
   An existing database: SeaORM recorded versions in `seaql_migrations`,
   loco-orm records them in `schema_migrations`; insert the versions of the
   ported migrations that are already applied into `schema_migrations` (or
   start from a single baseline migration of the current schema) rather than
   re-running them.
5. **Hooks**: delete boilerplate `truncate` / `seed` / `connect_workers` /
   `register_tasks` bodies that did nothing. Remove the `M` parameter from
   `create_app::<Self, Migrator>` → `create_app::<Self>`.
6. **`src/bin/main.rs`**: `cli::main::<App, Migrator>()` → `cli::main::<App>()`.
7. **Handlers**: `Db(db): Db` → `State(db): State<Db>`, or `&ctx.db`.
   `Authenticable` impls take `(key, db)`. `ValidateWith` rules take `Cond`s.
8. **Tests**: replace hand-rolled truncate/seed with `boot_test_with_create_db`
   (or `boot_test` + `Hooks::truncate`), and `sea_orm` assertions with
   `Model::query().count(db)`.
9. **Scripts**: `cargo loco db entities` no longer exists; drop it from CI.
   `db seed --dump-tables` → implement `Hooks::dump`.

## Validation status: 422 by default

Validation errors now answer `422 Unprocessable Entity` by default (the Rails
way), with the body
`{"error":"unprocessable_entity","description":"Validation failed","errors":{..}}`.
Apps that need the old `400 Bad Request` legacy body opt in with:

```yaml
errors:
  validation_response: bad_request   # `legacy` is accepted as an alias
```

**Upgrade step**: request tests asserting `400` on invalid input either change
to `422` or set `validation_response: bad_request` in `config/test.yaml`.

## Examples ported

`examples/demo` and `examples/reference_spa` are on the new API: no
`migration/` crate, no `_entities/`, `cli::main::<App>()`, migrations under
`src/migrations/` registered with `loco_rs::orm::migrations!`, models with
`#[model]`. Both build clippy-clean and pass their own tests (demo 30 on SQLite;
reference_spa 35 + 6 lib on SQLite and Postgres via `DATABASE_URL`).
reference_spa's `Post.price` is `t.decimal("price", 16, 4)`, the precision the
old SeaORM column used. Its tests boot the SPA middleware with
`must_exist: true`, so they need a built frontend (`frontend/dist/index.html`)
exactly as before the port.

## Open points for the coordinator

* `tests/golden/*` (generator fixtures) still reference SeaORM; they belong to
  the generators/starters unit and were not touched.
* The eval tasks, CI workflows, READMEs, `DEVELOPMENT.md`, `AGENTS.md`, the
  `skills/loco` docs and the website docs are ported (see below).

## Remaining SeaORM mentions

`grep -rIl -i 'sea.orm\|sea_orm\|seaorm\|sea-query\|sea_query'
--exclude-dir=target --exclude-dir=research .` (ignoring `.git/`) lists only
the following. Each is either intentional or in a path another unit owns.

Intentional:

* `CHANGELOG.md`: release history.
* `website/src/content/docs/docs/extras/upgrades.md`: the "Migrating from
  SeaORM to loco-orm" section.
* `website/src/content/docs/docs/resources/around-the-web.md`: the title of an
  external article.
* `website/src/content/blog/*`: published posts, left as written.
* `evals/RESULTS.md`: a log of past eval runs, left as recorded.
* `Cargo.toml`: the comment on the `orm` feature alias, which explains its
  former name.
* `loco-orm-bench/*` and its entries in `Cargo.lock`: a benchmark that
  compares loco-orm against SeaORM and Diesel.
* `loco-orm-corpus/maturity/taxonomy.toml`: the "migrate from Sea-ORM"
  capability row.
* `loco-new/tests/templates/db.rs`: asserts that a generated app has no
  `sea-orm` dependency.

Owned by other units, so left untouched here:

* `loco-orm/*`, `loco-orm/SPEC.md` and `scripts/orm/*`: SQL-renderer comments
  and parity notes that cite sea-query, plus scanner test data.
* `tests/golden/*`: generator golden apps that still have `_entities` and a
  `migration/` crate. They need regenerating with the new generators.
* Generator comments in `loco-gen/GENERATORS-ORM.md`, `loco-gen/src/column.rs`,
  `loco-gen/tests/templates/{deployment,model,scaffold}.rs`,
  `loco-new/tests/templates/features.rs:82` and
  `loco-new/tests/wizard/new.rs:776`. In `scaffold.rs:712`, `"sea_orm"` is in a
  banned-word list.

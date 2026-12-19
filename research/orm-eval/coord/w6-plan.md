# W6 early start — Loco on loco-orm

Architect: Opus (D135, D137). Date 2026-12-05, branch `claude/zen-cerf-rrf4oa` at `df9f618`.
Companion: `api-audit-1.md` (F-numbers below refer to it).

Goal (D137): build (a) the SaaS starter that `loco new` generates (users, JWT auth,
mailer, worker, tasks) and (b) a medium blog app on loco-orm instead of Sea-ORM, now,
so API friction is found while it is cheap. Constraint (D2): no Sea-ORM coexistence
inside one build. The early seam is therefore a **build-time alternative**, not a
second ORM: a loco-rs feature `orm` that, when `with-db` is off, puts `loco_orm::Db`
in `AppContext`. At the end of W6 `with-db` and everything under it are deleted and
`orm` becomes the only database feature (PLAN §I6).

---

## 1. How Loco uses Sea-ORM today (the touch points)

| Touch point | Where | Early-W6 treatment |
|---|---|---|
| `AppContext.db: DatabaseConnection`, `AppContext::builder(env, db, config)` | src/app.rs:264, :316 | **seam**: `loco_orm::Db` under `orm` |
| `Hooks::truncate`, `seed`, `dump` (with-db) | src/app.rs:731–755 | **seam**: same methods; new required `Hooks::migrations()` |
| `create_app::<H, M: MigratorTrait>`, `run_db::<H, M>` | src/boot.rs:324, :470 | **seam**: `create_app::<H>`, `run_db::<H>` |
| connect + pool options + SQLite pragmas + `run_on_start` | src/db/connect.rs:96 | **seam**: `db::connect` over `loco_orm::ConnectOptions` |
| migrate / down / status / reset / converge | src/db/migrate.rs | **seam**: over `loco_orm::migrate::Migrator` |
| seed / dump / truncate / reset_autoincrement / entities / introspect / schema dump | src/db/seed.rs, entities.rs, introspect.rs | seed + truncate **seam**; entities, schema dump, dump-tables: "not available under `orm`" |
| `cli::main::<H, M>()`, `cargo loco db …` | src/cli.rs:528, :793, :852 | **seam**: `cli::main::<H>()`, same subcommands, plus `redo` |
| `Error::DB(DbErr)`, `ModelError::DbErr`, HTTP mapping | src/errors.rs:165, src/model/mod.rs, src/controller/mod.rs:355–440 | **seam**: `Error::Orm`, `ModelError::Orm`, mapping table §2.5 |
| `Authenticable` (`find_by_api_key(db, ..)`) used by `JWTWithUser`, `ApiToken` | src/model/mod.rs, src/controller/extractor/auth.rs | **seam**: same trait over `&Db` |
| `query::paginate`, `PaginationQuery`, `PageResponse`, `Pager`, `PagerMeta` | src/model/query/paginate, src/controller/views/pagination.rs | **seam**: `PaginationQuery`/`Pager`/`PagerMeta` become db-agnostic; paging is `Query::paginate` |
| `Rules` (db validation rules) in `ValidWith` | src/controller/extractor/valid.rs:458 | not ported: `#[validate(unique)]` on the model replaces it |
| query DSL, date ranges, tenant | src/model/query/dsl, src/model/tenant.rs | not ported (typed `Cond` replaces the DSL; multi-tenancy later) |
| DB cache driver, DB session store | src/cache/drivers/db.rs, src/auth/session_store/db.rs | not ported in early W6 (stay `with-db`-only) |
| test DB create/cleanup, `boot_test_with_create_db`, `request_with_create_db`, `testing::db::seed` | src/testing/db.rs, request.rs | **seam**: re-gate (they do not name sea_orm) |
| bgworker Postgres/SQLite queues | src/bgworker/{pg,sqlt}.rs | unchanged: own sqlx pool; `orm` enables `dep:sqlx` |
| `loco_rs::prelude` sea-orm names | src/prelude.rs:13–38, :65, :103 | **seam**: ORM block, §2.6 |
| generators (`loco-gen`), starter (`loco-new/base_template`) | loco-gen/src/templates, loco-new/base_template | **spec only** here (§4); built in W6-D after the apps settle |

---

## 2. The seam — types and signatures (units implement exactly these)

### 2.1 Features and cfgs

`Cargo.toml` (loco-rs):

```toml
[dependencies]
loco-orm = { path = "loco-orm", version = "0.1.0", default-features = false, optional = true }

[features]
orm = ["dep:loco-orm", "dep:sqlx"]
db-sqlite   = [ …existing…, "loco-orm?/sqlite" ]
db-postgres = [ …existing…, "loco-orm?/postgres" ]
```

`build.rs` emits two cfgs (so `cargo test --all-features`, which CI runs, keeps
compiling the Sea-ORM path and never sees both):

```rust
// build.rs, added to main()
println!("cargo::rustc-check-cfg=cfg(loco_orm_db)");
println!("cargo::rustc-check-cfg=cfg(loco_any_db)");
let orm = std::env::var_os("CARGO_FEATURE_ORM").is_some();
let sea = std::env::var_os("CARGO_FEATURE_WITH_DB").is_some();
if orm && !sea { println!("cargo::rustc-cfg=loco_orm_db"); }
if orm || sea  { println!("cargo::rustc-cfg=loco_any_db"); }
```

Rule for the unit: an item that exists *because there is a database* and does not name
sea_orm is re-gated `#[cfg(loco_any_db)]`; an item that names sea_orm stays
`#[cfg(feature = "with-db")]`; a "no database" flavour (`create_app::<H>` without db,
`cli::main::<H>` without db) becomes `#[cfg(not(loco_any_db))]`; new ORM code is
`#[cfg(loco_orm_db)]`. With `--all-features` (`with-db` + `orm`) loco-rs is the Sea-ORM
build plus the `loco_rs::orm` re-export.

### 2.2 Module layout

```rust
// src/lib.rs
#[cfg(feature = "orm")]   pub use loco_orm as orm;                 // PLAN §1.1
#[cfg(loco_orm_db)] #[path = "orm/db.rs"]    pub mod db;            // same path as the Sea-ORM `db`
#[cfg(loco_orm_db)] #[path = "orm/model.rs"] pub mod model;         // same path as the Sea-ORM `model`
```

New files: `src/orm/db.rs`, `src/orm/model.rs`, `src/orm/clock.rs` (included by
`db.rs`). Keeping the paths `loco_rs::db` and `loco_rs::model` means the final switch
renames nothing in apps.

### 2.3 `AppContext`, `Hooks`, boot, CLI

```rust
// src/app.rs
pub struct AppContext {
    #[cfg(feature = "with-db")] pub db: sea_orm::DatabaseConnection,
    #[cfg(loco_orm_db)]          pub db: loco_orm::Db,       // Clone; `State<Db>` via FromRef works
    …
}
impl AppContext {
    #[cfg(loco_orm_db)]
    pub fn builder(environment: Environment, db: loco_orm::Db, config: Config) -> AppContextBuilder;
}

#[async_trait]
pub trait Hooks: Send {
    /// The app's migrations, in order: `crate::migrations::all()` (`loco_orm::migrations!`).
    #[cfg(loco_orm_db)]
    fn migrations() -> loco_orm::migrate::Migrations;        // required: a missing list is a compile error
    #[cfg(loco_any_db)] async fn truncate(ctx: &AppContext) -> Result<()>;            // unchanged
    #[cfg(loco_any_db)] async fn seed(ctx: &AppContext, path: &Path) -> Result<()>;   // unchanged
    #[cfg(loco_orm_db)]
    async fn dump(_ctx: &AppContext, _base: &Path) -> Result<()> {
        Err(Error::string("`db seed --dump` needs `Hooks::dump` under loco-orm: call `loco_rs::db::dump::<M>` per model"))
    }
}

// src/boot.rs
#[cfg(loco_orm_db)]
pub async fn create_app<H: Hooks>(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult>;
#[cfg(loco_orm_db)]
pub async fn run_db<H: Hooks>(app_context: &AppContext, cmd: RunDbCommand) -> Result<()>;
pub enum RunDbCommand { Migrate, Down(u32), Redo(u32), Reset, Status, Truncate,
    Seed { reset: bool, from: PathBuf, dump: bool, dump_tables: Option<Vec<String>> },
    #[cfg(feature = "with-db")] Entities, #[cfg(feature = "with-db")] Schema }
// create_context: build the Clock first, then `db::connect(&config.database, &clock)`, then
// `AppContext::builder(env, db, config).clock(clock)…`.

// src/cli.rs
#[cfg(loco_orm_db)]
pub async fn main<H: Hooks>() -> crate::Result<()>;          // same shape as the no-db main
// `DbCommands` gains `Redo { #[arg(default_value_t = 1)] steps: u32 }`; `Entities` and
// `Schema` are `#[cfg(feature = "with-db")]`. `db create` calls `db::create(uri)`.
```

### 2.4 `loco_rs::db` under `orm` (`src/orm/db.rs`)

```rust
use loco_orm::{migrate::{Migrations, Migrator, Status}, Db, Model, Writable};

/// Open the pool described by `config`, with the app's clock (§2.4.1). Applies
/// `min/max_connections`, `acquire_timeout` (falling back to `connect_timeout`),
/// `idle_timeout`, `enable_logging` (an `on_statement` hook logging at DEBUG under
/// target `loco_rs::db`), then runs `run_on_start` with `loco_orm::raw::execute`.
/// `sqlite.pragmas` need ORM gap G3; until then a non-empty map is
/// `Err(Error::string("sqlite.pragmas needs loco-orm ConnectOptions::pragma (G3)"))`.
pub async fn connect(config: &config::Database, clock: &crate::clock::Clock) -> crate::Result<Db>;

/// `CREATE DATABASE` for the URI's database on PostgreSQL (through the admin database,
/// as the Sea-ORM `create` does); a no-op on SQLite (the file is created on connect).
pub async fn create(db_uri: &str) -> crate::Result<()>;

/// The app's migrator: `Migrator::new(db, H::migrations())` with an `on_event` hook that
/// logs `MigrationStarted/Finished` at INFO.
pub fn migrator<H: Hooks>(db: &Db) -> Migrator<'_>;

pub async fn migrate<H: Hooks>(db: &Db) -> crate::Result<()>;              // up()
pub async fn down<H: Hooks>(db: &Db, steps: u32) -> crate::Result<()>;
pub async fn redo<H: Hooks>(db: &Db, steps: u32) -> crate::Result<()>;
pub async fn reset<H: Hooks>(db: &Db) -> crate::Result<()>;                // Migrator::reset (drops, replays)
pub async fn status<H: Hooks>(db: &Db) -> crate::Result<Vec<Status>>;     // the CLI prints a table

/// Boot-time convergence, same config switches as today: `dangerously_recreate` ⇒
/// `reset`; `auto_migrate` ⇒ `migrate`; `dangerously_truncate` ⇒ `H::truncate`.
pub async fn converge<H: Hooks>(ctx: &AppContext, config: &config::Database) -> crate::Result<()>;

/// Delete every row of `M` (one `DELETE`; no hooks): `M::query().all_rows().delete_all(db)`.
pub async fn truncate<M: Writable>(db: &Db) -> crate::Result<u64>;

/// Load a YAML fixture (a list of rows) into `M`, then move the key sequence past the
/// largest key on PostgreSQL. Needs ORM gap G4 (insert whole records).
pub async fn seed<M>(db: &Db, path: &Path) -> crate::Result<()>
where M: Writable + loco_orm::Keyed + serde::de::DeserializeOwned;
```

#### 2.4.1 Clock bridge (`src/orm/clock.rs`)

```rust
/// `ctx.clock` as the ORM's clock, so `created_at`/`updated_at` and `db.now()` follow
/// `ctx.clock.travel(..)` in tests.
#[derive(Clone, Debug)]
pub struct OrmClock(pub crate::clock::Clock);
impl loco_orm::Clock for OrmClock {
    fn now(&self) -> loco_orm::Timestamp { self.0.now() }
}
```

### 2.5 Errors (`src/errors.rs`, `src/orm/model.rs`, `src/controller/mod.rs`)

```rust
// src/errors.rs
#[cfg(loco_orm_db)]
#[error(transparent)]
Orm(#[from] loco_orm::Error),

// src/orm/model.rs  (loco_rs::model under orm)
#[derive(thiserror::Error, Debug)] #[non_exhaustive]
pub enum ModelError {
    #[error("Entity already exists")] EntityAlreadyExists,
    #[error("Entity not found")]      EntityNotFound,
    #[error(transparent)]             Validation(#[from] ModelValidationErrors),
    #[cfg(feature = "auth")] #[error("jwt error")] Jwt(#[from] crate::auth::jwt::JWTError),
    #[error(transparent)]             Orm(loco_orm::Error),          // From below, not #[from]
    #[error(transparent)]             Any(#[from] Box<dyn std::error::Error + Send + Sync>),
    #[error("{0}")]                   Message(String),
}
impl From<loco_orm::Error> for ModelError {
    // NotFound ⇒ EntityNotFound; UniqueViolation ⇒ EntityAlreadyExists;
    // Validation(v) ⇒ Validation(v.into()); anything else ⇒ Orm(e)
}
pub type ModelResult<T, E = ModelError> = std::result::Result<T, E>;
impl ModelError { pub fn wrap(..); pub fn to_msg(..); pub fn msg(..) }   // as today

#[async_trait]
pub trait Authenticable: Clone {
    async fn find_by_api_key(api_key: &str, db: &loco_orm::Db) -> ModelResult<Self>;     // db last (audit R1)
    async fn find_by_claims_key(claims_key: &str, db: &loco_orm::Db) -> ModelResult<Self>;
}

// src/validation.rs
#[cfg(loco_orm_db)]
impl From<loco_orm::error::ValidationErrors> for ModelValidationErrors { /* field ⇒ [{code: kind label, message}] */ }
```

HTTP mapping (new arms in `controller/mod.rs`; the `match` stays exhaustive):

| `loco_orm::Error` | status | body code |
|---|---|---|
| `NotFound { .. }` | 404 | `not_found` |
| `Validation(v)` | 422 | as `ModelValidationErrors` |
| `UniqueViolation(_)` | 409 | `conflict` |
| `Stale { .. }` | 409 | `stale` |
| `Aborted { .. }` | 422 | `aborted` |
| anything else (non_exhaustive `_`) | 500 | `internal_server_error` |

`ModelError::Orm(e)` maps through the same table. `or_404()` keeps working on
`Result<Option<T>, loco_orm::Error>` via `Into<Error>`; `.required()?` is the ORM's
own spelling and gives the same 404.

### 2.6 Prelude (`src/prelude.rs`)

```rust
#[cfg(loco_orm_db)]
pub use loco_orm::prelude::*;   // model, Db, Id, Timestamp, Uuid, Decimal, Date, Cond, …
// The prelude's own explicit `Error`, `Result`, `Json` and `Query` (axum) already shadow
// the ORM's names of the same spelling: explicit beats glob. The ORM ones stay
// reachable as `orm::Error`, `orm::Result`, `orm::Json`, `orm::Query`.
#[cfg(loco_orm_db)] pub use crate::orm;
#[cfg(loco_orm_db)] pub use crate::model::{Authenticable, ModelError, ModelResult};
#[cfg(loco_any_db)] pub use crate::controller::views::pagination::{Pager, PagerMeta};
#[cfg(loco_any_db)] pub use crate::model::query::PaginationQuery;   // moved to a db-agnostic file
```

Add a doctest that `use loco_rs::prelude::*;` and `Query<PaginationQuery>`,
`Json(x)`, `Result<Response>` and `#[model] struct X { id: Id<X> }` all resolve in one
file (the E0659 regression guard for audit F5).

`PaginationQuery` (pure serde, src/model/query/paginate/mod.rs:32) moves to
`src/controller/views/pagination.rs` next to `Pager`; both `model::query` modules
re-export it. `views::pagination` is re-gated `loco_any_db`.

### 2.7 Testing helpers

- Re-gate `loco_any_db`: `testing::db::{seed, init_test_db_creation, TestSupport,
  SqliteTest, PostgresTest}`, `testing::request::{BootResultWrapper,
  boot_test_with_create_db, request_with_create_db, request_config_with_create_db}`,
  `testing/prelude.rs`, `testing/mod.rs`. They do not name sea_orm.
- New, `#[cfg(loco_orm_db)]`: `pub async fn testing::db::migrate<H: Hooks>(ctx:
  &AppContext) -> Result<()>` (tests that boot with `auto_migrate: false`).
- Time travel: `ctx.clock.travel(..)` moves ORM timestamps through `OrmClock` — add a
  seam test that creates a row, travels 1 h, updates, and sees `updated_at` move 1 h.

### 2.8 What the seam does not do

No DB cache driver, no DB session store, no `Rules`/`ValidWith` db rules, no query DSL,
no multi-tenancy, no `db entities`, no `db schema`, no `seed --dump-tables`, no
generators. Each is a `with-db`-only feature in early W6 and is ported or deleted in the
W6 switch proper.

---

## 3. The two apps

Both live in `examples/` (excluded from the root workspace, own `[workspace]` and
`Cargo.lock`, like `examples/demo`), depend on loco-rs by path with
`default-features = false` and on `loco-orm` by path (gap G1 / audit F14):

```toml
loco-rs  = { path = "../..", default-features = false, features = ["orm", "auth", "cli", "worker", "mailer", "db-sqlite", "cache_inmem", "generators"] }
loco-orm = { path = "../../loco-orm", default-features = false, features = ["sqlite"] }
[dev-dependencies]
loco-rs  = { path = "../..", default-features = false, features = ["orm", "testing-core", "db-sqlite"] }
```

App layout (no `migration/` crate, no `_entities/`):

```
src/app.rs                Hooks: routes, workers, tasks, migrations(), truncate, seed
src/migrations/mod.rs     loco_orm::migrations![m20220101_000001_users, …];
src/migrations/m…_*.rs    impl Change for Migration { fn change(&self, s: &mut Schema) { … } }
src/models/mod.rs         pub mod users; …
src/models/users.rs       #[model] pub struct User { … } + impl User { finders, transitions }
src/controllers, views, dtos, mailers, workers, tasks, fixtures   as the starter has them
tests/requests, tests/models, tests/tasks, tests/workers
```

### 3.1 (a) `examples/orm_saas` — the starter, ported

Source: `loco-new/base_template` rendered with `settings.db`, `settings.auth`,
`settings.background`, `settings.mailer` (read the `.t` files with those branches taken).
Port **every** file and test; the bar is "a user cannot tell which ORM is underneath
from the HTTP behaviour": every snapshot in `tests/requests/snapshots/` and
`tests/models/snapshots/` must still match (redactions may change only where the
model's `Debug` output differs; note each such change in the friction log).

Model shape the unit writes (fat model, R1 db-last):

```rust
#[model]
pub struct User {
    pub id: Id<User>,
    pub pid: Uuid,
    #[validate(unique)] pub email: String,
    pub password: String,
    pub api_key: String,
    #[validate(length(min = 2))] pub name: String,
    pub reset_token: Option<String>,
    pub reset_sent_at: Option<Timestamp>,
    pub email_verification_token: Option<String>,
    pub email_verification_sent_at: Option<Timestamp>,
    pub email_verified_at: Option<Timestamp>,
    pub magic_link_token: Option<String>,
    pub magic_link_expiration: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
impl User {
    pub async fn find_by_email(email: &str, db: &Db) -> orm::Result<Option<User>>;
    pub async fn find_by_pid(pid: &str, db: &Db) -> ModelResult<User>;
    pub async fn find_by_verification_token(token: &str, db: &Db) -> orm::Result<Option<User>>;
    pub async fn find_by_reset_token(token: &str, db: &Db) -> ModelResult<User>;   // expiry checked against db.now()
    pub async fn find_by_magic_token(token: &str, db: &Db) -> ModelResult<User>;
    pub async fn create_with_password(params: &RegisterParams, db: &Db) -> ModelResult<User>; // pid + api_key generated here (G5)
    pub async fn set_email_verification_sent(self, db: &Db) -> orm::Result<User>;           // self.change()….update(db)
    pub async fn set_forgot_password_sent(self, db: &Db) -> orm::Result<User>;
    pub async fn verified(self, db: &Db) -> orm::Result<User>;
    pub async fn reset_password(self, password: &str, db: &Db) -> ModelResult<User>;
    pub async fn create_magic_link(self, db: &Db) -> orm::Result<User>;
    pub async fn clear_magic_link(self, db: &Db) -> orm::Result<User>;
    pub fn verify_password(&self, password: &str) -> bool;
    pub fn generate_jwt(&self, secret: &str, expiration: u64) -> ModelResult<String>;
}
```

Migration:

```rust
s.create_table("users", |t| {
    t.id();
    t.uuid("pid");
    t.string("email").unique();
    t.string("password");
    t.string("api_key").unique();
    t.string("name");
    t.string("reset_token").null();
    t.timestamp("reset_sent_at").null();
    t.string("email_verification_token").null();
    t.timestamp("email_verification_sent_at").null();
    t.timestamp("email_verified_at").null();
    t.string("magic_link_token").null();
    t.timestamp("magic_link_expiration").null();
    t.timestamps();
});
```

### 3.2 (b) `examples/orm_blog` — the medium app

On top of the starter's users/auth (copy, do not re-derive):

| Model | Columns | Relations |
|---|---|---|
| `User` (author) | starter's | `has_many(posts: Post, foreign_key = author_id)`, `has_many(comments: Comment, foreign_key = author_id)` |
| `Post` | `title` (≤200), `slug` (unique), `body` text, `status: PostStatus` (`#[db_enum(text)]` draft/published), `published_at: Option<Timestamp>`, `comments_count: i32` default 0, `reading_minutes: Option<i32>`, timestamps | `belongs_to(author: User)`, `has_many(comments: Comment, dependent = delete)`, `has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")` |
| `Comment` | `body` text, `approved: bool`, timestamps | `belongs_to(post: Post, counter_cache = comments_count, touch)`, `belongs_to(author: User)` |
| `Tag` | `name` (unique), `slug` (unique) | `has_and_belongs_to_many(posts: Post, join_table = "posts_tags")` |

Endpoints (JWT-protected writes; reads public):

- `GET /api/posts?page=&page_size=&tag=&author=` — published only, newest first,
  `Query::filter(Option<Cond>)` for the optional filters, `.with(Post::author)
  .with(Post::tags)`, `.paginate(page, page_size, db)`, mapped into
  `dtos::common::Page<PostDto>`.
- `GET /api/posts/{slug}` — `with(Post::author).with(Post::tags).with(
  Post::comments.filter(Comment::approved.eq(true)).with(Comment::author))`; 404 via
  `.required()?`.
- `POST /api/posts` — create + tags in one `db.transaction`; slug from title (G6).
- `PATCH /api/posts/{id}` — author only; optional fields (G7); `replace` tags.
- `POST /api/posts/{id}/publish` — status + `published_at = db.now()`, then
  `ReadingTimeWorker::perform_later(&ctx, PostArgs { id })`.
- `DELETE /api/posts/{id}` — `post.delete(db)`; comments go by `dependent = delete`.
- `POST /api/posts/{id}/comments`, `POST /api/comments/{id}/approve`.
- `GET /api/tags`, `GET /api/tags/{slug}/posts` (paginated, through the habtm).
- `GET /api/authors/{id}/stats` — grouped aggregate: posts per status and total
  comments (`group_by(..).select((Post::status, count()))`).

Background job: `ReadingTimeWorker` (`BackgroundWorker<PostArgs>`) loads the post by id,
counts words, `post.change().reading_minutes(Some(n)).update(&ctx.db)`. Task:
`cargo loco task prune_drafts days:30` — `Post::filter(status = draft & updated_at <
now - days).delete_all(db)` and report the count. Seed fixtures for users, posts, tags,
comments.

Tests: request tests for every endpoint (snapshot JSON with redacted timestamps/ids);
model tests for each finder/transition and for the counter cache, `dependent`, the
habtm writers and pagination edges (page 0, past the end, empty); worker test with
`perform` called directly; task test; a time-travel test (published_at follows
`ctx.clock`).

ORM surface this must touch (each one either works or becomes a friction entry):
`find`, `find_by`, `.required()`, `filter(Option<Cond>)`, `&`/`|`, `order_by(..desc())`,
`paginate`, nested `with` + refined `with`, loaded accessors in DTO `From` impls,
`assoc(..)` writers (create comment, habtm push/replace), counter cache, `touch`,
`dependent`, `#[validate]` (length, unique), `#[db_enum]`, `change()…update`,
`delete`, `delete_all`, `transaction`, `group_by/select/count`, `Callbacks`
(`before_create` for the slug), `find_each` (in the task), `raw` (none expected — log
any use).

### 3.3 Friction log (the deliverable that matters)

`research/orm-eval/coord/w6-friction.md`, one row per friction, appended by B and C:

| # | app:file:line | wanted (Rails / Eloquent) | had to write | sev H/M/L | proposed ORM API |

Severity H = needed `__private`, `raw`, a hand-written `impl`, or >3 lines for a one-line
Rails idiom; M = surprising name/argument order/import; L = papercut. This file is the
input of API audit 2 (D137: every ~5 verifies).

---

## 4. What generators must emit (spec for W6-D; nothing is built now)

`cargo loco generate model posts title:string! body:text author:references` under `orm`:

1. `src/models/posts.rs`
   ```rust
   use loco_rs::prelude::*;
   use super::users::User;

   #[model]
   #[belongs_to(author: User)]
   pub struct Post {
       pub id: Id<Post>,
       pub title: String,
       pub body: Option<String>,
       pub author_id: Id<User>,
       pub created_at: Timestamp,
       pub updated_at: Timestamp,
   }

   impl Post {}
   ```
   and `pub mod posts;` appended to `src/models/mod.rs`. The struct is singular
   PascalCase, the file/module plural snake (as today). With the macro `crate =`
   override (audit F14) every `#[model]` gets `(crate = loco_rs::orm)`.
2. `src/migrations/m<ts>_posts.rs` (`create_table` with `t.id()`, one call per column,
   `t.references("author_id", "users")`, `t.timestamps()`), and the module name
   inserted before the `// inject-above` marker inside `loco_orm::migrations![ … ]` in
   `src/migrations/mod.rs`.
3. `tests/models/posts.rs` — a create/find round trip, injected into `tests/models/mod.rs`.
4. `src/app.rs` `truncate`: `db::truncate::<posts::Post>(&ctx.db).await?;` after the
   `// truncate-inject` marker (children before parents: the generator appends, so it
   must insert above existing parents of the new model when it has `references`).

Column-spec mapping (loco-gen `column.rs` names; bare = nullable, `!` required, `^` unique):

| spec | field type | migration call |
|---|---|---|
| `string` / `string!` / `string^` | `Option<String>` / `String` / `String` + `#[validate(unique)]` | `t.string(n).null()` / `t.string(n)` / `t.string(n).unique()` |
| `text` | `String` | `t.text(n)` |
| `uuid` | `Uuid` | `t.uuid(n)` |
| `bool` | `bool` | `t.boolean(n)` |
| `date` / `time` | `Date` / `Time` | `t.date(n)` / `t.time(n)` |
| `date_time` / `tstz` | `NaiveDateTime` / `Timestamp` | `t.datetime(n)` / `t.timestamp(n)` |
| `json`, `jsonb` | `Json<serde_json::Value>` | `t.json(n)` |
| `blob` | `Vec<u8>` | `t.binary(n)` |
| `decimal`, `money` | `Decimal` + `#[column(decimal(16, 4))]` / `(19, 4)` | `t.decimal(n, 16, 4)` (precision is required by SPEC §2.3) |
| `float` / `double` | `f32` / `f64` | `t.float(n)` / `t.double(n)` |
| `small_int` / `int` / `big_int` | `i16` / `i32` / `i64` | `t.small_integer` / `t.integer` / `t.big_integer` (§9.6 makes `i32` safe on SQLite; the `int → i64` workaround in column.rs:341 goes) |
| `unsigned`, `big_unsigned`, `small_unsigned` | refused: "no unsigned integers (SPEC §2.4); use `big_int`" | — |
| `enum:a,b` | a `#[db_enum(text)]` enum emitted above the struct | `t.enum_text(n, ["a", "b"])` |
| `array:T` | `Vec<T>` | `t.array(n, …)` (PostgreSQL) |
| `references` / `references?` | `<rel>_id: Id<Target>` / `Option<Id<Target>>` + `#[belongs_to(rel: Target)]` | `t.references("<rel>_id", "<targets>")` (+ `.null()`) |

`generate migration` kinds (`add_columns`, `remove_columns`, `add_references`,
`rename_column`, `join_table`, `empty`) emit `s.add_column(..)`, `s.remove_column_with(..)`
(reversible), `s.add_reference(..)`, `s.rename_column(..)`, `s.create_join_table(a, b,
|t| ..)`, and an empty `change`; and — PLAN §1.4 — edit the model struct (add/remove the
field, add `#[belongs_to]`, add `#[has_and_belongs_to_many]` on both sides for a join
table).

`generate scaffold` controller (the shape of `scaffold/api/controller.t` with the ORM):

```rust
async fn list(State(ctx): State<AppContext>, Query(p): Query<PaginationQuery>) -> Result<Json<Page<PostDto>>> {
    let page = Post::query().order_by(Post::id).paginate(p.page, p.page_size, &ctx.db).await?;
    Ok(Json(Page::from_orm(page)))
}
async fn get_one(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    let post = Post::find(id, &ctx.db).await?;                   // 404 via Error::Orm(NotFound)
    Ok(Json(PostDto::from(post)).into_response())
}
async fn create(State(ctx): State<AppContext>, Valid(Json(p)): Valid<Json<CreatePost>>) -> Result<Response> {
    let post = Post::new().title(p.title).body(p.body).author_id(p.author_id).create(&ctx.db).await?;
    Ok((StatusCode::CREATED, Json(PostDto::from(post))).into_response())
}
async fn update(State(ctx): State<AppContext>, Path(id): Path<i64>, Valid(Json(p)): Valid<Json<UpdatePost>>) -> Result<Response> {
    let post = Post::find(id, &ctx.db).await?
        .change().set_some(Post::title, p.title).set_some(Post::body, p.body)   // audit F13
        .update(&ctx.db).await?;
    Ok(Json(PostDto::from(post)).into_response())
}
async fn remove(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    Post::find(id, &ctx.db).await?.delete(&ctx.db).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
```

`dtos/common.rs` gains `Page::from_orm<M>(page: orm::Page<M>) -> Self where T: From<M>`
(and loses `from_query` with Sea-ORM). `has_db_rules` / `ValidWith` scaffolds are
replaced by `#[validate(unique)]` on the model.

---

## 5. Units (Sonnet; D135 Opus reviewer reads each diff)

Order: **W6-A** first; then **W6-B ∥ W6-C**. Audit groups AU1–AU3 (api-audit-1 §3)
should merge before B/C finish, and B/C rebase onto them (they are in
`examples/`, which no AU unit touches). W6-D (generators + `loco-new` template) waits for
audit 2.

### W6-A — the seam in loco-rs

Builds §2 exactly; changes no loco-orm code. Owned files:
`Cargo.toml` (features, `loco-orm` dep), `build.rs`, `src/lib.rs`, `src/app.rs`,
`src/boot.rs`, `src/cli.rs`, `src/errors.rs`, `src/controller/mod.rs` (mapping arms
only), `src/validation.rs` (`From` impl only), `src/prelude.rs`,
`src/controller/views/{mod.rs,pagination.rs}`, `src/model/query/paginate/mod.rs`
(move `PaginationQuery` out only), new `src/orm/{db.rs,model.rs,clock.rs}`,
`src/testing/{mod.rs,prelude.rs,request.rs,db.rs}` (gates + `migrate`),
`.github/workflows/loco-rs-ci.yml` (one job), new `tests/orm_seam/` (a minimal
`Hooks` app with one model and one migration: boot, migrate, CRUD through a handler,
404/409/422 mapping, `ctx.clock.travel` moving `updated_at`, `truncate`, `status`).
Checks: `cargo test` (default features, Sea-ORM path unchanged), `cargo test
--all-features`, `cargo check --no-default-features --features
orm,auth,cli,worker,mailer,db-sqlite,testing-core --tests`, and the seam tests under
that feature set. Seed (§2.4 `seed`) and `sqlite.pragmas` land as documented
`Err`s until G3/G4.

### W6-B — `examples/orm_saas`

Port of the SaaS starter (§3.1). Owned: `examples/orm_saas/**`, rows `B*` in
`research/orm-eval/coord/w6-friction.md`. Checks: `cargo test` and `cargo clippy
--all-targets -- -D warnings` inside the example on SQLite; `grep -rn sea_orm
examples/orm_saas` empty; every base_template snapshot matched or its change logged.

### W6-C — `examples/orm_blog`

The blog (§3.2). Owned: `examples/orm_blog/**`, rows `C*` in `w6-friction.md`. Same
checks as B, plus PostgreSQL when `ORM_PG_URL` is set. Copies B's users/auth files once
B's first green commit exists; until then it starts from the model, migration and blog
endpoints with a fixture user and adds JWT last.

---

## 6. loco-orm gaps W6 will hit

| # | Gap | Hits | Proposed API (owner) |
|---|---|---|---|
| G1 | `#[model]`, `#[db_enum]`, `migrations!` emit `::loco_orm::…` paths | every app: must list `loco-orm` as a direct dependency with matching features | `#[model(crate = loco_rs::orm)]` etc. (audit F14; macro unit after AU3) |
| G2 | Prelude collisions `Error`/`Result`/`Json`/`Query`/`Hooks` with `loco_rs` | every controller and model file | seam §2.6 shadows four; `Hooks` → `Callbacks` (audit F5, AU3) |
| G3 | `ConnectOptions` has no per-connection pragmas, no connect timeout; `idle_timeout` is `Option<Duration>` vs Loco's `u64` | `config.database.sqlite.pragmas`, WAL defaults Loco applies today (src/sqlite_pragmas.rs) | `ConnectOptions::pragma(name: &str, value: &str) -> Self` (applied on every SQLite connection; `Error::Configuration` on PostgreSQL), `connect_timeout(Duration)` |
| G4 | No insert of whole records (keys included) from data; no key-sequence reset | `db seed`, fixtures in every test | `Writable::insert_records<R: IntoIterator<Item = Self>>(rows: R) -> InsertMany<Self>` (keys and timestamps as given); `Db::reset_key_sequence::<M: Keyed>() -> Result<()>` (PostgreSQL `setval`, SQLite no-op) |
| G5 | Non-key generated columns (`pid`, `api_key`, `slug`) are type-state-required | `User::create_with_password`, `Post` slug | `#[column(generate = path)]` (audit F12); a slug derived from another column also needs `Draft::get` in `before_create` to fill a slot — log what B/C write |
| G6 | `before_create` cannot fill a required slot (slug from title) | blog `POST /api/posts` | same as G5; decide after C's friction row |
| G7 | No optional setter for PATCH DTOs | every `update` handler and scaffold | `set_some(column, Option<V>)` (audit F13, AU4) |
| G8 | `Page` field names differ from Loco's (`per_page`, `total: i64`) | every paginated endpoint | audit F10 (AU5); seam adds `Page::from_orm` in the app DTO meanwhile |
| G9 | Bulk inserts need a transaction even for one chunk | seeds, `insert_many` in tasks | audit F9 (AU4) |
| G10 | Writing "an executor that may write `M`" needs `exec::Suits<<M as Model>::Write>` | fat-model methods that should compose with a caller's transaction | `Writes<M>` (audit F21, AU5); until then model methods take `&Db` |
| G11 | `with_count` not shipped | "N comments" on the blog index | blog uses the `comments_count` counter cache; `with_count` stays queued (SPEC §5.3) |
| G12 | No model registry for a schema drift check | `cargo loco db check`, `doctor` | `Hooks::check_schema(ctx) -> Result<Vec<Drift>>` listing `Db::check_schema::<M>()` per model, generated by W6-D |
| G13 | `#[model]` + `#[derive(Serialize)]`, and `Serialize` of loaded wrappers (SPEC §5.3), are untested | DTO code may want them | W6-A seam test asserts both compile; if not, a loco-orm unit |
| G14 | `Db::transaction(async \|tx\| ..)` inside an axum handler (generic `Send` under `#[debug_handler]`) is unverified (SPEC §16.1) | blog `POST /api/posts` | if it fails, the handler uses `transaction_boxed` and the friction row goes to AU5 |
| G15 | `#[db_enum(int)]` / `native` not implemented (macros lib.rs:3542) | none in these apps (text enums) | — |
| G16 | No `db schema` / `db entities` equivalent | CLI parity | `db entities` is deleted by design (PLAN §1.5); `db schema` → `Migrator::plan` dump, W6 proper |

---
title: Upgrades
description: ""
sidebar:
  order: 4
---

## What to do when a new Loco version is out?

- Create a clean branch in your code repo.
- Update the Loco version in your main `Cargo.toml`
- Consult with the [CHANGELOG](https://github.com/loco-rs/loco/blob/master/CHANGELOG.md) to find breaking changes and refactorings you should do (if any).
- Run `cargo loco app update` to bring the files Loco wrote for you up to date, as Rails' `app:update`. It asks `(y)es (n)o (d)iff (m)erge` for each file that differs; `--pretend` only reports, `--yes` takes every change, `--all` covers every file of the template, and `--fix` applies code changes (the `src/workers/` to `src/jobs/` rename; the code in it you [turn into jobs](#background-work-is-a-job)).
- Run `cargo loco doctor` inside your project to verify that your app and environment is compatible with the new version

As always, if anything turns wrong, [open an issue](https://github.com/loco-rs/loco/issues) and ask for help.

## Major Loco dependencies

Loco is built on top of great libraries. It's wise to be mindful of their versions in new releases of Loco, and their individual changelogs.

These are the major ones:

- loco-orm, Loco's own ORM, which lives in the Loco repository (`loco-orm/`) and ships with each Loco release. Before it, Loco used [SeaORM](https://www.sea-ql.org/SeaORM); see [Migrating from SeaORM to loco-orm](#migrating-from-seaorm-to-loco-orm).
- [SQLx](https://github.com/launchbadge/sqlx), [CHANGELOG](https://github.com/launchbadge/sqlx/blob/main/CHANGELOG.md)
- [Axum](https://github.com/tokio-rs/axum), [CHANGELOG](https://github.com/tokio-rs/axum/blob/main/axum/CHANGELOG.md)

## Production writes need `--write`

In production, `cargo loco db` commands that change the database, `jobs` commands that change the queue, and `task <name>` now exit with status 3 unless given `--write`. Add it to deploy scripts, cron entries and CI, including `bin/docker-entrypoint` (`db prepare --write`). See [See what a request did](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production).

`cargo loco app update` compares your app's config, `bin/`, CI and tooling files with what `loco new` writes now, and asks about each difference. `--pretend` only reports.

## Hosts, log filtering and the starter's sign-in

**Production refuses unknown hosts.** Without `server.hosts`, an app in production now answers only for the host in `server.host`; any other `Host` gets `403` (the health checks excepted). If the app is reached by more than one name, list them:

```yaml
server:
  hosts: [example.com, www.example.com]
```

`hosts: []` turns the check off.

**Log lines are filtered.** A value whose name contains `passw`, `email`, `secret`, `token`, `_key`, `crypt`, `salt`, `certificate`, `otp`, `ssn`, `cvv` or `cvc` is now written as `[FILTERED]`. To change the list, set `logger.filter_parameters`; it replaces the default.

**New apps get a different sign-in.** `loco new` now writes the output of `cargo loco generate authentication` (`User` and `Session` models, `/api/session` and `/api/passwords`, or HTML forms) in place of the `/api/auth/*` starter. An existing app keeps its own code and needs no change. Do not run the generator over it: it stops when `src/models/users.rs` exists.

## loco-orm queries and writes no longer take a database argument

Awaiting a loco-orm statement now runs it on the database in scope. A request, a background job and a task always have one, so in a handler, a worker's `perform` or a task's `run` you drop the argument:

```rust
// before
let post = Post::find(id, &ctx.db).await?;
let posts = Post::query().order(Post::id.desc()).all(&ctx.db).await?;
let post = Post::new().set(Post::title, "Hello").create(&ctx.db).await?;

// after
let post = Post::find(id).await?;
let posts = Post::query().order(Post::id.desc()).all().await?;
let post = Post::new().set(Post::title, "Hello").create().await?;
```

This applies to every terminal: `find`, `find_by`, `all`, `first`, `one`, `count`, `exists`, `pluck`, `paginate`, `create`, `update`, `destroy`, `delete_all`, `update_all`, `insert_all(..).run()`, association and relation reads and writes, and raw SQL's `run`/`all`/`first`.

Where the code is not scoped, or you mean one specific database, move the argument to `.on(..)` before the `.await`: a function that takes `db: &Db`, a test body, a second database from `MultiDb`, a replica, a transaction handle.

```rust
// before
let reports = Report::query().all(third_db).await?;
// after
let reports = Report::query().all().on(third_db).await?;
```

Your own model methods that take `db: &Db` keep their signature, and so do their callers. Inside them, change the loco-orm calls to `.on(db)`. See [How a query finds its database](/docs/explanation/finding-the-database) for where the database comes from, transactions, spawned tasks and the error you get when there is none.

## Background work is a `Job`

`BackgroundWorker`, `Hooks::connect_workers` and `cargo loco generate worker` are gone. Before:

```rust no-syntax-check="1.x code"
pub struct DownloadWorker { pub ctx: AppContext }

#[async_trait]
impl BackgroundWorker<DownloadArgs> for DownloadWorker {
    fn build(ctx: &AppContext) -> Self { Self { ctx: ctx.clone() } }
    async fn perform(&self, args: DownloadArgs) -> Result<()> { /* .. */ }
}

// src/app.rs
async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
    queue.register(DownloadWorker::build(ctx)).await?;
    Ok(())
}

DownloadWorker::perform_later(&ctx, args).await?;
```

After (`cargo loco generate job download` writes and registers it):

```rust no-syntax-check="methods shown outside their impl block"
pub struct DownloadJob;

impl Job for DownloadJob {
    type Args = Json<DownloadArgs>; // or a model, queued as its id

    fn job_name() -> &'static str { "DownloadWorker" } // see below

    async fn perform(ctx: &AppContext, Json(args): Json<DownloadArgs>) -> Result<()> { /* .. */ }
}

// src/app.rs
fn jobs(jobs: &mut Jobs) {
    jobs.register::<DownloadJob>();
}

DownloadJob::perform_later(&ctx, &Json(args)).await?;
```

| Before | After |
|---|---|
| `perform_later_with_priority(&ctx, args, Some(50))` | `set().priority(50).perform_later(&ctx, &args)` |
| `perform_in(&ctx, args, delay)`, `perform_at(&ctx, args, time)` | `set().wait(delay)`, `set().wait_until(time)` |
| `perform_later_unique(&ctx, args, key)` | `set().unique(key)` |
| `perform_all_later_with_priority(&ctx, jobs)` | `set().priority_by(..).perform_all_later(&ctx, &args)` |
| `queue() -> Option<String>`, `tags() -> Vec<String>` | `queue() -> Option<&'static str>`, `tags() -> &'static [&'static str]` |

**Jobs already in the queue** carry the name of the worker that queued them. They still run if a registered job has that name, so return the old one from `job_name()` until the queue is empty, and keep the argument fields. A job whose name nobody registered, or whose arguments no longer decode, is marked failed with the reason in its last error; fix the job and run `cargo loco jobs retry`.

## Seed files moved to `db/seeds`

| Before | After |
|---|---|
| `src/fixtures/users.yaml` | `db/seeds/users.yaml` |

Run `git mv src/fixtures db/seeds`. While YAML files are left in `src/fixtures`, `cargo loco db seed` fails and names the new folder. Test fixtures stay in `tests/fixtures/`.

## Removed extractors

| Before | After |
|---|---|
| `JsonValidate<T>`, `JsonValidateWithMessage<T>` | `Valid<Json<T>>` |
| `FormValidate<T>`, `FormValidateWithMessage<T>` | `Valid<Form<T>>` |
| `QueryValidate<T>`, `QueryValidateWithMessage<T>` | `Valid<Query<T>>` |
| `SharedStore(svc): SharedStore<T>` in a handler | `Service(svc): Service<T>` |

`Valid` always names the failing fields; the variants without `WithMessage` answered a bare `400`. `ctx.shared_store` is unchanged.

## Migrating from SeaORM to loco-orm

Loco no longer depends on SeaORM, `sea-orm-migration` or sea-query. Its only
ORM is **loco-orm**, re-exported as `loco_rs::orm` (`pub use loco_orm as orm`)
and globbed into `loco_rs::prelude`. `AppContext::db` is a `loco_rs::orm::Db`
instead of a `DatabaseConnection`. The `with-db` feature (on by default) now
means loco-orm + sqlx; `orm` is kept as an alias of `with-db`.

The full guide to the ORM lives in the Loco repository under
`loco-orm/docs/guide/`, and `examples/orm_saas/src/models/` is a worked example
of every model shape below.

### Entities are gone: the `#[model]` struct is the model

There is no `src/models/_entities/` and no `cargo loco db entities`. For each
`_entities/<name>.rs` + `models/<name>.rs` pair, write one struct in
`src/models/<name>.rs`:

```rust
use super::users::User;
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    #[validate(presence)]
    pub title: String,
    pub content: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

- Fields are the columns; the primary key is `Id<Self>`; `created_at` /
  `updated_at` are `Timestamp`.
- Relations are `#[belongs_to(..)]` / `#[has_many(..)]` on the struct, not a
  `Relation` enum plus `Related` impls.
- Validations are `#[validate(..)]` on the fields, not a `Validator` struct and
  an `ActiveModelBehavior::before_save`.
- Methods you had on `impl Model` and `impl ActiveModel` both move to
  `impl Post`. Delete `_entities/`.

### Migrations move to `src/migrations/` and use the Schema DSL

The separate `migration/` crate is gone. Drop it from the workspace and from
your dependencies, along with `sea-orm` and `sea-orm-migration`.

1. Port each `migration/src/m*.rs` to `src/migrations/m*.rs`, written with the
   [Schema DSL](/docs/reference/schema-dsl) (`use loco_rs::orm::migrate::prelude::*;`,
   `impl Change for Migration { fn change(&self, s: &mut Schema) { .. } }`).
   `table_auto_tz`, `pk_auto`, `string_null` and the other
   `sea_orm_migration` helpers become `s.create_table(..)` with `t.id()`,
   `t.string(..).null()`, `t.timestamps()` and so on.
2. List them in `src/migrations/mod.rs`:

   ```rust
   loco_rs::orm::migrations!(crate = loco_rs::orm;
       m20220101_000001_users,
       // inject-above (do not remove this comment)
   );
   ```

3. Implement the new required hook in `src/app.rs`, and drop the `Migrator`
   type parameter everywhere:

   ```rust
   fn migrations() -> loco_rs::orm::migrate::Migrations {
       crate::migrations::all()
   }
   ```

   - `create_app::<Self, Migrator>` → `create_app::<Self>`
   - `cli::main::<App, Migrator>()` → `cli::main::<App>()` in `src/bin/main.rs`

4. **Existing databases.** SeaORM recorded applied versions in
   `seaql_migrations`; loco-orm records them in `schema_migrations`. Insert
   the versions of the ported migrations that are already applied into
   `schema_migrations` (or start from one baseline migration of the current
   schema) instead of re-running them.

`Hooks::truncate`, `Hooks::seed` and `tasks` (was
`register_tasks`) now have defaults, so delete bodies that did nothing. `db seed --dump-tables` is
gone: `db seed --dump` calls `Hooks::dump`, which you override.

### Query API mapping

| SeaORM | loco-orm |
|---|---|
| `posts::Entity::find()` | `Post::query()` (in the prelude as `ModelQuery<Post>`) |
| `.filter(posts::Column::Title.eq(v))` | `Post::filter(Post::title.eq(v))` or `Post::query().filter(..)` |
| `.one(db)` | `.first()` (returns `Option`) |
| `Entity::find().filter(c).one(db)` | `Post::find_by(c)` |
| `Entity::find_by_id(id).one(db)` + `ok_or(EntityNotFound)` | `Post::find(id)` (`orm::Error::NotFound` when missing) |
| `.all(db)` | `.all()` |
| `.order_by_desc(Column::CreatedAt)` | `.order(Post::created_at.desc())` |
| `.count(db)` (`PaginatorTrait`) | `.count()` |
| `.paginate(db, per_page).fetch_page(n)` | `.paginate(page, per_page)` → `orm::Page<T>` |
| `Condition::all().add(a).add(b)` / `Condition::any()` | `a & b` / `a \| b`, or `Cond::all_of([..])` / `Cond::any_of([..])` |
| `.find_also_related(..)` / `.find_with_related(..)` | `.with(Post::user)` on the query (eager loading) |
| `posts::ActiveModel { title: Set(t), .. }.insert(db)` | `Post::new().set(Post::title, t).create()` |
| `let mut am = m.into_active_model(); am.title = Set(t); am.update(db)` | `m.change().set(Post::title, t).update()` |
| `m.delete(db)` / `Entity::delete_many().filter(c).exec(db)` | `m.destroy()` / `Post::filter(c).delete_all()` |
| `db.transaction(\|txn\| Box::pin(async move { .. }))` | `db.transaction(async \|tx\| { .. })` |
| `DbErr` / `ModelError::DbErr(e)` | `orm::Error` / `ModelError::Orm(e)` (boxed) |
| `loco_rs::model::query::*` (`condition()`, `date_range`, `paginate`) | removed: use `Cond`, `between` / `in_range`, and `.paginate(..)` ([Query DSL & pagination](/docs/reference/query-pagination)) |
| `TenantEntity` / `TenantActiveModelExt` | `TenantModel` / `TenantQueryExt` (`multi-tenancy` feature) |

Other API changes that come with it:

- **`Authenticable`** takes the database last:
  `find_by_api_key(key, db)` / `find_by_claims_key(key, db)`, with
  `db: &Db`.
- **The `Db` extractor is removed.** Use `State(db): State<Db>` or `&ctx.db`.
- **Validation rules** (`ValidateWith`) take conditions:
  `r.unique("slug", Post::slug.eq(slug))`, `r.exists("user_id", User::id.eq(id))`,
  `r.unique_except(field, cond, Post::id.eq(id))`.
- **Errors**: `Error::DB(DbErr)` becomes `Error::Orm(..)`. `NotFound` answers
  404, `UniqueViolation` / `Stale` 409, the rest 500. `ModelError` converts
  `NotFound` → `EntityNotFound`, `UniqueViolation` → `EntityAlreadyExists`,
  and validation errors → `Validation`.
- **Tests**: use `boot_test::<App>()` instead of hand-written truncate/seed, and
  `app.scope(Post::count())` instead of SeaORM assertions.

### `sea-orm-cli` is no longer needed

`cargo loco db entities` no longer exists, so you can uninstall `sea-orm-cli`
and drop it from CI. `cargo loco doctor` no longer checks for it. The
database commands are `cargo loco db create | migrate | down | redo | reset |
status | truncate | seed | schema` (see the [CLI reference](/docs/reference/cli)).

## Upgrade from 1.0.x to 1.1

1.1 moves the template engine to **Tera 2** and changes configuration files to
use YAML-safe `<%= ... %>` delimiters.

Most apps need **one line changed** — see below. Nothing here requires
rewriting your templates unless they use `{% macro %}`, `{% import %}`, or
`v.0` array access, none of which Loco's own generated templates use.

### The fast path: hand this to a coding agent

Paste the following into Claude Code (or any coding agent) with your project
open. It is the whole 1.0 → 1.1 change surface, written to be acted on. The
sections after it are the same changes explained for humans.

````text
You are upgrading a Rust web application from Loco 1.0.x to Loco 1.1.

Work through the checklist below in order. For each item: search the codebase
for the pattern, apply the change only where it actually appears, and tell me
what you changed or that the item did not apply. Do not change anything that
is not listed here. When you are done, run `cargo check`, then `cargo loco
doctor`, then the test suite.

1. Cargo.toml — REQUIRED for every app.
   Set `loco-rs` to "1.1".
   If `fluent-templates` appears, set it to:
       fluent-templates = { version = "0.15", features = ["tera"] }
   Version 0.13 pins Tera 1 and will not compile against Loco 1.1. For most
   apps this is the ONLY change needed.

2. Custom Tera filters and functions (Rust code).
   Look for `register_filter`, `register_function` and `register_tester`,
   usually in src/initializers/view_engine.rs or an `after_routes` hook.
   Tera 2 changed the signatures:
       // Tera 1
       fn f(value: &serde_json::Value, args: &HashMap<String, serde_json::Value>)
           -> tera::Result<serde_json::Value>
       // Tera 2
       fn f(value: &tera::Value, kwargs: tera::Kwargs, _: &tera::State)
           -> tera::TeraResult<tera::Value>
   Read named arguments with kwargs.get::<T>("name")? for optional ones and
   kwargs.must_get::<T>("name")? for required ones.
   `&State` cannot be constructed outside the engine, so a filter can no
   longer be unit-tested by calling it. Move the logic into a plain function
   and make the filter a thin wrapper over it, so that function stays testable.
   Do NOT touch `tera.register_function("t", FluentLoader::new(...))`. That
   keeps working unchanged.

3. View and mailer templates (assets/views/**, assets/mailers/**).
   Three Tera 2 changes. Apply each only where it actually appears:
   a. `{% macro %}` and `{% import %}` were removed in favour of components.
      Templates using them need rewriting.
   b. Array access is `v[0]`, not `v.0`.
   c. An undefined variable is now an ERROR where Tera 1 rendered it empty.
      This catches MAILER templates too, so a mail template referencing an
      optional field that is sometimes absent now fails at send time rather
      than rendering nothing. Add `| default(value="")` to those references.
   Templates that Loco generated do not use (a) or (b).

4. Scaffolded list endpoints — only if you generated a scaffold.
   The JSON envelope changed to the framework's own pagination vocabulary:
       per_page    -> page_size
       total       -> total_items
       total_pages -> NEW field, add it
   The query parameter is `page_size` as well. Update any frontend or API
   client reading those fields. If you have a Loco-generated TypeScript
   frontend, regenerate bindings/ with ts-rs.

5. Traits you implemented yourself — skip if you use only built-in drivers.
   - `QueueProvider` now requires `retry_failed`.
   - `StoreDriver` now requires `list` and `stat`.
   - `StorageStrategy` now requires `list`, `stat` and `exists`.
   Every built-in driver and strategy already implements these.

6. Exhaustive `match` expressions that will stop compiling.
   - `loco_rs::doctor::Resource` is now #[non_exhaustive] and gained a
     `ProductionSafety` variant. It sorts FIRST, so the doctor report's
     display order shifts by one; code sorting or comparing Resource sees it.
   - `loco_gen::DeploymentKind` gained a `Lambda` variant.
   - `loco_gen::Component::Scaffold` and ::Controller gained a required
     `auth: bool` field.
   - `loco_gen::AppInfo` gained a `working_dir` field — pass ".".into().
   The loco_gen items matter only if you drive the generator from code.

7. Function signatures you may be calling directly.
   - `bgworker::pg::get_jobs` now returns loco_rs::Result instead of
     Result<_, sqlx::Error>. Code using `?` in a Loco context is unaffected;
     code matching on sqlx::Error needs updating.
   - views::tera_builtins::filters::number::{number_with_delimiter,
     number_to_human_size, number_to_percentage} take (value, Kwargs, &State).
     Templates are unaffected — only direct Rust calls need updating.
   - `build_with_post_process` now runs BEFORE templates are loaded. The
     closure registers into an empty engine and can no longer inspect loaded
     templates, and anything a template calls must be registered by it.

8. `auth.jwt.location` in config is parsed strictly now.
   It accepts a map, or a list of maps, and nothing else. The documented
   shapes are unchanged, but config that used to slip through an untagged
   fallback is now rejected with an error naming the problem.

9. OPTIONAL, no deadline: config templating delimiters.
   `{{ get_env(...) }}` still renders, with a deprecation warning. The
   YAML-safe form is:
       port: <%= get_env(name="PORT", default="5150") %>
   `{` is a YAML flow-mapping indicator, so the old form was never valid YAML
   at rest and format-on-save would rewrite it into `{ { ... } }` and break
   startup. This is a find-and-replace across config/*.yaml.

Do NOT make production config secrets mandatory. That change applies only to
NEWLY generated apps; an existing app's config files are its own.
````

### The one required change: `fluent-templates`

Generated apps use `fluent-templates` for the i18n `t()` function, and it
pinned Tera 1. Bump it in your `Cargo.toml`:

```toml
fluent-templates = { version = "0.15", features = ["tera"] }
```

For most apps this is the **only** change needed. Your view-engine initializer —
including `tera.register_function("t", FluentLoader::new(arc.clone()))` — keeps
working as-is.

### If you register your own filters or functions

Tera 2 changed the signatures. Filters now receive `(Arg, Kwargs, &State)` over
Tera's own `Value` type, instead of `(&Value, &HashMap<String, Value>)` over
`serde_json::Value`:

```rust no-syntax-check="before/after signature comparison; the bodies are elided `{ ... }`"
// Tera 1
fn my_filter(value: &serde_json::Value, args: &HashMap<String, serde_json::Value>)
    -> tera::Result<serde_json::Value> { ... }

// Tera 2
fn my_filter(value: &tera::Value, kwargs: tera::Kwargs, _: &tera::State)
    -> tera::TeraResult<tera::Value> { ... }
```

Read named arguments with `kwargs.get::<T>("name")?` (optional) or
`kwargs.must_get::<T>("name")?` (required).

Note that `&State` cannot be constructed outside the engine, so filters can no
longer be unit-tested by calling them directly. Keep the formatting logic in a
plain function and make the filter a thin wrapper over it — that function stays
testable.

### If your view templates use macros or dotted array access

Tera 2 removed `{% macro %}` / `{% import %}` in favour of components, requires
`v[0]` instead of `v.0` for array access, and **errors on undefined variables**
rather than rendering them as empty. Templates relying on any of these need
editing. Generated Loco apps do not use these constructs.

### Configuration files: `<%= ... %>`

Config templating moved off Tera's `{{ ... }}` to `<%= ... %>`:

```yaml
port: <%= get_env(name="PORT", default="5150") %>
```

`{` is a YAML flow-mapping indicator, so the old form was never valid YAML at
rest — editors and formatters (prettier, yaml-language-server, format-on-save)
would restructure it into `{ { ... } }` and break startup. `<` is not an
indicator, so the new form is an ordinary string scalar and survives formatting
untouched.

This is **not** a required change: the old `{{ ... }}` form still renders, with
a deprecation warning. Converting is a find-and-replace when you get to it.

## Upgrade from 0.16.x to 1.0

1.0 is a large, intentionally-breaking release — the first stable Loco. Its
headline change is the move to **Sea-ORM 2.0**. This section is assembled per
area; start with the Sea-ORM steps, which affect every app that uses a database.
Cross-check the [1.0.0 CHANGELOG](https://github.com/loco-rs/loco/blob/master/CHANGELOG.md)
for anything specific to APIs you use directly.

### Toolchain: Rust 1.94+

Loco 1.0 uses Sea-ORM 2.0, whose MSRV is **Rust 1.94**. Update your toolchain:

```sh
rustup update
```

### Sea-ORM 2.0

Loco upgraded from Sea-ORM 1.1 to Sea-ORM 2.0. For most apps the migration is
mechanical — bump the pins and the CLI — because Loco's `schema` helpers and the
generated model/migration shapes absorb the API changes for you.

**1. Bump the dependency pins.** In your app `Cargo.toml`:

```toml
# before
sea-orm = { version = "1.1", features = ["sqlx-sqlite", "sqlx-postgres", "runtime-tokio-rustls", "macros"] }
# after
sea-orm = { version = "2.0", features = ["sqlx-sqlite", "sqlx-postgres", "runtime-tokio-rustls", "macros"] }
```

And in your `migration/Cargo.toml`:

```toml
# before
sea-orm-migration = { version = "1.1.0", features = [...] }
# after
sea-orm-migration = { version = "2.0", features = [...] }
```

If you depend on `sqlx` directly, bump it to `0.9`.

**2. Update the Sea-ORM CLI** (used by `cargo loco db entities`) to 2.0:

```sh
cargo install sea-orm-cli --version '^2.0'
```

`cargo loco doctor` will now flag a Sea-ORM or Sea-ORM CLI older than `2.0.0-rc`
(`src/doctor.rs:39,52`) — any 2.0 release candidate satisfies the check, so bump
to a 2.0 stable yourself rather than waiting for doctor to tell you.

**3. Regenerate entities (recommended).** Run `cargo loco db entities` so your
`src/models/_entities/` are produced by the 2.0 codegen.

**4. Hand-written queries / migrations.** If you wrote custom raw SQL or custom
migrations, apply these Sea-ORM 2.0 changes (the same ones Loco itself made):

- Raw-`Statement` calls gain a `_raw` suffix. `db.execute(stmt)` →
  `db.execute_raw(stmt)`; `db.query_one(stmt)` / `db.query_all(stmt)` →
  `query_one_raw` / `query_all_raw`. SeaQuery statements (e.g. from
  `Entity::find().into_query()`) are now passed **by reference** and need no
  manual `.build(...)`: `db.query_all(&select)`.
- `sqlx` 0.9 requires runtime-built SQL strings to be wrapped in
  `AssertSqlSafe(...)`: `sqlx::query(AssertSqlSafe(format!(...)))`.
- Bring `ExprTrait` into scope for expression methods: `use sea_orm::ExprTrait;`.
  Replace `Alias::new("col")` with the bare string `"col"`.
- Unsupported-backend branches should return `DbErr::BackendNotSupported { .. }`
  rather than panic; Sea-ORM 2.0 removed the internal panics (a new `DbErr`
  variant carries the case). If you `match` on `DbErr` exhaustively, add the arm.
- `insert_many` no longer needs `.on_empty_do_nothing()`, and
  `exec_with_returning_many` is now `exec_with_returning`.

**5. Note on Postgres auto-increment.** Sea-ORM 2.0 emits
`GENERATED BY DEFAULT AS IDENTITY` instead of `SERIAL` for new
`auto_increment()` columns. Existing tables are unaffected; only newly generated
migrations differ. See the Sea-ORM 2.0 migration guide for the
`option-postgres-use-serial` escape hatch if you need the old behavior.

For the full upstream detail see the
[Sea-ORM 2.0 migration guide](https://www.sea-ql.org/blog/2026-01-12-sea-orm-2.0/).

### Generated code now uses 64-bit primary keys

Newly **generated** models and scaffolds now use `i64` (BIGINT) primary keys and
foreign keys, and the `int`/`unsigned` field types generate 64-bit columns. This
is required by Sea-ORM 2.0 (its codegen maps SQLite integers to `i64`) and
matches the modern bigint-by-default convention.

This only affects code you generate *after* upgrading — your existing tables,
migrations, and entities are untouched. If you scaffold new resources and want
them to relate to older `i32`-keyed tables, make the key types match (either
widen the old ones with a migration, or hand-edit the new `id`/foreign-key
fields back to `i32`).

### Multi-database: `ExtraDbInitializer` → `MultiDbInitializer`

The single-extra-connection initializer (`initializers.extra_db`, which layered a
bare `Extension<DatabaseConnection>`) was removed. Use `MultiDbInitializer` with a
one-entry `initializers.multi_db` map instead, and extract the connection with
`Extension<MultiDb>`:

```rust
// before: Extension<DatabaseConnection>
// after:
let conn = multi_db.get("<name>")?;
```

Move whatever you configured under `extra_db` into a one-entry `multi_db` map.

### `AppContext` is now `#[non_exhaustive]` — construct with the builder

Field access (`ctx.db`, `ctx.config`, `State`/`FromRef` extraction) is unchanged,
so most apps need no change. But direct struct-literal construction and exhaustive
pattern matches on `AppContext` from outside the framework no longer compile (this
makes future context fields non-breaking to add). If you built an `AppContext` by
hand — e.g. in a custom boot or test harness — use the builder:

```rust
let ctx = AppContext::builder(environment, db, config)   // builder(environment, config) without `with-db`
    .queue_provider(queue)
    .mailer(mailer)
    .storage(storage)
    .build();
```

### `loco_rs::Error` is now `#[non_exhaustive]`

The framework's `Error` enum is marked `#[non_exhaustive]` so new variants can be
added in the future without a breaking change. If you `match` on `loco_rs::Error`
(or `loco_rs::prelude::Error`) exhaustively, add a wildcard arm:

```rust
match err {
    Error::NotFound => { /* ... */ }
    // ...handle the variants you care about...
    _ => { /* fallback */ }
}
```

Most apps use `Result<T>` / `?` and never match on `Error` directly, so no change
is needed.

### More accurate HTTP status codes for errors

`IntoResponse for Error` previously collapsed most variants to `500`. Now
`Model(EntityNotFound)` → `404`, `Model(EntityAlreadyExists)` → `409`, and model
validation / form-body rejections → `4xx` (matching JSON rejections); genuinely
internal errors still return `500`. This is behavior-only — no API changed — but
if your tests asserted the old `500`s, update them to the corrected codes.

### Background job priorities (Redis backend is breaking)

Background jobs now support a **priority** (higher numbers run first). You can
enqueue with an explicit priority:

```rust
DownloadWorker::perform_later_with_priority(&ctx, args, Some(42)).await?;
```

- **Postgres / SQLite: no action needed.** A `priority` column is added to the
  queue table automatically on startup; existing jobs default to priority `0`.
- **Redis: breaking.** To order by priority, the Redis backend now stores the
  queue as a **Sorted Set (ZSET)** instead of a List. Jobs already sitting in the
  old List-based queue keys will not be picked up after upgrading. **Drain your
  Redis queues before deploying 1.0** (let workers finish in-flight jobs on
  the old version, or clear the queue if you can re-enqueue). Newly enqueued jobs
  use the ZSET format automatically.

Mailer jobs enqueue at priority `100` by default; override per mailer via
`MailerOpts { priority, .. }`.

### `perform_later` returns the job id

`Worker::perform_later` now returns the enqueued job's id
(`Result<String>` instead of `Result<()>`), and `Queue::enqueue` returns
`Result<Option<String>>`. Existing call sites keep working — `perform_later(..)
.await?;` simply ignores the returned id. Capture it when you want to track
status:

```rust
let job_id = DownloadWorker::perform_later(&ctx, args).await?;
```

### Background queue is now a `QueueProvider` adapter

`bgworker::Queue` is now a newtype over `Arc<dyn QueueProvider>`, so backends are
pluggable. All queue methods keep the same signatures and behavior. Only two
source-level changes affect callers:

- Construct a no-op queue with `Queue::empty()` instead of `Queue::None`.
- Code that pattern-matched the enum variants (e.g. `Queue::Postgres(pool, ..)` to
  reach the raw pool) no longer compiles — use the provider methods instead.

### `PageResponse` carries a `meta: PagerMeta`

Pagination results moved the flat `total_pages` / `total_items` fields into a
`meta: PagerMeta` (which also carries `page` and `page_size`):

```rust
// before
let total = page.total_pages;
// after
let total = page.meta.total_pages;   // also: page.meta.page, page.meta.page_size, page.meta.total_items
```

### Storage: `MirrorStrategy` / `BackupStrategy` → `ReplicatedStrategy`

The two strategies were the same primary-plus-secondaries replication engine and
are now one `storage::strategies::replicated::ReplicatedStrategy` with a single
`FailurePolicy` enum:

```rust
// MirrorStrategy::new(p, s, MirrorAll)  ->
ReplicatedStrategy::mirror(p, s, FailurePolicy::FailIfAny);
// BackupStrategy::new(p, s, BackupAll)  ->
ReplicatedStrategy::backup(p, s, FailurePolicy::FailIfAny);
```

Old `FailureMode` maps: `AllowMirrorFailure` / `AllowBackupFailure` → `AllowAll`,
`AtLeastOneFailure` → `AllowSingleFailure`, `CountFailure(n)` → `FailAtFailures(n)`.
Former-backup secondary writes now run concurrently (were sequential); the
collected errors and failure decision are unchanged.

### Storage: local driver no longer roots at `/` (security)

`storage::drivers::local::new()` previously rooted the store at `/`, so a key
derived from user input could escape to the whole disk (key `etc/passwd` read
`/etc/passwd`). It now roots at the current working directory. If you relied on
absolute-path keys, opt back in explicitly:

```rust
local::new_with_prefix("/your/root")
```

### Config: `{env}.local.yaml` now deep-merges over `{env}.yaml`

Previously the first existing file won and the other was ignored, so a
`.local.yaml` had to restate the whole config. Both files now layer with local
precedence: mappings merge recursively; scalars and sequences in local replace the
base value (sequences are **not** concatenated). If you kept a full-config
`.local.yaml`, trim it to just the keys you override — base keys now persist
unless explicitly overridden.

### Fallback middleware defaults to `404`

When the built-in fallback is enabled without an explicit `code`, it now returns
`404 Not Found` (matching its docs and the bundled not-found page) instead of
`200 OK`. If you relied on the enabled fallback returning `200`, set `code: 200`
explicitly. The file-based fallback (`ServeFile`) is unaffected.

### `remote_ip` rebuilt on `axum-client-ip`; `trusted_proxies` removed (security)

**This is a silent, security-relevant change.** An old config's `trusted_proxies:`
key is now an unknown field and is **ignored without error**, so review your
`remote_ip` config before upgrading — it will not fail to load.

Previously the middleware walked `X-Forwarded-For` right-to-left, skipping any
address in a `trusted_proxies` CIDR list (or a built-in RFC-1918 + loopback list).
It now trusts exactly **one** configured source (`source: ClientIpSource`, default
`RightmostXForwardedFor`) and does **no** CIDR filtering.

- **Single reverse-proxy deployments:** unaffected.
- **Multi-hop topologies (CDN → LB → ingress):** configure your innermost hop to
  set the client IP (e.g. nginx `set_real_ip_from` / `real_ip_recursive`), or
  point `source` at a provider header (`CfConnectingIp`, `CloudFrontViewerAddress`,
  `XRealIp`, `ConnectInfo`, …).

The `RemoteIP` extractor and its `Display` output are unchanged.

### JWT: `algorithm()` restricted to the HMAC family

`JWT::algorithm()` now takes `loco_rs::auth::jwt::JWTAlgorithm`
(`HS256` / `HS384` / `HS512`) instead of `jsonwebtoken::Algorithm`. Asymmetric
algorithms — which could never work with Loco's shared base64 secret and silently
produced broken tokens — are no longer representable. If you passed a
`jsonwebtoken::Algorithm`, switch to the matching `JWTAlgorithm` variant.

### View engine: use `TeraView::build_with_post_process`

In `after_routes`, replace `TeraView::build()?.post_process(...)` with the
combined constructor:

```rust no-syntax-check="before/after expression fragments, not a whole item"
// before
engines::TeraView::build()?.post_process(move |tera| {
    tera.register_function("t", FluentLoader::new(arc.clone()));
    Ok(())
})?
// after
engines::TeraView::build_with_post_process(move |tera| {
    tera.register_function("t", FluentLoader::new(arc.clone()));
    Ok(())
})?
```

### Mailer: `Template::new(dir)` now returns `Result`

Email templates render through a full Tera instance (so they support inheritance
and shared templates). Standard usage via `Mailer::mail_template` is unchanged; if
you called `Template::new(dir)` directly, add `?`:

```rust
let tpl = Template::new(dir)?;
```

### Tasks: `Vars::cli_arg` returns `Result<&str>`

`Vars::cli_arg` now returns `Result<&str>` (was `Result<&String>`). Callers that
relied on `&String` (e.g. `.clone()` into a `String`) should use `.to_owned()`.

### Dependency majors

1.0 bumps several dependency majors. These are transitive for most apps — you
only need to act if you use one of these crates **directly** through Loco's
public API: `thiserror` 1→2, `tower` 0.4→0.5, `heck`→0.5, `byte-unit` 4→5,
`ipnetwork` 0.20→0.21, `strum`→0.27, `redis` 0.31→1, `bb8-redis`→0.26,
`opendal` 0.54→0.57. `serde_yaml` (archived) was replaced by the maintained
`serde_yaml_ng` fork.

### Feature-flag changes (1.0)

- `auth_jwt` → `auth`.
- `bg_redis` → `worker_redis`; `bg_pg`/`bg_sqlt` → `worker`. `default` now includes
  `worker` (Postgres+SQLite queues); add `worker_redis` for a Redis queue.
- `integration_test` removed (was dead).
- `loco new` now offers Redis/Postgres/SQLite queue backends and (serverside)
  embedded assets.

## Upgrade from 0.15.x to 0.16.x

### Use `AppContext` instead of `Config` in `init_logger` in the `Hooks` trait

PR: [#1418](https://github.com/loco-rs/loco/pull/1418)

If you are supplying an implementation of `init_logger` in your `impl` of the `Hooks` trait in order to set up your own logging, you will need to make the following change:

```diff
- fn init_logger(config: &config::Config, env: &Environment) -> Result<bool> {
+ fn init_logger(ctx: &AppContext) -> Result<bool> {
```

Any code in your `init_logger` implementation that makes use of the `config` can access it through `ctx.config`. In addition, you will also be able to access anything else in the `AppContext`, such as the new `shared_store`. The `env` parameter is also removed, as that is accessible from the `AppContext` as `ctx.environment`.

### Swap to validators builtin email validation

PR: [#1359](https://github.com/loco-rs/loco/pull/1359)

Swap from using the loco custom email validator, to the builtin email validator from `validator`.

```diff
- #[validate(custom (function = "validation::is_valid_email"))]
+ #[validate(email(message = "invalid email"))]
  pub email: String,
```

### Job system

PR: [#1384](https://github.com/loco-rs/loco/pull/1384)
PR: [#1396](https://github.com/loco-rs/loco/pull/1396)

Two major changes have been made to the background job system:

1. The Redis provider is no longer Sidekiq-compatible and uses a custom implementation
2. All providers (Redis, PostgreSQL, SQLite) now support tag-based job filtering

#### What Changed

##### Removing Sidekiq Compatibility

The Redis background job system has been completely refactored, replacing the Sidekiq-compatible implementation with a new custom implementation. This provides greater flexibility and improved performance, but means:

- Jobs pushed from older Loco versions (pre-0.16) will not be recognized or processed
- The Redis data structures have changed entirely
- There is no automatic migration path for existing queued jobs

##### Adding Job Filtering

A new tag-based job filtering system has been added to all background worker providers:

- Workers can now specify which tags they're interested in processing
- Jobs can be tagged when enqueued
- Workers with no tags only process untagged jobs, while tagged workers process jobs with matching tags
- The same API is used across all providers

#### How to Upgrade

To upgrade to the new job system:

1. **Process existing jobs**:

   - Make sure all jobs in your queue are processed/completed before upgrading

2. **Clean up old data**:

   - For Redis: Flush the Redis database used for jobs (`FLUSHDB` command)
   - For PostgreSQL: Drop the job queue tables
   - For SQLite: Delete the job queue tables

3. **Update Loco**:
   - Update to Loco 0.16+
   - Loco will automatically create new job tables with the correct schema on first run

### Generic Cache

PR: [#1385](https://github.com/loco-rs/loco/pull/1385)

The cache API has been refactored to support storing and retrieving any serializable type, not just strings. This is a breaking change that requires updates to your code:

#### Breaking Changes:

1. **Type Parameters Required**: All cache methods now require explicit type parameters
2. **Method Signatures**: Some method signatures have changed to support generics
3. **Object Serialization**: Any type you store must implement `Serialize` and `Deserialize` from serde

#### Migration Guide:

**Before:**

```rust
// Get a string value from cache
let value = cache.get("key").await?;

// Insert or get with callback
let value = app_ctx.cache.get_or_insert("key", async {
    Ok("value".to_string())
}).await.unwrap();

// Insert or get with expiry
let value = app_ctx.cache.get_or_insert_with_expiry("key", Duration::from_secs(300), async {
    Ok("value".to_string())
}).await.unwrap();
```

**After:**

```rust
// Get a string value from cache - specify the type
let value = cache.get::<String>("key").await?;

// Direct insert with any serializable type
cache.insert("key", &"value".to_string()).await?;

// Insert or get with callback - specify return type
let value = app_ctx.cache.get_or_insert::<String, _>("key", async {
    Ok("value".to_string())
}).await.unwrap();

// Store complex types
#[derive(Serialize, Deserialize)]
struct User {
    name: String,
    age: u32,
}

let user = app_ctx.cache.get_or_insert_with_expiry::<User, _>(
    "user:1",
    Duration::from_secs(300),
    async {
        Ok(User { name: "Alice".to_string(), age: 30 })
    }
).await.unwrap();
```

#### Implementing for Custom Types:

For your custom types to work with the cache, ensure they implement `Serialize` and `Deserialize`:

```rust
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize)]
struct MyType {
    // fields...
}
```

### Authentication Error Handling

Authentication error handling has been improved to better distinguish between actual authorization failures and system errors:

1. **System errors now return 500**: Database errors during authentication now return Internal Server Error (500) instead of Unauthorized (401)
2. **Improved error logging**: Authentication errors are now logged with detailed messages using `tracing::error`
3. **Message changes**: Generic error messages have been updated from "other error: '{e}'" to "could not authorize"

#### Migration Guide:

If you have code that relies on database errors during authentication returning 401 status codes, you'll need to update your error handling. Any code expecting a 401 for database connectivity issues should now handle 500 responses as well.

Client applications should be prepared to handle both 401 and 500 status codes during authentication failures, with 401 indicating authorization problems and 500 indicating system errors.

### Server side rendering
We had some changes in Tera template. go to `src/initializers/view_engine.rs` and replace the `after_routes` function with:
```rust
async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
        let tera_engine = if std::path::Path::new(I18N_DIR).exists() {
            let arc = std::sync::Arc::new(
                ArcLoader::builder(&I18N_DIR, unic_langid::langid!("en-US"))
                    .shared_resources(Some(&[I18N_SHARED.into()]))
                    .customize(|bundle| bundle.set_use_isolating(false))
                    .build()
                    .map_err(|e| Error::string(&e.to_string()))?,
            );
            info!("locales loaded");

            engines::TeraView::build()?.post_process(move |tera| {
                tera.register_function("t", FluentLoader::new(arc.clone()));
                Ok(())
            })?
        } else {
            engines::TeraView::build()?
        };

        Ok(router.layer(Extension(ViewEngine::from(tera_engine))))
    }
```

## Upgrade from 0.14.x to 0.15.x

### Upgrade validator crate

PR: [#1199](https://github.com/loco-rs/loco/pull/1199)

Update the `validator` crate version in your `Cargo.toml`:

From

```
validator = { version = "0.19" }
```

To

```
validator = { version = "0.20" }
```

### User claims

PR: [#1159](https://github.com/loco-rs/loco/pull/1159)

- Flattened (De)Serialization of Custom User Claims:
  The `claims` field in `UserClaims` has changed from `Option<Value>` to `Map<String, Value>`.

- Mandatory Map Value in `generate_token` function:
  When calling `generate_token`, the `Map<String, Value>` argument is now required. If you are not using custom claims, pass an empty map (`serde_json::Map::new()`).

- Updated generate_token Signature:
  The `generate_token` function now takes `expiration` as a value instead of a reference.

### Pagination Response

PR: [#1197](https://github.com/loco-rs/loco/pull/1197)

The pagination response now includes the `total_items` field, providing the total number of items available.

```JSON
{"results":[],"pagination":{"page":0,"page_size":0,"total_pages":0,"total_items":0}}
```

### Explicit id in migrations

PR: [#1268](https://github.com/loco-rs/loco/pull/1268)

Migrations using `create_table` now require `("id", ColType::PkAuto)`, new migrations will have this field automatically added.

```diff
  async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(m, "movies",
            &[
+           ("id", ColType::PkAuto),
            ("title", ColType::StringNull),
            ],
            &[
            ("user", ""),
            ]
        ).await
    }
```

## Upgrade from 0.13.x to 0.14.x

### Upgrading from Axum 0.7 to 0.8

PR: [#1130](https://github.com/loco-rs/loco/pull/1130)
The upgrade to Axum 0.8 introduces a breaking change. For more details, refer to the [announcement](https://tokio.rs/blog/2025-01-01-announcing-axum-0-8-0).

#### Steps to Upgrade

- In your `Cargo.toml`, update the Axum version from `0.7.5` to `0.8.1`.
- Replace use `axum::async_trait`; with use `async_trait::async_trait;`. For more information, see [here](https://tokio.rs/blog/2025-01-01-announcing-axum-0-8-0#async_trait-removal).
- The URL parameter syntax has changed. Refer to [this section](https://tokio.rs/blog/2025-01-01-announcing-axum-0-8-0#path-parameter-syntax-changes) for the updated syntax. The new path parameter format is:
  The path parameter syntax has changed from `/:single` and `/*many` to `/{single}` and `/{*many}`.

### Extending the `boot` Function Hook

PR: [#1143](https://github.com/loco-rs/loco/pull/1143)

The `boot` hook function now accepts an additional Config parameter. The function signature has changed from:

From

```rust
async fn boot(mode: StartMode, environment: &Environment) -> Result<BootResult> {
     create_app::<Self, Migrator>(mode, environment).await
}
```

To:

```rust
async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult> {
     create_app::<Self, Migrator>(mode, environment, config).await
}
```

Make sure to import the `Config` type as needed.

### Upgrade validator crate

PR: [#993](https://github.com/loco-rs/loco/pull/993)

Update the `validator` crate version in your `Cargo.toml`:

From

```
validator = { version = "0.18" }
```

To

```
validator = { version = "0.19" }
```

### Extend truncate and seed hooks

PR: [#1158](https://github.com/loco-rs/loco/pull/1158)

The `truncate` and `seed` functions now receive `AppContext` instead of `DatabaseConnection` as their argument.

From

```rust
async fn truncate(db: &DatabaseConnection) -> Result<()> {}
async fn seed(db: &DatabaseConnection, base: &Path) -> Result<()> {}
```

To

```rust
async fn truncate(ctx: &AppContext) -> Result<()> {}
async fn seed(_ctx: &AppContext, base: &Path) -> Result<()> {}
```

Impact on Testing:

Testing code involving the seed function must also be updated accordingly.

from:

```rust no-syntax-check="`...` elides the rest of the closure body"
async fn load_page() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx.db).await.unwrap();
        ...
    })
    .await;
}
```

to

```rust no-syntax-check="`...` elides the rest of the closure body"
async fn load_page() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        ...
    })
    .await;
}
```

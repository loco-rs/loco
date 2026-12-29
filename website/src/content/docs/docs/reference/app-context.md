---
title: AppContext & prelude
description: "The AppContext struct field-by-field, and everything use loco_rs::prelude::* brings into scope."
sidebar:
  order: 6
---

`AppContext` is the cloneable, `axum`-`State`-compatible struct that carries every shared resource of a Loco app (database handle, cache, queue, mailer, storage, config, and an open-ended DI slot). `loco_rs::prelude` is the single-import surface app code pulls in instead of naming individual `loco_rs` and `axum` paths. Both are declared in `src/app.rs` and `src/prelude.rs`.

## `AppContext`

Its fields are those of `app::Components`, which it derefs to:

```rust no-syntax-check="Loco's own definition, with its private field"
#[derive(Clone)]
pub struct AppContext(Arc<Components>);

#[derive(Clone)]
#[non_exhaustive]
pub struct Components {
    pub environment: Environment,
    #[cfg(loco_db)] // a database feature is on: `sqlite` or `postgres`
    pub db: loco_rs::orm::Db,
    pub queue_provider: Option<Arc<bgworker::Queue>>,
    pub config: Config,
    #[cfg(feature = "mailer")]
    pub mailer: EmailSender,
    pub storage: Arc<Storage>,
    pub cache: Arc<cache::Cache>,
    pub shared_store: Arc<SharedStore>,
    pub clock: Clock,
    pub routes: RouteTable,
    pub errors: ErrorReporter,
}
```

### Reading, cloning and changing

- Read a field as `ctx.db` or `ctx.config`. Cloning the context copies one pointer, whatever the size of the config.
- A field cannot be moved out of the context: write `ctx.config.clone()`, or borrow it.
- With a `mut ctx`, `ctx.config.server.port = 5150` changes that context alone. Clones taken before keep their value.
- `AppContext` implements axum's `FromRef` for the type of each field, so a handler can extract a single field directly — e.g. `State<Db>` or `State<Arc<cache::Cache>>` — instead of always taking the whole `State<AppContext>`.

### Fields

| Field | Type | Feature gate | Purpose |
|---|---|---|---|
| `environment` | `Environment` | none | Which profile the app booted under (`Production` / `Development` / `Test` / `Any(String)`); drives config-file selection. |
| `db` | `loco_rs::orm::Db` (loco-orm) | `sqlite` or `postgres` | The cloneable, pooled loco-orm database handle that queries run on (`Post::find(id).await` in a handler picks it up from the request; see [how a query finds its database](/docs/explanation/finding-the-database)) and used by `db::converge` to run migrations. A handler can take it alone as `State(db): State<Db>`. Absent entirely from the struct when neither feature is on. |
| `queue_provider` | `Option<Arc<bgworker::Queue>>` | none | The background-job queue (Redis, Postgres or SQLite). `None` unless `workers.mode` is `BackgroundQueue`. |
| `config` | `Config` | none | The fully loaded, deserialized `config/<environment>.yaml` (+ `.local.yaml` overlay). |
| `mailer` | `EmailSender` | `#[cfg(feature = "mailer")]` | The email-sending backend (SMTP or stub); without a `mailer` block, one that is not configured. |
| `storage` | `Arc<Storage>` | none | The file/object storage abstraction (local disk or a cloud backend selected by the `storage` config; the cloud ones need `storage-s3`, `storage-azure` or `storage-gcs`). |
| `cache` | `Arc<cache::Cache>` | none | The cache handle (in-memory, database, Redis or null backend, selected by the `cache` config; Redis needs the `redis` feature, the database one `sqlite` or `postgres`). |
| `shared_store` | `Arc<SharedStore>` | none | A `TypeId`-keyed, concurrent DI container (backed by `DashMap`) for stashing arbitrary app-defined services — see below. |
| `clock` | `Clock` | none | The app's source of the current time (`ctx.clock.now()`, or `loco_rs::clock::now()` where no ctx is in reach). The system clock in production; tests move it with `freeze` / `travel` / `travel_to` / `travel_back`. Clones share one state, and every request runs inside it, so JWT, session, sealed-cookie and cache expiry all follow it. |
| `routes` | `RouteTable` | none | Every route of the app and the handler that answers it, filled at boot. Build URLs from it with `ctx.path(posts::show, id)` / `ctx.url_for(..)`; `ctx.routes.routes()` lists every route. |
| `errors` | `ErrorReporter` | none | The error reporter: `ctx.errors.report(&err, loco_rs::context!(..))` sends an error to the sinks that `errors.sinks` names. See [See what a request did](/docs/how-to/see-what-a-request-did). |

`db` (without a database feature, `sqlite` or `postgres`) and `mailer` (without the `mailer` feature) are the only fields that are compiled out — every other field is unconditionally present, with `Option`/empty-default standing in for "not configured."

### Constructing one: `builder` / `into_builder`

App code cannot write a struct literal for `AppContext`, nor use functional-update syntax (`AppContext { storage, ..ctx }`). Adding a field in a later release is therefore not a breaking change. Two constructors take its place:

- `AppContext::builder(environment, db, config)` — or `builder(environment, config)` without a database feature — returns an `AppContextBuilder`. The required components are arguments; `queue_provider`, `mailer`, `storage`, `cache`, `shared_store`, `clock`, `routes` and `errors` are setter methods, and `build()` fills any of them left unset with a default (no queue, a mailer that is not configured, null storage driver, null cache, empty shared store, system clock, an empty route table that boot fills, the `log` sink).
- `ctx.into_builder()` turns an existing context back into a builder carrying **every** component over. This is what [`Hooks::after_context`](/docs/reference/hooks) should use: starting fresh from `AppContext::builder` compiles, but silently drops whatever boot already put on the context (the mailer, the queue provider, the cache, the shared store), whereas round-tripping replaces one component and keeps the rest.

```rust
use loco_rs::storage::{self, Storage};

async fn after_context(ctx: AppContext) -> Result<AppContext> {
    Ok(ctx
        .into_builder()
        .storage(Storage::single(storage::drivers::local::new()).into())
        .build())
}
```

### `SharedStore` — the generic DI slot

`shared_store: Arc<SharedStore>` is a small heterogeneous store for services that don't have a dedicated `AppContext` field. Its API:

- `insert<T: 'static + Send + Sync>(&self, val: T)`
- `remove<T>(&self) -> Option<T>`
- `get_ref<T>(&self) -> Option<RefGuard<'_, T>>` — borrowed access via a `Deref<Target = T>` guard
- `get<T: Clone + 'static + Send + Sync>(&self) -> Option<T>` — cloning access
- `contains<T>(&self) -> bool`

To read a stashed value in a handler, use the `Service<T>` extractor (`controller::extractor::app::Service`, in the prelude). It clones the value, and answers `500` naming the type if `T` was never inserted.

## `loco_rs::prelude`

`use loco_rs::prelude::*;` (`src/prelude.rs`) is the standard single import for app code (controllers, models, workers, tasks). It re-exports, unconditionally unless noted:

**Async / axum plumbing**
- `async_trait::async_trait`
- `axum::debug_handler`
- `axum::extract::{Form, Multipart, Path, Query, State}`
- `axum::response::{IntoResponse, Response}`
- `axum::routing::{delete, get, head, options, patch, post, put, trace}`
- `axum_extra::extract::cookie`

**Third-party helpers**
- `chrono::NaiveDateTime as DateTime`
- `include_dir::{include_dir, Dir}` (with `mailer`)
- `axum::http::{header, StatusCode}`
- `serde_json::json as data` — sugar so controller/view code can write `data!({"item": ..})` instead of `json!`
- `validator::Validate`

**Core Loco types**
- `app::{AppContext, Initializer}`
- `clock::{self, Clock}`
- `bgworker::Queue` and `jobs::{Job, JobArgs, Jobs}`
- `errors::{Error, OrErr, OrNotFound, HttpError}` and `Result` (the crate's `Result<T, Error>` alias), and the derives `HttpError` and `FilteredDebug`
- `mailer` (the module itself) and `mailer::{Mail, MailDefaults, Mailer}` (with `mailer`)
- `task::{self, Task, TaskInfo}`
- `validation::{self, Validatable}`

**Controller layer**
- `controller::{bad_request, not_found, unauthorized}` — error-response constructor fns
- `controller::format` — the response-builder module (`format::json`, `format::render()`, ...)
- `controller::middleware::format::{Format, RespondTo}` — content-negotiation extractor/enum
- `controller::middleware::remote_ip::RemoteIP` — computed-client-IP extractor
- `controller::middleware::{powered_by::PoweredBy, request_id::RequestId}` — layers to name in `Hooks::middleware`
- `controller::middleware::MiddlewareStack` — the stack `Hooks::middleware` edits, with `push`, `unshift`, `insert_before`, `insert_after`, `swap` and `remove` (see the [middleware catalog](/docs/reference/middleware))
- `controller::extractor::app::{Service, Settings}` — the DI and settings extractors (see above)
- `controller::extractor::valid::{Valid, Invalid}` and, with a database, `{ValidWith, ValidateWith, Rules}` — validating extractors
- `controller::views::{engines::TeraView, ViewEngine, ViewRenderer}`
- `controller::{Json, Resources, RouteInfo, RouteSet, RouteTable}`, the `resource!` and `resources!` macros, and `controller::rate_limit::RateLimit`
- `controller::{path, PathParams}` — a URL from its handler
- `controller::inertia::{Inertia, InertiaConfig}`

**Feature-gated**
- `#[cfg(feature = "auth")] auth::{Authentication, RequireAuthentication}`, `auth::session::{Session, CurrentUser, MaybeCurrentUser, SessionUser, Flash}`, `auth::cookies::{SignedCookies, EncryptedCookies}`, `controller::extractor::webhook::{SignedWebhook, WebhookSource}`, and `controller::middleware::forgery_protection::CsrfToken`
- `#[cfg(feature = "oauth")] auth::oauth::{Identity, OAuthFailure, OAuthHandler, SignIn}`
- `#[cfg(feature = "notifications")] notifications::{self, Notifier}`
- With a database feature, `sqlite` or `postgres` (`#[cfg(loco_db)]`):
  - `orm` — the ORM crate itself (`loco_rs::orm`, i.e. loco-orm), for names the prelude does not carry: `orm::Page`, `orm::LikePattern`, `orm::sanitize_like`, `orm::migrate`, and the ORM's own `orm::Error` / `orm::Result` / `orm::Json` / `orm::Query`
  - `loco_orm::prelude::*` — the `#[model]` attribute, `Db`, `Id`, `Timestamp`, `Date`, `Time`, `NaiveDateTime`, `Uuid`, `Decimal`, `Cond`, `Expr`, `Page`, `Draft`, `Transaction`, `db_enum!`, and the method-carrier traits (imported unnamed) that put `.eq/.gt/.like/...`, `.save`, `.paginate` and the rest on models, columns and queries. The prelude's own `Error`, `Result`, `Json` and `Query` (axum's extractor) shadow the ORM names of the same spelling
  - `ModelQuery` — `loco_orm::Query` under a name that does not clash with axum's `Query`, for model methods that return a query: `fn published() -> ModelQuery<Post>`
  - `select` (the query builder's, `loco_orm::sql::select`) and the `sql` module of SQL functions (`sql::count()`, `sql::sum(..)`, ...)
  - `model::{ModelError, ModelResult}`
  - `controller::extractor::record::Record` — the record named by `{id}`, or a `404`
  - `controller::views::pagination::{Pager, PagerMeta, PaginationQuery, PaginationUpTo}` — `Query(p): Query<PaginationQuery>` in, `Pager::from(page)` out
  - `model::{TenantModel, TenantQueryExt}` — tenant scoping helpers
- `#[cfg(feature = "testing")] crate::testing::prelude::*` — pulled in only for apps/tests built with the `testing` feature

Source: `src/prelude.rs`.

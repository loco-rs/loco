---
title: Hooks trait
description: "The complete Hooks trait surface: every required and provided method, its signature, and when it runs."
sidebar:
  order: 7
---

`Hooks` is the single trait every Loco application implements — typically on a `struct App` in `src/app.rs` — to wire routing, workers, tasks, migrations, database seed/truncate, and lifecycle callbacks. `loco new` writes an `impl Hooks for App` for you; this page is the exhaustive reference for what that `impl` can and must contain.

## Required methods

No default implementation. The trait will not compile without these. Methods shown as `async fn` are written that way in your `impl`; no `#[async_trait]` is needed.

| Method | Signature | Purpose |
|---|---|---|
| `app_name` | `fn app_name() -> &'static str` | Returns the app's crate name (conventionally `env!("CARGO_CRATE_NAME")`). |
| `routes` | `fn routes(routes: &mut RouteSet)` | Draws the application's routes. Starters call `routes::draw(routes)`, which lives in `src/routes.rs`. See [Add a controller](/docs/how-to/add-controller). |

## Provided methods

Have a default implementation; override to change behavior.

| Method | Signature | Default behavior |
|---|---|---|
| `app_version` | `fn app_version() -> String` | Returns `"dev".to_string()`. |
| `boot` | `async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult>` | Calls `create_app::<Self>(mode, environment, config)`, which builds the context, converges the database (migrate, recreate or truncate, as configured) and the queue, then runs the app. Override only to boot differently. |
| `serve` | `async fn serve(app: AxumRouter, ctx: &AppContext, serve_params: &ServeParams) -> Result<()>` | Binds a `tokio::net::TcpListener` on `serve_params.binding:serve_params.port` and answers requests with the limits of [`server.timeouts`, `server.max_connections`](/docs/reference/configuration#server) and [`shutdown_timeout`](/docs/reference/configuration#shutdown_timeout) until a shutdown signal; then calls `Self::on_shutdown(&ctx)`. |
| `authentication` | `#[cfg(feature = "auth")] fn authentication() -> loco_rs::auth::Authentication` | Takes the id in the session as it is. Override with [`Authentication::by::<User>()`](#authentication--name-the-user-model). |
| `init_logger` | `fn init_logger(_ctx: &AppContext) -> Result<bool>` | Returns `Ok(false)`, meaning Loco initializes its own tracing/logging stack. |
| `load_config` | `async fn load_config(env: &Environment) -> Result<Config>` | Returns `env.load()` — the standard `config/{env}.yaml` (+ `.local.yaml` overlay) loading path. |
| `before_routes` | `async fn before_routes(_ctx: &AppContext) -> Result<AxumRouter<AppContext>>` | Returns `Ok(AxumRouter::new())` — an empty router. |
| `after_routes` | `async fn after_routes(router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter>` | Returns `Ok(router)` unchanged. |
| `initializers` | `async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>>` | Returns `Ok(vec![])` — no initializers. |
| `middleware` | `fn middleware(stack: &mut MiddlewareStack)` | Leaves the built-in stack as it is. Edit it by type: [`middleware`](#middleware--edit-the-middleware-stack). |
| `before_run` | `async fn before_run(_app_context: &AppContext) -> Result<()>` | Returns `Ok(())` — no-op. |
| `after_context` | `async fn after_context(ctx: AppContext) -> Result<AppContext>` | Returns `Ok(ctx)` unchanged. |
| `models` | `fn models(_models: &mut Models)` | Lists no models. The models `cargo loco describe` prints and the console can use. |
| `log_layers` | `fn log_layers(_ctx: &AppContext) -> Result<Vec<BoxedLayer>>` | Adds no layers to Loco's logger. Override to add an exporter, see [See what a request did](/docs/how-to/see-what-a-request-did). |
| `tasks` | `fn tasks(_tasks: &mut Tasks)` | Registers no tasks. Override to add `cargo loco task` entries. |
| `jobs` | `fn jobs(_jobs: &mut Jobs)` | Registers no jobs. List every `Job` type here so a worker can run what `perform_later` queued. |
| `migrations` | `#[cfg(loco_db)] fn migrations() -> loco_rs::orm::migrate::Migrations` | Returns an empty list, for an app whose only database is the one of its queue. Override with `crate::migrations::all()`, the list built with `loco_rs::orm::migrations!` in `src/migrations/mod.rs`. `cargo loco doctor --wiring` reports a migration file that is not in the list. |
| `schema` | `#[cfg(loco_db)] fn schema() -> Option<fn(&mut Schema)>` | Returns `None`, so `cargo loco db schema load` refuses. The first `cargo loco db schema dump` writes this method, returning the schema in `db/schema.rs`. |
| `truncate` | `#[cfg(loco_db)] async fn truncate(ctx: &AppContext) -> Result<()>` | Empties every table except `schema_migrations` and `ar_internal_metadata` (`DatabaseTasks::truncate_all`). Runs at boot when `database.dangerously_truncate` is `true`, and for `cargo loco db truncate`. Override to keep some tables, e.g. `db::truncate::<User>(&ctx.db).await?`. |
| `seed` | `#[cfg(loco_db)] async fn seed(_ctx: &AppContext, path: &Path) -> Result<()>` | Seeds nothing (logs that it is not overridden). Override to load the files in `path` (`db/seeds`) model by model: `db::seed::<User>(&ctx.db, &path.join("users.yaml")).await?`. Backs `cargo loco db seed`, and the seeding of `db reset` and of a new database in `db prepare`. It does not run at boot. |
| `dump` | `#[cfg(loco_db)] async fn dump(_ctx: &AppContext, _base: &Path) -> Result<()>` | Returns an error: there is no default dump. The counterpart to `seed`, backing `cargo loco db seed --dump`; override it to write models to YAML files under `base`: `db::dump::<User>(&ctx.db, &base.join("users.yaml")).await?`. |
| `on_shutdown` | `async fn on_shutdown(_ctx: &AppContext)` | No-op. |

`migrations`, `schema`, `truncate`, `seed` and `dump` only exist on the trait when a database feature (`sqlite` or `postgres`) is on; Loco's `build.rs` then sets the `loco_db` cfg shown above.

## Override points

The methods below are the least-documented parts of `Hooks`. Each entry states exactly what overriding changes.

### `authentication` — name the user model

```rust no-syntax-check="signature listing — no body, by design"
fn authentication() -> loco_rs::auth::Authentication
```

Used by `RequireAuthentication`; only with the `auth` feature. Return `Authentication::by::<User>()`, so signed in means that the user loads, and a deleted user or ended session is signed out. The default takes the id in the session as it is. `generate authentication` adds this method.

### `middleware` — edit the middleware stack

```rust no-syntax-check="signature listing — no body, by design"
fn middleware(stack: &mut MiddlewareStack)
```

Rails' `config.middleware`. The stack arrives holding the built-in layers, outermost first, configured from `config/<env>.yaml`:

```rust
use loco_rs::controller::middleware::{powered_by::PoweredBy, MiddlewareStack};

fn middleware(stack: &mut MiddlewareStack) {
    stack.remove::<PoweredBy>();
}
```

A type that is not in the stack fails boot. `cargo loco middleware` prints the result. See the [middleware catalog](/docs/reference/middleware#editing-the-stack-hooksmiddleware).

### `init_logger` — own your tracing stack

```rust no-syntax-check="signature listing, no body by design"
fn init_logger(_ctx: &AppContext) -> Result<bool>
```

Runs once in each `cargo loco` command that builds the app, after `after_context` and before the command does its work. Under `--json` Loco skips it and logs to stderr itself. Returning `Ok(true)` tells Loco **not** to initialize its own logger — the app is then responsible for setting up a complete tracing/logging stack itself. Returning `Ok(false)` (the default) leaves Loco's built-in logger in place.

### `load_config` — replace the config loader

```rust no-syntax-check="signature listing — no body, by design"
async fn load_config(env: &Environment) -> Result<Config>
```

Runs at the start of a command to produce the `Config` passed into `boot`. The default is `env.load()` (the standard `config/{env}.yaml` file resolution). Override to load configuration from a different source (e.g. a remote config service) while still returning a `Config`.

### `after_context` — post-process `AppContext`

```rust no-syntax-check="signature listing — no body, by design"
async fn after_context(ctx: AppContext) -> Result<AppContext>
```

Runs after `AppContext` has been fully constructed (db, cache, storage, mailer, queue provider all present) but before routes are built. Takes `ctx` by value and must return a (possibly modified) `AppContext` — the only hook that lets you replace fields on the context itself.

You can't write `AppContext { storage, ..ctx }` in your app. Use `ctx.into_builder()`, which carries every component over and lets you override the ones you want:

```rust
use loco_rs::storage::{drivers, Storage};

async fn after_context(ctx: AppContext) -> Result<AppContext> {
    Ok(ctx
        .into_builder()
        .storage(Storage::single(drivers::local::new()).into())
        .build())
}
```

Adding to `shared_store` needs no rebuild at all — it's interior-mutable, so `ctx.shared_store.insert(my_service);` then `Ok(ctx)` is enough.

### `before_run` — pre-run resource loading

```rust no-syntax-check="signature listing — no body, by design"
async fn before_run(_app_context: &AppContext) -> Result<()>
```

Runs before the app starts, in every [start mode](/docs/explanation/architecture#startmode-what-actually-runs-in-this-process): the server and a worker alone. Commands such as `cargo loco task` do not run it. Use it to load or warm resources that don't belong on `AppContext` itself.

### `serve` — the HTTP serve loop

```rust no-syntax-check="signature listing — no body, by design"
async fn serve(app: AxumRouter, ctx: &AppContext, serve_params: &ServeParams) -> Result<()>
```

Runs when the app is started in server mode. The default binds a `TcpListener`, limits how long it waits for a client and for the shutdown, calls `on_shutdown` at the shutdown signal, and gives every request its `ConnectInfo<SocketAddr>`, which `remote_ip` and client-address extraction need. Override only to change the transport (e.g. your own TLS termination). `axum::serve` in an override has none of these limits: it waits for ever for a half-sent request, also at shutdown. It also needs `app.into_make_service_with_connect_info::<SocketAddr>()` for the client address.

### `app_version` — composite version string

```rust no-syntax-check="signature listing — no body, by design"
fn app_version() -> String
```

What `cargo loco version` and `cargo loco --version` print. Default is the literal `"dev"`; override to compose a real version string, e.g. from `CARGO_PKG_VERSION` plus a git SHA.

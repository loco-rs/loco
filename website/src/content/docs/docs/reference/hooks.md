---
title: Hooks trait
description: "The complete Hooks trait surface: every required and provided method, its signature, and when it runs."
sidebar:
  order: 7
---

`Hooks` (`#[async_trait]`, `Send + 'static`, `src/app.rs:584-771`) is the single trait every Loco application implements — typically on a `struct App` in `src/app.rs` — to wire routing, workers, tasks, migrations, database seed/truncate, and lifecycle callbacks. `loco new` writes an `impl Hooks for App` for you; this page is the exhaustive reference for what that `impl` can and must contain.

## Required methods

No default implementation. The trait will not compile without these.

| Method | Signature | Purpose |
|---|---|---|
| `app_name` | `fn app_name() -> &'static str` (`:598`) | Returns the app's crate name (conventionally `env!("CARGO_CRATE_NAME")`). |
| `routes` | `fn routes(routes: &mut RouteSet)` | Draws the application's routes. Starters call `routes::draw(routes)`, which lives in `src/routes.rs`. See [Add a controller](/docs/how-to/add-controller). |
| `migrations` | `#[cfg(loco_db)] fn migrations() -> loco_rs::orm::migrate::Migrations` (`:720`) | The app's migrations, in order. Conventionally `crate::migrations::all()`, the list built with `loco_rs::orm::migrations!` in `src/migrations/mod.rs`. Required whenever a database feature is on, so a missing list is a compile error rather than a database that silently never migrates. |

## Provided methods

Have a default implementation; override to change behavior.

| Method | Signature | Default behavior |
|---|---|---|
| `app_version` | `fn app_version() -> String` (`:587`) | Returns `"dev".to_string()`. |
| `boot` | `async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult>` (`:609`) | Calls `create_app::<Self>(mode, environment, config)`, which builds the context, converges the database (migrate, truncate, seed as configured) and the queue, then runs the app. Override only to boot differently. |
| `serve` | `async fn serve(app: AxumRouter, ctx: &AppContext, serve_params: &ServeParams) -> Result<()>` (`:627`) | Binds a `tokio::net::TcpListener` on `serve_params.binding:serve_params.port` and runs `axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())` with graceful shutdown; on shutdown, calls `Self::on_shutdown(&ctx)`. |
| `init_logger` | `fn init_logger(_ctx: &AppContext) -> Result<bool>` (`:647`) | Returns `Ok(false)`, meaning Loco initializes its own tracing/logging stack. |
| `load_config` | `async fn load_config(env: &Environment) -> Result<Config>` (`:655`) | Returns `env.load()` — the standard `config/{env}.yaml` (+ `.local.yaml` overlay) loading path. |
| `before_routes` | `async fn before_routes(_ctx: &AppContext) -> Result<AxumRouter<AppContext>>` (`:665`) | Returns `Ok(AxumRouter::new())` — an empty router. |
| `after_routes` | `async fn after_routes(router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter>` (`:675`) | Returns `Ok(router)` unchanged. |
| `initializers` | `async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>>` (`:682`) | Returns `Ok(vec![])` — no initializers. |
| `middlewares` | `fn middlewares(ctx: &AppContext) -> Vec<Box<dyn MiddlewareLayer>>` (`:688`) | Returns `middleware::default_middleware_stack(ctx)`. |
| `before_run` | `async fn before_run(_app_context: &AppContext) -> Result<()>` (`:695`) | Returns `Ok(())` — no-op. |
| `after_context` | `async fn after_context(ctx: AppContext) -> Result<AppContext>` (`:703`) | Returns `Ok(ctx)` unchanged. |
| `connect_workers` | `async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()>` (`:709`) | Registers no workers. Override to register background-job workers against the provided `Queue`. |
| `tasks` | `fn tasks(_tasks: &mut Tasks)` | Registers no tasks. Override to add `cargo loco task` entries. |
| `jobs` | `fn jobs(_jobs: &mut Jobs)` | Registers no jobs. List every `Job` type here so a worker can run what `perform_later` queued. |
| `truncate` | `#[cfg(loco_db)] async fn truncate(ctx: &AppContext) -> Result<()>` (`:730`) | Empties every table except `schema_migrations` (`DatabaseTasks::truncate_all`). Invoked when `config.database.dangerously_truncate` is `true` and by the test helpers. Override to keep some tables, e.g. `db::truncate::<User>(&ctx.db).await?`. |
| `seed` | `#[cfg(loco_db)] async fn seed(_ctx: &AppContext, path: &Path) -> Result<()>` (`:748`) | Seeds nothing (logs that it is not overridden). Override to load fixtures model by model: `db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?`. Backs `cargo loco db seed` and `database.seed` at boot. |
| `dump` | `#[cfg(loco_db)] async fn dump(_ctx: &AppContext, _base: &Path) -> Result<()>` (`:761`) | Returns an error: there is no default dump. The counterpart to `seed`, backing `cargo loco db seed --dump`; override it to write the models you want dumped to YAML fixtures under `base`. |
| `on_shutdown` | `async fn on_shutdown(_ctx: &AppContext)` (`:770`) | No-op. |

`migrations`, `truncate`, `seed` and `dump` only exist on the trait when a database feature (`sqlite` or `postgres`) is on; Loco's `build.rs` then sets the `loco_db` cfg shown above.

## Override points

The methods below are the least-documented parts of `Hooks`. Each entry states exactly what overriding changes.

### `authentication` — name the user model

```rust no-syntax-check="signature listing — no body, by design"
fn authentication() -> loco_rs::auth::Authentication
```

Used by `RequireAuthentication`; only with the `auth` feature. Return `Authentication::by::<User>()`, so signed in means that the user loads, and a deleted user or ended session is signed out. The default takes the id in the session as it is. `generate authentication` adds this method.

### `init_logger` — own your tracing stack

```rust no-syntax-check="signature listing, no body by design"
fn init_logger(_ctx: &AppContext) -> Result<bool>
```

Runs once during boot, before the rest of the app context is wired up. Returning `Ok(true)` tells Loco **not** to initialize its own logger — the app is then responsible for setting up a complete tracing/logging stack itself. Returning `Ok(false)` (the default) leaves Loco's built-in logger in place.

### `load_config` — replace the config loader

```rust no-syntax-check="signature listing — no body, by design"
async fn load_config(env: &Environment) -> Result<Config>
```

Runs during boot to produce the `Config` passed into `boot`. The default is `env.load()` (the standard `config/{env}.yaml` file resolution). Override to load configuration from a different source (e.g. a remote config service) while still returning a `Config`.

### `after_context` — post-process `AppContext`

```rust no-syntax-check="signature listing — no body, by design"
async fn after_context(ctx: AppContext) -> Result<AppContext>
```

Runs after `AppContext` has been fully constructed (db, cache, storage, mailer, queue provider all present) but before routes are built. Takes `ctx` by value and must return a (possibly modified) `AppContext` — the only hook that lets you replace fields on the context itself.

`AppContext` is `#[non_exhaustive]`, so you can't write `AppContext { storage, ..ctx }` in your app. Use `ctx.into_builder()`, which carries every component over and lets you override the ones you want:

```rust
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

Runs before the app starts serving/running (applies to the server and to other run modes such as tasks/jobs, not only HTTP serve). Use it to load or warm resources that don't belong on `AppContext` itself.

### `serve` — the HTTP serve loop

```rust no-syntax-check="signature listing — no body, by design"
async fn serve(app: AxumRouter, ctx: &AppContext, serve_params: &ServeParams) -> Result<()>
```

Runs when the app is started in server mode. The default binds a `TcpListener` and calls `axum::serve` with `app.into_make_service_with_connect_info::<SocketAddr>()` — the `connect_info` layer is required for `remote_ip`/client-address extraction in controllers — wrapped in graceful shutdown that calls `on_shutdown`. Override only to change the transport/serve mechanics (e.g. custom TLS termination); overriding without preserving `into_make_service_with_connect_info` will break connect-info extraction.

### `app_version` — composite version string

```rust no-syntax-check="signature listing — no body, by design"
fn app_version() -> String
```

Called wherever Loco reports its version (e.g. `cargo loco version`, `/_ping`/`/_health` style diagnostics). Default is the literal `"dev"`; override to compose a real version string, e.g. from `CARGO_PKG_VERSION` plus a git SHA.

## `boot` signature note

`boot`'s second parameter is `environment: &Environment` — a reference to the `Environment` enum, **not** `&str`:

```rust no-syntax-check="signature listing — no body, by design"
async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult>
```

Some older docs and snippets in circulation show `environment: &str`; that signature is stale. The trait itself (`src/app.rs:609`) uses `&Environment`.

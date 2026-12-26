---
title: Connect a second database
description: Attach an extra database connection, or several, using the built-in multi_db initializer.
sidebar:
  order: 5
---

**Goal:** query a second (or third+) database from a controller, alongside the app's primary `ctx.db` connection — for example, a read replica, a legacy database, or per-tenant databases.

Loco ships a ready-made [initializer](/docs/how-to/add-middleware) for this: `MultiDbInitializer`, a named map of connections. It lives under `loco_rs::initializers::multi_db` and needs a database feature (`sqlite` or `postgres`). Each config entry accepts the same keys as the primary `database:` block — see [Configuration § database](/docs/reference/configuration) for the full list (`uri`, `enable_logging`, `min_connections`, `max_connections`, `connect_timeout`, `idle_timeout`, `acquire_timeout`, `auto_migrate`, `dangerously_truncate`, `dangerously_recreate`, `run_on_start`).

## Configure each named database

Add one or more entries under a `multi_db` map, nested under the top-level `initializers` key in your environment config. A single extra connection is just a one-entry map:

```yaml
initializers:
  multi_db:
    secondary_db:
      uri: postgres://loco:loco@localhost:5432/loco_app
      enable_logging: false
      connect_timeout: 5000
      idle_timeout: 300000
      min_connections: 1
      max_connections: 1
      auto_migrate: false
      dangerously_truncate: false
      dangerously_recreate: false
```

Add more entries to open more connections:

```yaml
initializers:
  multi_db:
    secondary_db:
      uri: postgres://loco:loco@localhost:5432/loco_app
      enable_logging: false
      connect_timeout: 5000
      idle_timeout: 300000
      min_connections: 1
      max_connections: 1
      auto_migrate: false
      dangerously_truncate: false
      dangerously_recreate: false
    third_db:
      uri: postgres://loco:loco@localhost:5432/loco_app_reporting
      enable_logging: false
      connect_timeout: 5000
      idle_timeout: 300000
      min_connections: 1
      max_connections: 1
      auto_migrate: false
      dangerously_truncate: false
      dangerously_recreate: false
```

## Register the initializer

```rust
use loco_rs::app::{AppContext, Initializer};

async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
    let initializers: Vec<Box<dyn Initializer>> = vec![
        Box::new(loco_rs::initializers::multi_db::MultiDbInitializer),
    ];

    Ok(initializers)
}
```

## Look connections up by name

`MultiDbInitializer` layers a `loco_rs::db::MultiDb` (a thin `HashMap<String, Db>` wrapper; `Db` is loco-orm's connection pool, the same type as `ctx.db`) as an axum `Extension`:

```rust
use axum::Extension;
use loco_rs::{db::MultiDb, prelude::*};

use crate::{views::reports::ReportView, models::report::Report};

pub async fn list(Extension(multi_db): Extension<MultiDb>) -> Result<Response> {
    let third_db = multi_db.get("third_db")?;
    let reports = Report::query().all().on(third_db).await?;
    format::json(reports.iter().map(ReportView::new).collect::<Vec<_>>())
}
```

A query or write names no database by default (see [how a query finds its database](/docs/explanation/finding-the-database)); `.on(..)` before the `.await` runs it on whichever `&Db` you hand it, so the same model works against any of your connections.

`multi_db.get(name)` returns an error if that key isn't configured — no silent `None`/panic.

In a test each named database is rolled back when the test ends, like `ctx.db`. See [what the test's transaction covers](/docs/how-to/model-tests#5-what-the-tests-transaction-covers).

## Reads from a replica, shards and migrations

A `Db` is one database, and a query names it with `.on(&db)` when it is not the app's own (see [How a query finds its database](/docs/explanation/finding-the-database)), so "which database" is always visible at the call site. The loco-orm guide (`loco-orm/docs/guide/basics.md` §14) covers what builds on that:

- **Read replicas.** `ConnectOptions::replica_url(..)` adds a replica pool to a `Db`; `db.replica()` is an executor that reads from it and does not compile for writes or row locks. Choose per call whether a read may be stale: `Post::count().on(&db.replica())` against `Post::count().on(&db)`. The `multi_db` initializer above opens plain `Db` values from config and has no replica key, so a `Db` with a replica is one you connect yourself.
- **The replica for every read request.** With `database.replica_uri` set, `SelectDatabase` runs each `GET` and `HEAD` request on the replica, where writes are refused, and every other request on the primary, as Rails' `DatabaseSelector` middleware does. For the time you give, the browser that wrote reads from the primary. It decides for the queries that name no database:

  ```rust
  async fn after_routes(router: AxumRouter, ctx: &AppContext) -> Result<AxumRouter> {
      Ok(loco_rs::db::SelectDatabase::new(Duration::from_secs(2)).around(router, ctx))
  }
  ```

  `.reading_when(|request| ..)` decides otherwise which requests only read.
- **Sharding.** A shard is a `Db`: pick it with an ordinary value, such as `shards[tenant.shard]`.
- **Migrations for a second database.** A `Db` never migrates on its own; apply a separate `migrations!` list with `Migrator::new(&analytics, analytics_migrations).up()`.
- **Joins across databases.** A relation lives in one database. Load one side, then filter the other with `in_list(ids)`.

## Result

`ctx.db` remains your app's primary connection (used for auto-migration, boot-time checks, etc.); the extra connection(s) arrive purely through the `MultiDb` axum `Extension` and only in handlers that ask for them.

## Migrating from `extra_db`

`ExtraDbInitializer` has been removed in favor of `MultiDbInitializer`. To migrate:

- Config: former `initializers.extra_db: { ... }` becomes `initializers.multi_db: { <name>: { ... } }` — pick a name for your connection and nest the same keys under it.
- Registration: swap `Box::new(loco_rs::initializers::extra_db::ExtraDbInitializer)` for `Box::new(loco_rs::initializers::multi_db::MultiDbInitializer)`.
- Handlers: change `Extension(db): Extension<Db>` to `Extension(multi_db): Extension<MultiDb>`, then look up the connection with `let db = multi_db.get("<name>")?;`.

## Next

- [Configuration reference](/docs/reference/configuration) for every key a `database:`-shaped block accepts.
- [Add middleware](/docs/how-to/add-middleware) for how the `initializers`/middleware hooks work.

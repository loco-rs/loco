---
title: Add a database to an existing app
description: "Turn an app generated with --db none into a database app: enable with-db, add the migrations and models modules, and wire Hooks and config."
sidebar:
  order: 6
---

**Goal:** add a database to an app you generated **without** one.

Choosing no database at `loco new` is not a small switch — it turns off the `with-db` feature, which removes `AppContext::db` (and loco-orm with it), the `src/migrations/` and `src/models/` modules, and the required `Hooks::migrations` method. No generator reverses it, so this page is the procedure. Budget half an hour.

:::note
If you are *starting* a new app, pick a database at the prompt instead. It is much cheaper than this page.
:::

## 1. Turn the feature back on

A `--db none` app pins `loco-rs` with default features off:

```toml
# Cargo.toml — before
[workspace.dependencies]
loco-rs = { version = "1.1", default-features = false }

[dependencies]
loco-rs = { workspace = true, features = ["cli", "generators", "compression", "cache_inmem", "macros"] }
```

Add `with-db` and a driver feature to that list (`db-sqlite`, or `db-postgres` — a Postgres app currently needs `db-sqlite` as well, because loco-orm does not yet build without it). Dropping `default-features = false` also works, since `with-db` and both drivers are default features. Then add the dependency a db app ships with:

```toml
# Cargo.toml — after
[dependencies]
loco-rs = { workspace = true, features = ["cli", "generators", "compression", "cache_inmem", "macros", "with-db", "db-sqlite"] }
chrono = { version = "0.4", features = ["serde"] }
```

There is no separate ORM crate to add: loco-orm comes with `with-db` and is reached as `loco_rs::orm` (models use `#[model(crate = loco_rs::orm)]`). Add `ts-rs = { version = "12", features = ["chrono-impl", "serde-compat"] }` as well if you want the typed view bindings — see [Build a typed React SPA](/docs/how-to/build-a-spa).

## 2. Add the `migrations` module

Migrations live in the app crate, in `src/migrations/`, one file per schema change. The module's `mod.rs` lists them in order:

```rust
// src/migrations/mod.rs
//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    // inject-above (do not remove this comment)
);
```

`migrations!` declares one module per listed name and builds `pub fn all() -> Migrations`.

:::caution
Keep the `// inject-above (do not remove this comment)` line exactly as written. `cargo loco generate model` and `generate migration` register each new migration by injecting above it. Without the anchor the generator fails — loudly, which is the point: before Loco 1.1 it reported success and silently left the migration unregistered.
:::

## 3. Add the `models` module

Create an empty `src/models/mod.rs`. `cargo loco generate model` adds a `pub mod <name>;` line to it for each model, next to the `src/models/<name>.rs` file that holds the `#[model]` struct. There is no generated entity layer: the struct *is* the model, and you edit it by hand when the schema changes.

Then declare both modules in `src/lib.rs`:

```rust
pub mod migrations;
pub mod models;
pub mod dtos;   // only if you added ts-rs in step 1
```

## 4. Wire `Hooks`

`with-db` makes **one more `Hooks` method required** — it has no default body, so `impl Hooks for App` will not compile until it exists. In `src/app.rs`:

```rust
fn migrations() -> loco_rs::orm::migrate::Migrations {
    crate::migrations::all()
}
```

`boot` (`create_app::<Self>(..)`) and the binary (`cli::main::<App>()`) stay exactly as they are — no extra type parameter.

`with-db` also adds `truncate` and `seed` hooks. Both have defaults (`truncate` empties every table except `schema_migrations`; `seed` loads nothing), so you only override them when you need to (see [Seed data](/docs/how-to/seed-data)).

And `tests/mod.rs` gains its models module once you have model tests:

```rust
mod models;
```

## 5. Configure the connection

Add a `database:` block to **every** environment config — `config/development.yaml`, `config/test.yaml`, and `config/production.yaml`. Production takes no defaults, so it must read from the environment:

```yaml
# config/development.yaml
database:
  uri: <%= get_env(name="DATABASE_URL", default="sqlite://myapp_development.sqlite?mode=rwc") %>
  enable_logging: false
  connect_timeout: 500
  idle_timeout: 500
  min_connections: 1
  max_connections: 1
  auto_migrate: true
  dangerously_truncate: false
  dangerously_recreate: false
```

```yaml
# config/production.yaml
database:
  uri: <%= get_env(name="DATABASE_URL") %>
  auto_migrate: false
  dangerously_truncate: false
  dangerously_recreate: false
```

Use `sqlite://…?mode=rwc` for SQLite or `postgres://user:pass@host:5432/dbname` for Postgres. Never set `dangerously_truncate` or `dangerously_recreate` outside development and test.

## 6. Verify

```sh
cargo build                       # the Hooks wiring compiles
cargo loco db create              # create the database if it does not exist yet
cargo loco db status              # the connection works
cargo loco generate model post title:string! content:text
cargo loco db migrate
cargo loco start
```

If `generate model` reports that it cannot inject into `src/migrations/mod.rs`, the anchor comment from step 2 is missing or was reformatted.

## Next

- [Add a model](/docs/how-to/add-model) — the field syntax and the normal workflow from here on
- [Query data](/docs/how-to/query-data)
- [Multi-database](/docs/how-to/multi-database) — if you need more than one connection

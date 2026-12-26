---
title: Add a database to an existing app
description: "Turn an app generated with --db none into a database app: turn on a database feature, add the migrations and models modules, and wire Hooks and config."
sidebar:
  order: 6
---

**Goal:** add a database to an app you generated **without** one.

Choosing no database at `loco new` is not a small switch — it leaves out the database features (`sqlite` and `postgres`), which removes `AppContext::db` (and loco-orm with it), the `src/migrations/` and `src/models/` modules, and the `Hooks::migrations` method. No generator reverses it, so this page is the procedure. Budget half an hour.

:::note
If you are *starting* a new app, pick a database at the prompt instead. It is much cheaper than this page.
:::

## 1. Turn a database feature on

A `--db none` app pins `loco-rs` with default features off:

```toml
# Cargo.toml — before
[workspace.dependencies]
loco-rs = { version = "2.0", default-features = false }

[dependencies]
loco-rs = { workspace = true, features = ["cli"] }
```

Add `sqlite` or `postgres` to that list (or both). Then add the dependency a db app ships with:

```toml
# Cargo.toml — after
[dependencies]
loco-rs = { workspace = true, features = ["cli", "sqlite"] }
chrono = { version = "0.4", features = ["serde"] }
```

There is no separate ORM crate to add: loco-orm comes with the database feature and is reached as `loco_rs::orm` (models use `#[model(crate = loco_rs::orm)]`). Add `ts-rs = { version = "12", features = ["chrono-impl", "serde-compat"] }` as well if you want the typed view bindings — see [Build a typed React SPA](/docs/how-to/build-a-spa).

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
`cargo loco generate model` and `generate migration` add each new migration to this list, above the `// inject-above` comment, or at the end when there is no such comment. If they cannot find a `migrations!(..)` list here, they say so and write nothing.
:::

## 3. Add the `models` module

Create an empty `src/models/mod.rs`. `cargo loco generate model` adds a `pub mod <name>;` line to it for each model, next to the `src/models/<name>.rs` file that holds the `#[model]` struct. There is no generated entity layer: the struct *is* the model, and you edit it by hand when the schema changes.

Then declare both modules in `src/lib.rs`:

```rust no-syntax-check="declares the files of the steps before"
pub mod migrations;
pub mod models;
pub mod views;
```

## 4. Wire `Hooks`

The database feature adds the `Hooks::migrations` method. Its default is an empty list, so tell Loco about yours in `src/app.rs`:

```rust
fn migrations() -> loco_rs::orm::migrate::Migrations {
    crate::migrations::all()
}
```

`boot` (`create_app::<Self>(..)`) and the binary (`app::main()`) stay exactly as they are — no extra type parameter.

The feature also adds `truncate` and `seed` hooks. Both have defaults too (`truncate` empties every table except `schema_migrations` and `ar_internal_metadata`; `seed` loads nothing), so you only override them when you need to (see [Seed data](/docs/how-to/seed-data)).

`generate model` lists each model in `Hooks::models`, and adds that method if your app has none. It also writes a model test, and declares its module in `tests/mod.rs`:

```rust no-syntax-check="declares the files of the steps before"
mod models;
```

## 5. Configure the connection

Add a `database:` block to **every** environment config — `config/development.yaml`, `config/test.yaml`, and `config/production.yaml`. Production takes no defaults, so it must read from the environment:

```yaml
# config/development.yaml
database:
  uri: <%= get_env(name="DATABASE_URL", default="sqlite://myapp_development.sqlite?mode=rwc") %>
  enable_logging: false
  connect_timeout: 5000
  idle_timeout: 300000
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
  enable_logging: false
  connect_timeout: 5000
  idle_timeout: 300000
  min_connections: 1
  max_connections: 10
  auto_migrate: false
  dangerously_truncate: false
  dangerously_recreate: false
```

`uri`, `enable_logging`, the two timeouts and the two connection limits are required. Use `sqlite://…?mode=rwc` for SQLite or `postgres://user:pass@host:5432/dbname` for Postgres. Never set `dangerously_truncate` or `dangerously_recreate` outside development and test.

## 6. Verify

```sh
cargo build                       # the Hooks wiring compiles
cargo loco db create              # create the database if it does not exist yet
cargo loco db status              # the connection works
cargo loco generate model post title:string! content:text
cargo loco db migrate
cargo loco start
```

If `generate model` reports that it cannot add to `src/migrations/mod.rs`, the `migrations!(..)` list from step 2 is missing or does not parse. Nothing was written; fix the file and run it again.

## Next

- [Add a model](/docs/how-to/add-model) — the field syntax and the normal workflow from here on
- [Query data](/docs/how-to/query-data)
- [Multi-database](/docs/how-to/multi-database) — if you need more than one connection

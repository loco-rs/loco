---
title: Seed data
description: "Load seed data into a fresh database, wire it into Hooks::seed, and dump/import table contents with cargo loco db seed."
sidebar:
  order: 4
---

**Goal:** populate a freshly-migrated database with known rows from YAML seed files — for local development and reproducing an environment's data elsewhere.

This assumes a working model (see [Add a model](/docs/how-to/add-model)).

## 1. Write a seed file

Seeds live under `db/seeds/`, one YAML file per table, containing a plain list of records:

```
db/
  seeds/
    users.yaml
```

```yaml
# db/seeds/users.yaml — everyone's password is `12341234`
---
- id: 1
  email: user1@example.com
  password_digest: "$2a$12$RGQsSZglckodZ4k.uc7CguGOX3WM.kPnpismgof/tda23tZE.lPke"
  created_at: "2023-11-12T12:34:56.789Z"
  updated_at: "2023-11-12T12:34:56.789Z"
```

Include every `NOT NULL` column your migration defined; nullable columns can be omitted.

The model needs `Deserialize`, which the starter's `User` has:

```rust
// src/models/user.rs
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[has_secure_password]
pub struct User {
    pub id: Id<User>,
    pub email: String,
}
```

## 2. Wire the file into `Hooks::seed`

Add a call to `db::seed::<Model>` in your app's `Hooks::seed` implementation, one line per seed file:

```rust
use std::path::Path;
use loco_rs::{app::AppContext, db, Result};

use crate::models::user::User;

// in `impl Hooks for App`
async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
    db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?;
    Ok(())
}
```

`db::seed` reads the YAML through the model's own `Deserialize` into a `Vec<Model>`, inserts the rows whole (keys and timestamps as written) with one bulk insert, which runs no callbacks, and on PostgreSQL moves the key sequence past the largest seeded ID afterward so subsequently-created rows don't collide.

## 3. Run the seed command

```sh
$ cargo loco db seed
```

By default this reads from `db/seeds` and inserts into whatever environment you're targeting (`-e`/`--environment`, default `development`). Common flags:

```sh
# drop everything and run every migration again before seeding — useful for a repeatable dev/test reset
$ cargo loco db seed --reset

# seed from a different folder (e.g. environment-specific seeds)
$ cargo loco db seed --from db/seeds/staging

# target a specific environment
$ cargo loco db seed -e test
```

A second run without `--reset` fails, because the rows are already there. `cargo loco db reset` loads the seeds itself, so don't run `db seed` after it. `cargo loco db prepare` loads `db/seeds` too, when the database had no tables before.

To write a seed that can run any number of times, look for the row first, in place of `db::seed`:

```rust
// in `impl Hooks for App`
async fn seed(_ctx: &AppContext, _base: &Path) -> Result<()> {
    for name in ["News", "Guides"] {
        if Category::find_by(Category::name.eq(name)).await?.is_none() {
            Category::new().set(Category::name, name).create().await?;
        }
    }
    Ok(())
}
```

The seeds of a new app are two users with a password anyone can read in the repository, so its `seed` hook logs a warning and loads nothing in production. To seed data production needs, load it before that check, from a file of its own.

## 4. Dump existing data back to seed files

The same command can go the other direction: export live table contents to YAML files, e.g. to capture a snapshot of production-like data for local use.

```sh
# dump to --from's folder (default: db/seeds)
$ cargo loco db seed --dump
```

`--dump` dumps instead of seeding. There is no default dump: override `Hooks::dump` to write the models you want, one line per file:

```rust
use std::path::Path;
use loco_rs::{app::AppContext, db, Result};

use crate::models::user::User;

// in `impl Hooks for App`
async fn dump(ctx: &AppContext, base: &Path) -> Result<()> {
    db::dump::<User>(&ctx.db, &base.join("users.yaml")).await?;
    Ok(())
}
```

`db::dump` writes every row in the order of its key, soft-deleted ones and those a default scope hides included, and `db::seed` loads the file back unchanged. The model needs `Deserialize`, as for `db::seed`, and no `Serialize`.

The file holds what the table holds: password digests and API keys are in it, so treat it like a copy of the table. An encrypted column is written as its ciphertext, and loads only where the same encryption keys are configured.

The dump stops with an error that names the column when the file would lack something: a column of the table that the model does not declare, or a field with `#[serde(skip)]`. A column in `ignored_columns` is left out. The old file stays until the new one is complete.

## 5. Tests use their own fixtures

Tests don't read `db/seeds`. `boot_test` loads `tests/fixtures/*.yml`, keyed by label: see [DB model tests](/docs/how-to/model-tests).

## Result

`cargo loco db seed` (optionally with `--reset`) leaves your database populated with the exact rows in `db/seeds/*.yaml`, and, once your app overrides `Hooks::dump`, `cargo loco db seed --dump` writes those files again from a live database whenever your schema or sample data changes.

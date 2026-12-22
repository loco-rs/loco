---
title: Write DB model tests
description: Boot the app with boot_test, read fixtures by label, and let each test's transaction roll back.
sidebar:
  order: 51
---

Goal: exercise your models against a real database, with fixtures loaded and nothing left behind.

As in Rails, `boot_test::<App>()` runs each test inside a transaction that is rolled back when the test ends. Tests run in parallel and need no cleanup. For HTTP tests see [request tests](/docs/how-to/request-tests).

## 1. Enable the feature

Apps made by `loco new` already have it:

```toml
[dev-dependencies]
loco-rs = { version = "*", features = ["testing"] }
```

## 2. Write fixtures

One YAML file per table under `tests/fixtures`, each row under a label:

```yaml
# tests/fixtures/users.yml
ann:
  email: ann@example.com
  password_digest: "$2b$04$IfYdFfWEb65Hy0j8V22lUO.rNPxoDWwbQvXCE1Lz7Ordib97iKxAC" # "password"
```

A row's id comes from its label, so another file refers to it by name (`user: ann`). They are loaded once per test binary. `src/fixtures` is something else: the development data behind [`cargo loco db seed`](/docs/how-to/seed-data).

## 3. Write the test

```rust
use demo::{app::App, models::user::User};
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn finds_a_user_by_email() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?; // Rails' users(:ann)

    let found = app.scope(User::find_by_email(&ann.email)).await?;

    assert_eq!(found.map(|user| user.id), Some(ann.id));
    Ok(())
}
```

A request, job or task finds its database by itself. A test calling model code does not, so wrap the call in `app.scope(..)`, or name the database on a query: `User::find(id).on(&app.ctx.db)`. `scope` takes a future; wrap several statements in `app.scope(async { .. })`.

## 4. Options

```rust
let app = boot_test::<App>()
    .fixture_path("tests/fixtures/billing") // Rails' fixture_paths
    .isolated()                             // real commits, a database of its own
    .await?;
```

- `isolated()` is Rails' `use_transactional_tests = false`: for `after_commit` work, or a test that reads from a second connection.
- `config(config)` boots with a configuration you built instead of `config/test.yaml`.
- On PostgreSQL all tests share the configured database, and each holds its row locks until it ends. A test that updates or destroys a row should create its own rather than change a fixture every other test reads, or it fails with a lock timeout.
- The same goes for unique values: two tests inserting `ann@example.com` wait on each other. Give each test its own values, or boot `isolated()`.

Outside `boot_test`, loco-orm's [fixtures](https://github.com/loco-rs/loco/blob/master/loco-orm/docs/guide/fixtures.md) can be built from strings and loaded into any transaction.

## Verify it

```sh
cargo test
```

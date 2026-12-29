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

One YAML file per table under `tests/fixtures`, each row under a label. `generate model` writes the first two rows.

```yaml
# tests/fixtures/users.yml
ann:
  email: ann@example.com
  password_digest: "$2b$04$IfYdFfWEb65Hy0j8V22lUO.rNPxoDWwbQvXCE1Lz7Ordib97iKxAC" # "password"
```

A row's id comes from its label, so another file refers to it by name (`user: ann`). They are loaded once per test binary. `db/seeds` is something else: the development data behind [`cargo loco db seed`](/docs/how-to/seed-data).

## 3. Write the test

```rust
use myapp::{app::App, models::user::User};
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn finds_a_user_by_email() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?; // Rails' users(:ann)

    let found = app.scope(User::find_by(User::email.eq(&ann.email))).await?;

    assert_eq!(found.map(|user| user.id), Some(ann.id));
    Ok(())
}
```

A request, job or task finds its database by itself. A test calling model code does not, so wrap the call in `app.scope(..)`. A single call goes in as it is, `app.scope(User::count()).await?`; wrap several statements in `app.scope(async { .. })`.

## 4. Options

```rust
let app = boot_test::<App>()
    .fixture_path("tests/billing_fixtures") // Rails' fixture_paths
    .isolated()                             // real commits, a database of its own
    .await?;
```

- `fixture_path` names a folder outside `tests/fixtures`. A file in a folder inside it, such as `tests/fixtures/billing/users.yml`, holds the rows of the table `billing_users`, as in Rails, and every test fails when there is no such table. Use one folder in all tests of a test binary: the fixtures of a second one replace the rows of the first in the shared test database.
- `isolated()` is Rails' `use_transactional_tests = false`: for a test that needs a real commit, a second connection or a transaction isolation level. Databases named in the `multi_db` initializer are then opened as configured, and what the test writes to them stays.
- `config(config)` boots with a configuration you built instead of `config/test.yaml`.
- On PostgreSQL all tests share the configured database, and each holds its row locks until it ends. A test that updates or destroys a row should create its own rather than change a fixture other tests change too, or it waits until they end.
- The same goes for unique values: two tests inserting `ann@example.com` wait on each other. Give each test its own values, or boot `isolated()`.

## 5. What the test's transaction covers

Everything the app does in a test runs on the test's connection, as in Rails: requests, jobs, mailers, tasks, tasks started with `loco_rs::spawn`, streams, `ctx.db` and its clones, replicas, and the databases of the `multi_db` initializer.

- A transaction the app opens, with `transaction(..)` or `ctx.db.begin()`, is a savepoint inside the test's. Commit, rollback and nesting work as usual, and `after_commit` and `after_rollback` run when the app's own transaction ends.
- A create, update or destroy that fails, for example on a unique index, undoes only itself. The test goes on. A failed raw statement does not have a savepoint: on PostgreSQL the test's transaction is aborted, as in Rails. Put it in a `transaction(..)` if the test expects it to fail.
- While one transaction is open, other tasks of the same test wait for it. A transaction that waits for such a task cannot end, so the task gets an error after 5 seconds.
- An isolation level is checked and then ignored, because the test's transaction has already begun.
- A task that is still running when the test ends gets an error from its next statement. It never writes to the shared database or to another test. Await its `JoinHandle` if the test needs its rows.
- Checking a connection out of the pool yourself (`db.acquire()`, `db.connection_pool()`) is refused with an error. Use `isolated()` for that.
- A database the app opens with `loco_rs::db::connect` is covered like the named ones. One it opens with `Db::connect` is not: call `.pinned()` on it in tests.

A test run that is killed cannot drop the databases its `isolated()` tests made. The next run that uses the database server or the temporary folder removes them. It leaves those of a run still in progress.

Outside `boot_test`, loco-orm's [fixtures](https://github.com/loco-rs/loco/blob/master/loco-orm/docs/guide/fixtures.md) can be built from strings and loaded into any transaction.

## Verify it

```sh
cargo test
```

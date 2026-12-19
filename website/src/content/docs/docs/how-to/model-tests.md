---
title: Write DB model tests
description: Boot a database-backed test app with boot_test, seed fixtures, and get automatic per-test DB cleanup via BootResultWrapper's Drop.
sidebar:
  order: 51
---

Goal: exercise your loco-orm models against a real database in a test, with fixture data loaded and the database cleaned up afterwards — with no manual teardown code.

This page covers the `with-db` half of the `testing` feature (`db.rs`): `boot_test`, `seed`, and the two DB-lifecycle strategies Loco supports. For HTTP-level tests, see [request tests](/docs/how-to/request-tests); for insta snapshots/redactions, see [Fixtures & snapshots](/docs/how-to/fixtures-snapshots).

## 1. Enable the features

```toml
[dev-dependencies]
loco-rs = { version = "*", features = ["testing"] }
serial_test = "*"
```

`with-db` (on by default) must also be enabled on your `loco-rs` dependency for `db.rs`'s helpers (`seed`, `boot_test_with_create_db`, `TestSupport`, ...) to be compiled in.

## 2. Pick a DB-lifecycle strategy

Loco supports two ways to run DB tests, and both are legitimate — pick based on whether your test suite shares one test database or spins up a throwaway one per test.

### A. Shared test DB + truncate-before-boot (what `loco new` generates)

Point `config/test.yaml`'s `database.uri` at one test database (SQLite file or Postgres DB) and set `dangerously_truncate: true`. Every `boot_test::<App>()` call then truncates the configured tables before the test body runs, so each test starts from a clean slate — as long as tests run one at a time:

```yaml
# config/test.yaml
database:
  uri: "sqlite://demo_test.sqlite?mode=rwc"
  dangerously_truncate: true
```

```rust
use demo::{app::App, models::users::User};
use loco_rs::testing::prelude::*;
use serial_test::serial;

#[tokio::test]
#[serial] // required: tests share one DB, so they must not interleave
async fn can_find_by_pid() {
    let boot = boot_test::<App>().await.expect("failed to boot test app");
    seed::<App>(&boot.app_context).await.expect("failed to seed");

    let existing = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db).await;
    assert!(existing.is_ok());
}
```

> ⚠️ `dangerously_truncate` clears data on every `boot_test` call — never point it at a database you care about (never production). Control exactly which tables get truncated via the `truncate` hook on your `Hooks` impl (`async fn truncate(ctx: &AppContext) -> Result<()> { db::truncate::<User>(&ctx.db).await?; Ok(()) }` — `db::truncate` returns the number of rows deleted, so it needs the `?` and the trailing `Ok(())`).

### B. Fresh, unique database per test (no `#[serial]` needed for DB isolation)

`boot_test_with_create_db::<App>()` creates a brand-new, uniquely-named database before booting, and returns a `BootResultWrapper` instead of a plain `BootResult`:

```rust
use demo::app::App;
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn can_register_in_isolated_db() {
    let boot = boot_test_with_create_db::<App>()
        .await
        .expect("failed to boot test app with a fresh db");

    // BootResultWrapper derefs to BootResult, so `boot.app_context` works as usual
    seed::<App>(&boot.app_context).await.expect("failed to seed");
    // ... exercise boot.app_context.db ...

} // <- `boot` drops here: the throwaway database is cleaned up automatically
```

How the unique DB is provisioned depends on the scheme of `config.database.uri` (dispatched in `init_test_db_creation`):

| URI scheme | Backing strategy |
|---|---|
| `postgres://` | Creates a new database named `_loco_test_{10-char-random}_{unix-timestamp}` on the same Postgres server. |
| `sqlite://` | Backs the DB with a `tree-fs` temporary file (`test.sqlite` in a fresh temp dir). |
| anything else | No-op passthrough (`Any`) — used as-is, no isolation. |

### `BootResultWrapper` auto-cleans on `Drop`

`BootResultWrapper` (only present with `with-db`) wraps a `BootResult` plus the `Box<dyn TestSupport>` that created the throwaway DB:

- It `Deref`s to `BootResult`, so `boot.app_context`, `boot.router`, etc. all work exactly like the plain `boot_test` return value.
- Its `Drop` implementation calls `test_db.cleanup_db()` — for Postgres this `DROP DATABASE`s the throwaway DB on a spawned blocking task; for SQLite it removes the temp directory. This runs automatically at the end of the test function's scope, with no explicit teardown call needed.

> **Caveat:** if the test process is killed mid-run (e.g. `Ctrl+C`), `Drop` never fires and the throwaway database/schema is left behind — you'll need to remove it manually (`DROP DATABASE _loco_test_...` for Postgres, or delete the leftover temp dir for SQLite).

## 3. Seed fixture data

`seed::<App>(&ctx)` loads fixtures from the hardcoded `src/fixtures` folder by delegating to your `Hooks::seed` implementation:

```rust
seed::<App>(&boot.app_context).await.expect("failed to seed");
```

This is the same fixture format used by `cargo loco db seed` — see the [`db seed` CLI reference](/docs/reference/cli#2-2-db-subcommands) for the on-disk layout and the `--from <DIR>` flag if you keep fixtures elsewhere.

## 4. Label fixtures for one test (loco-orm)

`seed` loads Loco's `src/fixtures` folder. For rows a single test needs, loco-orm has its own YAML fixtures keyed by *label*: a row's id comes from its label, so files refer to each other by name instead of by number. Build a set from YAML strings (or `include_str!` of a file), load it inside a transaction, and drop the transaction to roll everything back:

```rust
use loco_rs::orm::fixtures::Fixtures;

let fixtures = Fixtures::new()
    .table::<Tag>("rust:\n  name: rust\nweb:\n  name: web\n")?
    .table::<Post>("welcome:\n  title: Welcome\n  user_id: 1\n  tags: [rust, web]\n")?
    .habtm(Post::tags); // `tags: [..]` lists labels, one join row each

let tx = db.begin().await?;
fixtures.load().on(&tx).await?;
let welcome: Post = fixtures.get("welcome").on(&tx).await?;
assert_eq!(welcome.related(Post::tags).count().on(&tx).await?, 2);
drop(tx); // never committed: the rows are gone
```

`user_id: 1` stands for a `users` row the test created first. To avoid numbers, load a users fixture in the same set and mark the key with `refer`: `user: ann` then becomes the id of the `ann` row.

```rust
let fixtures = Fixtures::new()
    .table::<User>("ann:\n  pid: 11111111-1111-1111-1111-111111111111\n  api_key: lo-ann\n  email: ann@example.com\n  password: x\n  name: Ann\n")?
    .table::<Post>("welcome:\n  title: Welcome\n  user: ann\n")?
    .refer(Post::user);
```

Defaults, `$LABEL`, polymorphic references, join-table files, loading from a directory and one-transaction loads are in `loco-orm/docs/guide/fixtures.md`.

## 5. Generated model tests already do this for you

`cargo loco generate model <name> ...` (and `scaffold`) scaffold a starter test in `tests/models/<name>.rs`, marked `#[serial]`, that boots the app and runs `<Model>::count().on(&boot.app_context.db)` — a query over the table that fails if the migration never ran or the model and the schema disagree. Extend it with `seed::<App>()` and your own assertions as the model grows. See [Using generators](/docs/how-to/use-generators).

## Verify it

```sh
cargo test
```

For pattern A, run the whole suite (or at least the model tests) together so `#[serial]` can do its job — running a single test in isolation (`cargo test can_find_by_pid`) also works, but mixing serial and non-serial DB tests in the same binary without `#[serial]` on all of them will produce flaky failures from concurrent truncation.

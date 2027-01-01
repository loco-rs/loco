---
title: Diagnose your app with cargo loco doctor
description: Run `cargo loco doctor` to validate DB/queue connectivity, dependency versions, and initializer health, and see how the environment changes which checks run.
sidebar:
  order: 62
---

Goal: quickly check whether your app's environment (database, queue, tooling, dependency versions) is set up correctly, both locally and in CI.

## 1. Run it

```sh
cargo loco doctor
```

Each check prints one line with a status icon, and a description on the line(s) below when there's something actionable to say:

```
✅ DB connection: success
❌ migrations: not all applied
   <the migrations that are missing>
✅ sqlite queue: queue connection: success
```

- ✅ = `Ok`
- ❌ = `NotOk`
- ⚠️ = `NotConfigure` (the resource isn't configured — not necessarily an error)

If **any** check comes back `NotOk`, the process exits with a non-zero status — wire `cargo loco doctor` into CI to fail the build on a broken DB/queue connection or an outdated dependency. Outside production a newer Loco on crates.io fails it too, and so does no answer from crates.io.

Before the first `cargo loco db prepare`, the database, its tables and the queue's are missing. `doctor` then says so on one line, with that command, and leaves out the checks of what is in the database. So it does when the server takes no connection. Later on, a migration that is not applied names `cargo loco db migrate`. With `--json`, `hint` names `db prepare` when a check does.

## 2. What gets checked

`doctor` always runs:

| Check | Condition | What it does |
|---|---|---|
| Database | `sqlite` or `postgres` enabled | Connects and pings, using `config.database`, and reports column values that Loco 1.x wrote and 2.0 does not read. |
| Migrations | `sqlite` or `postgres` enabled | Names the migrations of the code that the database does not have. |
| Schema | `sqlite` or `postgres` enabled | Compares every model of `Hooks::models` with its table: a missing table or column, a nullable column behind a field that is not an `Option`, and on PostgreSQL a field whose type the column does not take, such as a `String` on an `interval`. `cargo loco db migrate` and a boot in development log the same. |
| Rights | `postgres` enabled, on a PostgreSQL database | Asks whether the database user may read the table or view of every model of `Hooks::models`, also through a role it is a member of. One it may not read fails the check; a table without `INSERT`, `UPDATE` or `DELETE` is a warning, and so is one that takes an `INSERT` while the sequence of its key may not be used. Each gives the `GRANT` to run |
| Queue | `workers.mode` is `BackgroundQueue` | Creates the queue provider and pings it; fails if the config has no `queue:` block. |
| Initializer checks | any registered `Initializer` implements `check()` | Runs each one, prefixing its message with `Initializer {name}: `. |
| Dotenv | always | Reports which `.env*` files fed config rendering, and whether they are safe. |
| Routes | always | Lists route conflicts (which would stop the boot) and suspicious routes. |
| Server | always | Builds the middleware and looks up `server.binding`, and names what would keep `start` from running, such as a `secure_headers.preset` that does not exist. |

...and, **only when the resolved environment is not `production`**, these:

| Check | What it does |
|---|---|
| Deps | Reads the nearest `Cargo.lock`, in the app's folder or above it, and flags any "blessed" dependency below its minimum version. A missing file is a failed check. |
| PublishedLocoVersion | Compares your `loco-rs` version against what's published on crates.io, with `cargo search`. A newer version is a failed check, and so is a search that does not work. |
| Spawn | With a database: scans `src/` for a bare `tokio::spawn` whose future reaches the ORM (it names `ctx`, `db`, `Current`, a transaction or a model). The spawned task loses the request's database scope, so it warns (⚠️) with each `file:line` and suggests `loco_rs::spawn`. A future that reaches the ORM only through a helper function is not found. |
| Unscoped | With a database: scans `src/`, `tests/` and `examples/` for ORM statements that have no database in scope: in a `std::thread::spawn`, or bare in a `#[tokio::main]` or `#[tokio::test]` function. |
| Linker | On x86-64 Linux with a Rust older than 1.90: warns that the default linker is slow. |

Blessed minimum versions: `tokio 1.33.0`, `validator 0.20.0`, `axum 0.8.1`. There is no external ORM CLI to check: migrations and the schema are handled by `cargo loco db` itself.

In `production` these are replaced by a single ProductionSafety check, which flags configuration that is fine on a laptop and harmful on a server (a development or short secret, a `server.hosts` that lets every request in by accident because it is empty, a loopback `server.binding`, `logger.pretty_backtrace`, and similar). It names each setting, and any of them makes `doctor` exit with an error. A protection that is turned off on purpose is a warning, not an error: `server.hosts` with `"*"`, and `forgery_protection` with `enable: false` in an app that signs in with a session cookie. `doctor` names them, and the app logs the same warning at each start.

## 3. Check a production environment

Deployed environments typically don't have a full Rust toolchain or `Cargo.lock` next to the binary, may not have network access to crates.io, and don't need a "you're behind on X" nag on every boot. Which set of checks runs follows from the environment `doctor` resolved — there is no separate filter:

```sh
cargo loco doctor --environment production
```

## 4. Inspect resolved configuration with `--config`

`--config` (short `-c`) bypasses checks entirely and instead dumps the fully-resolved `Config` (as YAML) plus the active environment name — useful when you're not sure which config file/environment actually got loaded:

```sh
cargo loco doctor --config
```

```
# ...your full resolved config, dumped as YAML...
Environment: development
```

This complements the [configuration reference](/docs/reference/configuration#loading--precedence) — if a setting doesn't look like what you expect, `doctor --config` shows you the config *after* file precedence, environment resolution, and Tera templating have all been applied, not just what's on disk. Secrets print as `[secret]`.

## 5. Find what was never registered

Rust has no autoloading, so a file no list names is never reached. `--wiring` reads `src/` and the lists of `src/app.rs`, and prints the line to add for each controller, job, task, mailer, initializer, model and migration it finds unlisted. Run it from the project root:

```sh
cargo loco doctor --wiring
```

```
❌ Wiring: model `models::post::Post` is not registered in Hooks::models
   add: models.register::<crate::models::post::Post>();
```

Some of these stop earlier. `perform_later` returns an error for a job that `Hooks::jobs` does not list, and a migration file that the `migrations!` list leaves out does not compile. A boot in development logs unlisted models as a warning.

It also warns when `src/routes.rs` has more than one `fn draw`, one for each `#[cfg(..)]` say: a build compiles one of them, and only the routes of that one are checked.

## 6. Add your own checks

If you ship a custom [`Initializer`](/docs/how-to/add-middleware), implement its `check` method and `doctor` will pick it up automatically — no extra wiring needed:

```rust
use loco_rs::{
    doctor::{Check, CheckStatus},
    prelude::*,
};

pub struct SearchInitializer;

#[async_trait]
impl Initializer for SearchInitializer {
    fn name(&self) -> String {
        "search".to_string()
    }

    async fn check(&self, _ctx: &AppContext) -> Result<Option<Check>> {
        // return None to opt out, or Some(Check { .. }) to report a result
        Ok(Some(Check {
            status: CheckStatus::Ok,
            message: "connected".to_string(),
            description: None,
        }))
    }
}
```

## Verify it

```sh
cargo loco doctor
echo $?           # 0 if every check passed, non-zero if any check is NotOk
cargo loco doctor --environment production
cargo loco doctor --config
```

See the [CLI reference](/docs/reference/cli#21-top-level-subcommands) for the exact flag list alongside every other `cargo loco` subcommand.

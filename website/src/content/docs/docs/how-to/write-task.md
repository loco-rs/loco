---
title: Write a one-off task
description: Implement the Task trait, register it, and run it with cargo loco task.
sidebar:
  order: 23
---

Goal: run an ad-hoc, CLI-invokable operation (data fix, report, one-time migration) with typed access to your app's `AppContext` — without building a UI for it. Tasks can also be invoked on a schedule, see [Schedule recurring jobs](/docs/how-to/schedule-jobs).

## 1. Generate a task

```sh
cargo loco generate task user_report
```

This creates `src/tasks/user_report.rs`, adds `pub mod user_report;` to `src/tasks/mod.rs`, registers it in `src/app.rs`, and writes a test in `tests/tasks/user_report.rs`. For a task in a namespace, `cargo loco generate task posts publish` writes `posts:publish`, as `generate task posts:publish` does.

```rust
use loco_rs::{cli::output::say_args, prelude::*};

pub struct UserReport;
impl Task for UserReport {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user_report".to_string(),
            detail: "Task generator".to_string(),
        }
    }
    // Write it as `async fn run(..) -> Result<()>` once the body awaits something.
    fn run(
        &self,
        _ctx: &AppContext,
        _vars: &task::Vars,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        say_args(format_args!("Task UserReport generated"));
        std::future::ready(Ok(()))
    }
}
```

## 2. Implement the logic

The `Task` trait has two parts: `task()` describes the task (its name and a help blurb shown when listing tasks), and `run()` does the work with access to `AppContext` and CLI arguments:

```rust
use loco_rs::{cli::output::say_args, prelude::*};

use crate::models::user::User;

pub struct UserCreate;
impl Task for UserCreate {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "user:create".to_string(),
            detail: "Create a user who can sign in.\n\
                     Usage: cargo loco task user:create email:user@example.com password:-"
                .to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let email = vars.cli_arg("email")?;
        let password = vars.secret_arg("password").await?;

        let user = User::new()
            .set(User::email, email)
            .set(User::password, password)
            .create()
            .await?;

        say_args(format_args!("User created (id {})", user.id));
        Ok(())
    }
}
```

(Adapted from the starter's `src/tasks/user_create.rs`.)

`vars.cli_arg("key")` reads a `key:value` pair passed on the command line; it returns a `Result<&str>`: with `?`, a missing argument ends the command with status 2 and names itself. `vars.secret_arg("password")` also takes `password:-`, which reads standard input, so the password stays out of the shell's history. For an argument that is there but wrong, return `Error::Argument("..".to_string())`. An error of any other kind ends with status 1 and the code `task_failed`; to choose the code, return a `CliError`: `Err(Error::wrap(CliError::usage("bad_date", "`since` is not a date").hint("write it as 2024-01-31")))`.

Arguments that are not `key:value` are fine too. `cargo loco task import a.csv b.csv --dry-run` hands the task every token but `--yes`, verbatim and in order, through `vars.args()` (a `&[String]`), which you can feed to `clap` or treat as a file list. A `key:value` token appears in both views, and a token like `C:\data.csv` counts as `key:value`, so a task that takes free-form arguments should read `args()` only.

### Ask before something that cannot be undone

```rust
vars.confirm(&format!("Delete {}?", user.email)).await?;
user.destroy().await?;
```

`confirm` returns when the answer is `y` or `yes`, and at once when the command got `--yes`. Any other answer is an error, so the task stops there and never reports a success it did not have. Under `--json`, or without a terminal to ask on, it fails with exit status 3 (`needs_confirmation`) instead of waiting. Under `--json` stdout holds one JSON object: print with `loco_rs::cli::output::say_args(format_args!(..))`, which writes to stderr then and adds the line to the object's `output`. A `println!` goes to stderr too (on Unix), but not into `output`.

## 3. Confirm registration

The generator injects this automatically — but if you write a task by hand, register it yourself in `Hooks::tasks`:

```rust
use loco_rs::task::Tasks;

use crate::tasks::user_create::UserCreate;

// src/app.rs, in `impl Hooks for App`
fn tasks(tasks: &mut Tasks) {
    tasks.register(UserCreate);
}
```

Registering a task under a name that's already taken replaces the previous one — the registry is keyed by task name.

## 4. Run it

```sh
cargo loco task user:create email:user@example.com password:securepassword
```

General form:

```sh
cargo loco task <TASK_NAME> [KEY:VALUE ...]
```

Give `-e`/`--environment` before the first argument: what follows that goes to the task. In production a task needs `--write` and [`LOCO_ACTOR`](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production).

Read a password or a token with `vars.secret_arg("password").await?` in place of `cli_arg`: then `password:-` takes it from standard input. An argument is in the shell's history, and any user of the machine can see it while the task runs.

## 5. List all registered tasks

```sh
cargo loco task
```

Running `task` with no name lists every task registered in `Hooks::tasks` (not a history of past runs) — each with its `name` and `detail`.

## Reference

- Run tasks on a schedule instead of manually: [Schedule recurring jobs](/docs/how-to/schedule-jobs)
- `cargo loco task` / `cargo loco generate task` flags: [CLI reference](/docs/reference/cli)

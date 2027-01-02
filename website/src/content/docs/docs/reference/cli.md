---
title: CLI reference
description: Every flag and subcommand for the `loco` app generator and the `cargo loco` runtime CLI.
sidebar:
  order: 2
---

Loco ships **two** command-line surfaces:

| Binary | Crate | Installed via | Purpose |
|---|---|---|---|
| `loco` | `loco` (in `loco-new/`; not `loco-rs`) | `cargo install loco` | Scaffolds a new app on disk. One subcommand: `new`. |
| `cargo loco` | generated into every app by `loco new`, backed by `loco_rs::cli` | built with your app | Runtime operations against *your* app: start the server, run migrations, generate code, run tasks, etc. |

What `cargo loco` can do depends on whether a database feature (`sqlite` or `postgres`) is on. The build without one has no `db` command and no DB-backed generators (`model`, `migration`, `scaffold`, `authentication`, `attachments`). Both take the same [global flags](#21-top-level-subcommands), among them `-e, --environment <ENV>` (default `development`).

---

## 1. `loco new` — the app generator

Source: `Commands::New` in `loco-new/src/bin/main.rs`.

### 1.1 Global flag

| Flag | Type | Default | Purpose |
|---|---|---|---|
| `-l, --log <LEVEL>` | `LevelFilter` | `ERROR` | Verbosity of the generator's own logging |

### 1.2 `new` flags

| Flag | Type | Default | Purpose |
|---|---|---|---|
| `[NAME]` | `PathBuf` | none — prompts | App name, as in `rails new blog`. It may have the folder before it: `apps/blog` |
| `-p, --path <PATH>` | `PathBuf` | `.` | Local directory to generate into |
| `-n, --name <NAME>` | `Option<String>` | none | The app name as a flag; give one of the two |
| `--db <DB>` | `wizard::DBOption` | none — prompts | DB provider: `sqlite` \| `postgres` \| `none` |
| `--bg <BG>` | `wizard::BackgroundOption` | none — prompts | Background-worker mode: `async` \| `queue-redis` \| `queue-postgres` \| `queue-sqlite` \| `blocking` |
| `--assets <ASSETS>` | `wizard::AssetsOption` | none — prompts | Asset serving: `serverside` \| `clientside` \| `inertia` \| `none` |
| `--embedded-assets` | `bool` | `false` — prompts (interactive, serverside only) | Embed static assets into the binary (`embedded-assets` feature). Serverside only: with any other `--assets` value the flag is **silently ignored**. Supplying it (or running fully flag-driven) skips the interactive prompt |
| `--kamal` | `bool` | `false` | Also write `config/deploy.yml` and `.kamal/secrets`, to deploy with [Kamal](https://kamal-deploy.org) |
| `-a, --allow-in-git-repo` | `bool` | `false` | Skip the "you're inside a git repo, continue?" prompt |
| `--os <OS>` | `wizard::OS` | `linux` on Unix, `windows` otherwise | Generate a Unix- or Windows-optimized starter: `windows` \| `linux` \| `macos` |

There is **no `-t/--template`** and **no `-v/--verbose`** flag. The `Template` enum exists internally and derives `ValueEnum`, but it is not wired to any CLI argument — template choice is interactive-only (§1.4).

If `--db`, `--bg`, **and** `--assets` are all supplied, the wizard skips every prompt — including the embedded-assets confirmation. App name still prompts unless it is given too, so `loco new <NAME>` with the three flags is fully non-interactive.

### 1.3 Interactive prompts (when flags are omitted)

Source: `loco-new/src/wizard.rs`.

1. **"You are inside a git repository. Do you wish to continue?"** — only if the target directory (`--path`) is in a git repo and `--allow-in-git-repo` was not passed; default No, aborts on decline.
2. **App name?** (default `myapp`) — non-empty, no leading digit, Unicode XID + `-`/`_`.
3. **"What would you like to build?"** — template select.
4. DB, background and assets follow-ups, depending on the chosen template. One you gave as a flag is not asked.
5. **"Embed static assets into the binary?"** — serverside only; default No.

### 1.4 Templates

Source: `Template` and `start` in `wizard.rs`.

| Template (enum) | Menu label | DB prompt? | BG prompt? | Assets |
|---|---|---|---|---|
| `SaasServerSideRendering` (default) | "Saas App with server side rendering" | yes | yes | forced `Serverside` |
| `SaasClientSideRendering` | "Saas App with client side rendering" | yes | yes | forced `Clientside` |
| `SaasInertia` | "Saas App with Inertia (React pages, server side routing)" | yes | yes | forced `Inertia` |
| `RestApi` | "Rest API (with DB and user auth)" | yes | yes | forced `None` |
| `Lightweight` | "lightweight-service (minimal, only controllers and views)" | no — forced `None` | no — forced `Async` | forced `None` |
| `Advanced` | "Advanced" | yes | yes | **asks** (only template that prompts for asset config) |

### 1.5 Option enums (clap values + menu labels)

**`DBOption`** — clap `--db` values: `sqlite` (default), `postgres`, `none`.
| Value | Endpoint template | Notes |
|---|---|---|
| `sqlite` | `sqlite://NAME_ENV.sqlite?mode=rwc` | default |
| `postgres` | `postgres://loco:loco@localhost:5432/NAME_ENV` | warns a running Postgres instance is required |
| `none` | — | `enable()` is `false`; disables DB, auth, and mailer generation |

**`BackgroundOption`** — clap `--bg` values: `async`, `queue-redis`, `queue-postgres`, `queue-sqlite`, `blocking`. The menu's first choice follows the database: `queue-sqlite` for SQLite, `queue-postgres` for Postgres, `async` without one.
| Value | Menu label | Notes |
|---|---|---|
| `async` | "Async (in-process tokio async tasks)" | — |
| `queue-redis` | "Queue: Redis (standalone workers)" | warns the selected queue backend must be reachable; generates with the `redis` feature |
| `queue-postgres` | "Queue: Postgres (standalone workers)" | warns the selected queue backend must be reachable; generates with the `postgres` feature |
| `queue-sqlite` | "Queue: SQLite (standalone workers)" | warns the selected queue backend must be reachable; generates with the `sqlite` feature |
| `blocking` | "Blocking (run tasks in foreground)" | warns it **blocks requests** until the task completes |

**`AssetsOption`** — clap `--assets` values: `serverside` (default), `clientside`, `inertia`, `none`.
| Value | Menu label | Notes |
|---|---|---|
| `serverside` | "Server (configures server-rendered views)" | default |
| `clientside` | "Client (configures assets for frontend serving)" | prints the next step: `cd frontend/`, `npm install && npm run build` |
| `inertia` | "Inertia (React pages rendered by controllers)" | prints the same next step; see [Build an Inertia app](/docs/how-to/build-an-inertia-app) |
| `none` | "None" | — |

**`OS`** — clap `--os` values: `windows`, `linux`, `macos`. `windows` adds a second `tool` bin target to the generated `Cargo.toml`.

### 1.6 Derived generation settings

Source: `Settings::from_wizard` in `loco-new/src/settings.rs`.

- DB enabled → `default-features = false` with the features spelled out: `["sqlite", "auth", "mailer", "cli"]` for SQLite, `["auth", "mailer", "cli", "postgres"]` for Postgres. The generated `Cargo.toml` has no ORM dependency of its own: loco-orm comes through `loco-rs`.
- DB **disabled** (Lightweight template, or `--db none`) → `default-features = false`, features = `["cli"]`.
- A standalone queue adds the feature of its backend when it is not there yet: `redis`, `postgres` or `sqlite`. Inertia adds `auth` (validation errors reach a page through the session), and embedded assets add `embedded-assets`.
- `auth` and `mailer` scaffolding are enabled iff DB is enabled.
- DB disabled with a SQL queue → `DATABASE_URL` is not read; the `database:` block of `config/*.yaml` names the queue's database (`QUEUE_URL`), and `db prepare` creates it. The app has no models or migrations of its own.
- The DB choice is **expensive to reverse**: `--db none` removes `src/migrations/`, the `models` module, `AppContext::db`, and the database-only `Hooks` methods (`migrations`, `schema`, `truncate`, `seed`, `dump`), and no generator puts them back. Adding a database later is a manual procedure — see [Add a database to an existing app](/docs/how-to/add-a-database).
- Serverside assets → generated `Initializers { view_engine: true }`.
- `loco_version_text`: normally `version = "<LOCO_VERSION>"` (in `loco-new/src/lib.rs`, currently `2.0`); when env var `LOCO_DEV_MODE_PATH` is set, becomes `version = "*", path = "<that path>"` — this is how the local framework checkout is dogfooded.
- Generated app's own edition is pinned in `loco-new/base_template/Cargo.toml.t` independent of the `loco-rs` framework edition.

---

## 2. `cargo loco` — the runtime CLI

Source: `enum Commands` in `src/cli.rs`.

### 2.1 Top-level subcommands

| Subcommand | Alias | Gated on | Flags | Purpose |
|---|---|---|---|---|
| `start` | `s`, `server` | — | `-w/--worker[=tags]`, `-s/--server-and-worker`, `-a/--all`, `--scheduler`, `-b/--binding <ADDR>`, `-p/--port <PORT>`, `-n/--no-banner` (`worker`/`server_and_worker`/`all` are mutually exclusive) | Boot the app in a start mode |
| `db` | — | `sqlite` or `postgres` | see §2.2 | Database operations |
| `routes` | — | — | `-c/--controller <NAME>`, `-g/--grep <TEXT>`, `--expanded`, `--format table\|json` (default `table`) | Print all application endpoints |
| `middleware` | — | — | `-c/--config` | List middlewares (enabled first, then disabled); `--config` also prints the resolved config of the enabled ones |
| `task` | `t` | — | `[name]`, any arguments | Run a custom task by name, or list the tasks. Give `-e` before the task's first argument: from there on everything goes to the task, except `--json`, `--yes` and, in production, `--write` |
| `jobs` | — | — | see §2.3 | Manage the background jobs queue |
| `scheduler` | — | — | `-n/--name <NAME>`, `-t/--tag <TAG>`, `-c/--config <PATH>`, `-l/--list` | Run or inspect the scheduler |
| `generate` | `g` | `#[cfg(debug_assertions)]` | see §2.4 | Code generation |
| `destroy` | `d` | `#[cfg(debug_assertions)]` | `<GENERATOR> [NAME]`, `-f/--force` | Undo what `generate` wrote. Stops at a file you edited unless `--force`. See [Undo a generator](/docs/reference/generators#undo-a-generator) |
| `doctor` | — | — | `-c/--config`, `--wiring` | Validate/diagnose the app; `--config` instead dumps the resolved config + environment and skips checks, and `--wiring` instead looks for code that is never registered. Which checks apply follows from the environment: `--environment production` checks the production config |
| `app update` | — | debug build | `--all`, `--fix`, `--pretend` | Compare the app's files with what `loco new` of this version writes, and apply what you accept |
| `logs` | — | — | `--file <PATH>`, `--since <AGE>`, `--level <LEVEL>`, `--limit <N>` | Show the development log, or another log of JSON lines (`--file -` is standard input). `--limit` keeps the newest entries: 100 when not given under `--json`, 0 for all |
| `config show` | — | — | none | Print the merged configuration, with the defaults in force for `server.hosts` and the middlewares you left out. Secrets, and values under `settings` that came from an environment variable or a credential, print as `[secret]` |
| `credentials edit`, `credentials show`, `credentials fetch <NAME>` | — | — | see `--help` | Encrypted credentials |
| `console` (`c`), `eval`, `runner` | — | `console` and a database feature | see `--help` | A prompt over the models, one expression, or a Rust script |
| `dbconsole` | — | `sqlite` or `postgres` | `-p/--include-password`, `--mode html\|list\|line\|column`, `--header`, `--write` | Open `psql` or `sqlite3` on the app's database. See [The database's own prompt](#the-databases-own-prompt) |
| `test` | — | debug build | any arguments | Run `cargo test` with them, and end with its status |
| `describe` | — | — | none | Print the app's models, routes, jobs and tasks |
| `skills` | — | — | `--check` | Write the generated files of the agent skill |
| `version` | — | — | none | Print the app version |
| `watch` | `w` | — | `-w/--worker[=tags]`, `-s/--server-and-worker`, `--scheduler` | Wraps `cargo-watch -s 'cargo loco start ...'`; requires `cargo-watch` installed |

**Start-mode resolution** (`start_mode_from_flags` in `src/cli.rs`): `--all` or (`--server-and-worker` **and** `--scheduler`) → `All`; `--server-and-worker` alone → `ServerAndWorker`; `--worker[=tags]` (+ `--scheduler`) → `WorkerAndScheduler` / `WorkerOnly`; `--scheduler` alone → `ServerAndScheduler`; none of the above → `ServerOnly`.

The Rails spellings are accepted as well: `db:migrate` for `db migrate`, and so on for every command with a subcommand. `VERSION=` and `STEP=` work where Rails takes them: `db:migrate VERSION=20240101000001`, `db:migrate:up VERSION=..`, `db:rollback STEP=2`. `db:test:prepare`, `credentials:diff` and `routes --unused` do not exist: a test makes its own database, and a route to a missing handler does not compile.

#### The database's own prompt

`cargo loco dbconsole` starts `psql` or `sqlite3`, which has to be installed, with the address of `database.uri`. `psql` asks for the password; `--include-password` gives it the one of the config, in the environment and never on the command line. `--mode` and `--header` are for `sqlite3`. With `--json` what the client prints goes to stderr, and stdout has one object when it ends.

In production, and on a database of production whatever the environment is called, the prompt opens only with `--write` and `LOCO_ACTOR` set, and otherwise ends with status 3: `psql` lets anybody at its prompt turn a read-only setting off, and `sqlite3` can overwrite files even in its read-only and safe modes. The audit file records who opened it and when, not what they typed there. Read with `cargo loco console` or `cargo loco eval 'sql("SELECT ..")'` instead, which refuse every write. `rails db` is not short for it: `cargo loco db` is the group of `db` commands.

Every command also takes `--json` (one JSON object on stdout), `-y/--yes` (answer yes to every confirmation), `-e/--environment <ENV>` and `--write` (allow a command that writes to run in production, or on a database of production). In production, a command that only reads starts the app in a read-only session, so that [what the app does as it starts](/docs/how-to/see-what-a-request-did#what-the-app-does-as-it-starts) is refused too; `--write` allows it.

Under `--json` stdout has the object and nothing else: progress, and what a task or a `runner` script prints, goes to stderr (on Unix). The exit status is 0 for success, 1 for a failure, 2 for arguments that cannot be used (an unknown flag, a name or a column type a generator refuses, a file of the wrong kind), 3 when the command needs a confirmation or refused a write, and 4 when what you named does not exist. Every failure has a `code` of its own, a `message` and a `hint` with the next step. A server that takes no connection is the error `database_unreachable`, `queue_unreachable` or `cache_unreachable`, with what to do in `hint`. A SQLite file that cannot be created, opened or written is `database_file_unusable`, which names the path. `db seed`, `task` and `eval` on a database no migration has run on fail with `database_not_prepared`. A `db` command that destroys the data of production is refused with `protected_environment` and status 3, `--write` or not. A listing that leaves something out says so: `more` counts the entries that `logs`, the jobs that `jobs list` and the rows that `eval` left out (they print 100 when `--limit` is not given, and all with 0). `cargo loco help <command> --json` describes the command's arguments and its object.

`generate` (but for `deployment`), `destroy`, `routes`, `describe`, `skills`, `version`, `doctor --wiring` and `scheduler --list` ask no setting, so they run when a variable of `config/<env>.yaml` is not set. A schedule in that file is read by itself.

A command whose reader goes away (`cargo loco jobs list | head -1`) does its work to the end and keeps its exit status. A `println!` of your own task or `runner` script is where the command ends then, with status 141, as other Unix programs do.

### 2.2 `db` subcommands

`enum DbCommands` in `src/cli.rs`. Each command runs the migrations the app lists in `src/migrations/mod.rs` (handed over by `Hooks::migrations`) through loco-orm's migrator.

`db` takes a global `-v/--verbose` (before or after the subcommand: `db migrate --verbose`, `db -v migrate`). By default `migrate`, `rollback`, `redo` and `reset` print one line per migration (`== 20240101000001 create_posts: migrated (0.0012s)`) and no SQL; `--verbose` also logs every SQL statement at the configured log level. `RUST_LOG` and a `trace` log level always show the SQL.

| Command | Flags | Purpose |
|---|---|---|
| `create` | — | Create the database, and the one of the queue when a SQL queue has its own |
| `prepare` | — | Create the database if it is missing, and the one of the queue when a SQL queue has its own. Load the schema into an empty database, run the migrations the schema does not hold, and seed it; run the pending migrations otherwise. It never drops anything: a database with tables and no recorded migration is an error |
| `drop` | — | Drop the database, and the one of the queue when a SQL queue has its own. Refused in production |
| `migrate` | `--to <VERSION>`, `--up <VERSION>`, `--down <VERSION>` | Apply all pending migrations. `--to` migrates up or down to a version (`0` rolls everything back), `--up` and `--down` run one migration. A migration the database has and the code does not is printed as a warning, here and in `prepare` |
| `forward` | `[steps]` (default `1`) | Apply the given number of migrations after the current version |
| `rollback` | `[steps]` (default `1`) | Roll back the given number of migrations. Without a number it is refused right after a migration failed and was undone, because the last one applied is then another |
| `redo` | `[steps]` (default `1`) | Roll back the last migrations and apply them again |
| `reset` | `--no-seed` | Drop everything in the database (tables, views, types, functions, sequences, and on PostgreSQL the schemas that migrations made with `create_schema`; also what in another schema uses something dropped), reapply every migration, then seed, as Rails' `db:reset` does. `--no-seed` is Rails' `db:migrate:reset` |
| `status` | — | Show migration status. Fails when a migration stopped half way or the database does not exist |
| `version` | — | Print the version of the last applied migration |
| `abort-if-pending-migrations` | — | End with status 1 when a migration is not applied, for a deploy script |
| `truncate` | — | Truncate table data without dropping tables |
| `seed` | `-r/--reset`, `-d/--dump`, `--from <DIR>` (default `db/seeds`) | Seed the DB through `Hooks::seed`, or dump it through `Hooks::dump` |
| `schema dump`, `schema load` | — | Write the schema to `db/schema.rs`, and `Hooks::schema` the first time, printing by name each object the file cannot hold; or empty the database and build it from `Hooks::schema`, recording the migrations the file names as applied. `schema load` is refused in production |
| `fixtures load` | `--from <DIR>` (default `tests/fixtures`) | Replace the rows of every table that has a fixture file, in production too when given `--write` |
| `migrations import` | `--dry-run` | Carry over the migration records of a database Loco 1.x migrated ([upgrade guide](/docs/extras/upgrades)) |
| `migrations repair` | `--applied` or `--reverted` | Clear a migration that stopped half way, after dropping an invalid index it left on PostgreSQL. Without a flag, only when nothing it did is in the database; the flags record it as applied or as not applied once you finished or undid it by hand. When no migration stopped and a version was applied under another name than it has in the app, `--applied` records the new name |

`drop`, `reset`, `truncate`, `seed --reset` and `schema load` first read the environment the database was last migrated in, and refuse a production database, one of another environment, and one that has migrations but no environment (run `cargo loco db migrate` on it once). `DISABLE_DATABASE_ENVIRONMENT_CHECK=1` turns this off, as in Rails.

In production, a command that writes needs `--write` and `LOCO_ACTOR`. So does one that reaches a database marked as production, whatever `-e` says. [Run a write command in production](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production) lists what each command changes.

### 2.3 `jobs` subcommands

`enum JobsCommands` in `src/cli.rs`.

| Command | Flags | Purpose |
|---|---|---|
| `list` | `--queue <QUEUE>`, `--status <csv>`, `--limit <N>` (default `100`) | List jobs, newest first |
| `show` | `<ID>` | Show one job: its arguments, attempts and last error |
| `cancel` | `--name <NAME>` (required) | Set the waiting jobs called `<NAME>` to `cancelled` |
| `tidy` | — | Delete jobs that are `completed` or `cancelled` |
| `purge` | `--max-age <DAYS>` (default `90`), `--status <csv>`, `--dump <PATH>` | Delete old completed/failed/cancelled jobs, optionally dumping them first. Queued and processing jobs are deleted only if named in `--status` |
| `dump` | `--status <csv>`, `-f/--folder <DIR>` (default `.`) | Save job details to files |
| `import` | `-f/--file <PATH>` | Queue every job in the file to run now, the finished and the delayed ones too |
| `requeue` | `--from-age <MINS>` (default `0`) | Move jobs that have been `processing` for longer than the given age back to `queued`. With `0` that is all of them, those a live worker is running too |
| `retry` | `--id <ID>` (optional) | Move `failed` jobs back to `queued`. With `--id`, just that one; without, all of them |

`retry` and `requeue` are not the same tool. `requeue` rescues jobs a crashed
worker left stranded in `processing` and cannot touch a `failed` job; `retry`
is the reverse. Workers do the first by themselves once a dead worker has been
silent for 5 minutes ([when a worker dies](/docs/how-to/choose-queue-backend#when-a-worker-dies)),
so `requeue` is for not wanting to wait. It goes by when a worker took the job, not
by whether that worker is alive, so stop the workers first or give an age longer
than your longest job. A `failed`
job runs again only through `retry`, unless it sets `max_retries`.

A retried job goes back to the queue it was on. On the Redis provider a job of
a 1.x-style worker does not record its queue, so that one goes to `default`.

### 2.4 `generate` subcommands

`enum ComponentArg` in `src/cli.rs` — only present in debug builds with the `cli` feature (`#[cfg(debug_assertions)]` on `Commands::Generate`). `model`, `migration`, `scaffold`, `authentication` and `attachments` also need a database feature (`sqlite` or `postgres`). Full field-type syntax is covered in the [Generators & field types](/docs/reference/generators) reference; this table lists CLI shape only.

| Command | Gated | Args / flags | Notes |
|---|---|---|---|
| `model` | `sqlite` or `postgres` | `name`, `--without-tz`, `field:type ...` | Fields support `references` (e.g. `director:references`) |
| `migration` | `sqlite` or `postgres` | `name`, `--without-tz`, `field:type ...` | Add/remove columns, join tables, empty migrations, references. Inferred from the name |
| `scaffold` | `sqlite` or `postgres` | `name`, `--without-tz`, `--no-auth`, `field:type ...` | No kind flag: HTML pages, Inertia pages or a JSON API, whichever the app uses, plus typed React hooks/pages when it has a `frontend/`. The routes need a signed-in user unless `--no-auth`; an app without authentication has to pass it |
| `authentication` | `sqlite` or `postgres` | none | Sign-in by email and password with a password reset; see [Generators](/docs/reference/generators#authentication) |
| `attachments` | `sqlite` or `postgres` | none | The tables of [file attachments](/docs/how-to/attach-files) and the routes that serve them |
| `oauth` | — | `provider` | [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in) |
| `controller` | — | `name`, `--no-auth`, `actions...` | A controller with the actions named, and a page for each in an app that renders them. `admin/posts` is in a namespace. In an app with authentication the routes need a signed-in user unless `--no-auth` |
| `task` | — | `name`, `actions...` | `posts publish` is the task `posts:publish` |
| `scheduler` | — | none | Scaffolds a scheduler config template |
| `job` | — | `name` | |
| `mailer` | — | `name`, `mails...` | With a test for each mail |
| `notifier` | — | `name` | One notification to Slack, webhooks and email |
| `data` | — | `name` | Data loader |
| `deployment` | — | `kind` = `docker` \| `nginx` \| `lambda` (`DeploymentKind`) | `docker` inspects static-assets config + `frontend/package.json`; `nginx` uses configured host/port; `lambda` writes an AWS Lambda entrypoint (`src/bin/lambda.rs`) + adds `lambda_http` |
| `override` | — | `[template_path]`, `--info` | Copies a built-in generator template locally for customization; no path lists all available templates |

---

## 3. `cargo loco --help`

The top-level help, of an app built without the `console` feature. The binary is named `<module_name>-cli` (`examples/demo` builds `demo-cli`), and clap takes that name from `argv[0]`; the summary line above the usage is Loco's, not your app's:

```sh
The one-person framework for Rust

Usage: demo-cli [OPTIONS] <COMMAND>

Commands:
  logs         Show the development log, or another log of JSON lines
  start        Start an app [alias: s]
  db           Perform DB operations
  app          Manage the app's own files
  routes       Describe all application endpoints
  middleware   Describe all application middlewares
  task         Run a custom task [alias: t]
  jobs         Managing jobs queue
  scheduler    Run the scheduler
  generate     code generation creates a set of files and code templates based on a predefined set of rules [alias: g]
  destroy      Undo what `generate` wrote: delete its files and take its lines out of the files it wired them into [alias: d]
  doctor       Validate and diagnose configurations
  version      Display the app version
  credentials  Encrypted credentials (`config/credentials/<env>.yml.enc`)
  help         Describe every command, its arguments and what it prints (`--json` for the machine-readable form); `help <command>` shows one command's usage
  config       Inspect the configuration
  describe     Describe the app: models, columns, associations, scopes, routes, jobs and tasks
  skills       Write the generated files of the `loco` agent skill: `cli.md` from this command line, `app.md` from what `describe` prints
  dbconsole    Open the database's own prompt, `psql` or `sqlite3`, on the app's database. In production it opens only with `--write`
  test         Run the app's tests: `cargo test` with the arguments given
  watch        Watch and restart the app [alias: w]

Options:
      --json                       Print one JSON object on stdout instead of text
  -y, --yes                        Answer yes to every confirmation instead of prompting
  -e, --environment <ENVIRONMENT>  Specify the environment [default: development]
      --write                      Allow a command that writes to run in production, or on a database of production
  -h, --help                       Print help
  -V, --version                    Print version
```

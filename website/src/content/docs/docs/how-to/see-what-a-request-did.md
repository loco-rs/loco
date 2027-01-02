---
title: See what a request did
description: The request log, the development error page, cargo loco logs, error reporting, strict loading and production write commands.
sidebar:
  order: 34
---

Goal: answer "what did this request do, and why did it fail?" the way you would in Rails: read the log, read the error page, and catch N+1 queries before they ship.

## 1. Read the request log

`loco new` sets `format: rails` in development and `format: json` in production:

```yaml
# config/development.yaml
logger:
  enable: true
  level: debug
  format: rails
```

`rails` prints one block per request: the `Started` line with the request id, the handler and its filtered params, each SQL statement with the line of your code that ran it (the first 200), the jobs it enqueued, and the status with timings.

```text
Started POST /api/posts for 127.0.0.1 [req 5b0c..]
  Processing by posts#create as JSON params={"title":"Hello","password":"[FILTERED]"}
  Post Create (0.8ms) INSERT INTO ..  [..] ↳ src/controllers/posts.rs:31
  Enqueued NotifySubscribersJob (post 7)
Completed 201 Created in 4ms (DB: 0.8ms, 1 query | Jobs: 1)
```

`json` writes the same facts as one object per line, for a log aggregator. Of a request that queues more than 200 jobs, `jobs` has the first 200 and `jobs_left_out` the number of the others.

The text of SQL statements and their bound values are in the log in development and in tests, and at level `debug` or below. At `info` in production the line has their count and time only, `queries` and `db_ms`, as in Rails. To see the statements of a production app for a while, start it with `RUST_LOG=info,loco_rs::sql=debug`, or set `logger.level: debug`. When no log takes the text, Loco does not build it.

`db_ms` includes the time a request waits for a free connection from the pool. If requests with one small query show a high `db_ms`, the pool may be used up rather than the SQL slow. Look in `pg_stat_activity` for connections that are `idle in transaction`: they often belong to a handler that keeps a transaction open while it calls another service. When a handler opens a transaction, the wait for that connection is only in the total time of the request.

A failed request says why in its own line and nowhere else. A `4xx` is at level `info` and has `error` (`Error:` in `rails`), except when no handler ran: an unknown path, a method the path does not take, or a missing static file. A `5xx` is at level `error` and also has `error_details`, `error_causes`, `error_source`, the line that raised it, and `error_sql`, the statement that failed without its bound values. In development and in tests a `4xx` has its details too; in production they are left out, since they may show what the client sent. To find refusals in a `json` log, look at `status`:

```sh
jq -c 'select(.event == "request" and .status >= 400)' log/development.jsonl
```

Names in [`logger.filter_parameters`](/docs/how-to/configure-logging#5-filter-secrets-out-of-the-log) are written as `[FILTERED]`. In the path, only the parts that a route names are filtered; a path no route takes is logged as it came, as in Rails.

## 2. Find a statement's caller in the database

With query tags on, every statement ends with a comment naming what sent it, so a slow query in the database's own log points back to a handler or a job:

```yaml
database:
  query_log_tags: true
```

```sql
SELECT .. /*action:show,controller:posts*/
SELECT .. /*job:NotifySubscribersJob*/
```

To find the statements of one request, add `query_log_request_id: true`. The comment then ends with `request_id:5b0c..`, and a job's statements carry the id of the request that queued it. The id makes each statement's text new, so Loco uses no prepared statements then, and queries take longer.

## 3. Export traces

The same work shows as `tracing` spans: `process_action.controller`, `sql.orm`, `perform.job` and `deliver.mailer`. `perform.job` is always on, so every line a job logs has its `job`, `job_id` and the `request_id` that queued it. The others are on with `format: rails`; with another format set `logger.spans: true`. Add an exporter, such as OpenTelemetry, in `Hooks::log_layers`, which returns extra `tracing` layers. They get your log lines unfiltered: see [what the filter covers](/docs/how-to/configure-logging#5-filter-secrets-out-of-the-log).

## 4. Read the error page in development

In development, a server error (500 and up) answers with the line that raised it, the queries the request ran and the request itself. A client that asks for JSON gets the same in a `debug` member. Other environments never do this; to turn it off in development:

```yaml
errors:
  debug_page: false
```

## 5. Search the log

`cargo loco start` in development also writes `log/development.jsonl`:

```sh
cargo loco logs --since 5m
cargo loco logs --level error --json
```

`--since` takes `90s`, `5m`, `2h` or `1d`. `--level` is the least severity to show. `--limit 20` keeps the newest 20. Under `--json` that is 100 when you give none, and `more` says how many older entries were left out; `--limit 0` prints all.

No other environment writes a file. In production the app logs to standard output, as JSON lines (`logger.format: json`), and whatever runs the app keeps them. Pipe them in to search them the same way:

```sh
docker logs myapp 2>&1 | cargo loco logs --file - --since 5m
journalctl -u myapp -o cat | cargo loco logs --file - --level error
```

`--file` also takes the path of a saved log.

## 6. Report errors

A server error is reported by itself, and so is every run of a job that returns an error or panics, also when the job will be retried. The log has one `Job failed` line for it with `job`, `job_id`, `attempt` and `request_id`. Report one you rescued with `ctx.errors.report`, as with `Rails.error.report`:

```rust,ignore
if let Err(err) = charge(&post).await {
    ctx.errors.report(&err, loco_rs::context!(post_id = post.id));
}
```

Reports go to the sinks named in `errors.sinks` (`[log]` when unset). Write a sink to send them to an error tracker:

```rust
use loco_rs::{error_reporter::{ErrorReport, ErrorSink}, prelude::*};

struct Tracker;

impl ErrorSink for Tracker {
    fn name(&self) -> &'static str {
        "tracker"
    }

    fn report(&self, report: &ErrorReport) {
        // Queue it; this runs on the request's task.
        tracing::info!(message = %report.message, handled = report.handled, "to tracker");
    }
}
```

Register it at boot, in `Hooks::after_context` with `ctx.errors.register(Tracker)`, and switch it on:

```yaml
errors:
  sinks: [log, tracker]
```

## 7. Catch N+1 queries

Rails' strict loading: a lazy association read is an error, so you load with `includes(..)` instead. It is off by default, as in Rails.

```yaml
# config/development.yaml and config/test.yaml
database:
  strict_loading_by_default: true
```

Set it the same in both files: with it in development alone, a test passes on a page that then fails in the browser. It applies to the whole process. For one model use `#[model(strict_loading_by_default)]`, for one query `.strict_loading()`, and to allow a lazy read on one record `record.strict_loading_off()`.

## 8. Run a write command in production

In production, a command that changes something needs two things: the `--write` flag, and `LOCO_ACTOR`, which says who runs it.

```sh
LOCO_ACTOR=ada cargo loco db migrate --write --environment production
```

Without either one the command exits with status 3 and changes nothing.

The environment called `production` asks for them, and so does a database of production, whatever the environment is called. `cargo loco -e development db rollback` with a `DATABASE_URL` that points at production is refused in the same way, and recorded when you allow it. A command that changes something first reads the environment in the table `ar_internal_metadata`, once, from the app's database and from the queue's when `BackgroundQueue` keeps the jobs in another SQL database. It does not run when that cannot be read.

- **What marks a database.** The first `db migrate`, `db prepare` or `start` with `auto_migrate` in production. The same commands and a production `start` mark the queue's own database. The mark stays when the migrations run in another environment.
- **A database without a mark**, such as one that Loco 1.x made, counts as one of production when it has tables and `LOCO_ENV` (or `RAILS_ENV`, `RACK_ENV`, `NODE_ENV`) says `production` while `-e` names another environment. Otherwise it belongs to the environment you name: until the first migration in production, Loco cannot tell. Run `LOCO_ACTOR=ada cargo loco db migrate --write -e production` once to mark it.
- **A copy of production**, restored for development, is still marked. Run `DISABLE_DATABASE_ENVIRONMENT_CHECK=1 cargo loco db migrate` on the copy once: it marks it as one of your environment. The variable turns this check off, so never set it for longer than one command.
- **`cargo loco start`** in another environment does not apply migrations to a database of production. With `auto_migrate` it stops with an error when one is pending.
- Not seen: a queue in Redis, a database opened with `multi_db`, and the database a script or a shell job connects to by itself.

Write `--environment` before the parameters of a `task` and before the arguments of a `runner` script. After them it is refused: `cargo loco task cleanup days:30 --environment production` stops with an error and runs nothing.

| Command | In production |
|---|---|
| `db drop`, `db schema load` | refused, also with `--write` |
| `db create`, `prepare`, `migrate`, `forward`, `rollback`, `redo`, `reset`, `truncate`, `seed`, `fixtures load`, `migrations import`, `migrations repair` | needs `--write` |
| `jobs cancel`, `tidy`, `purge`, `import`, `retry`, `requeue` | needs `--write` |
| `credentials edit`, `task <name>`, `runner`, `scheduler --config <file>` | needs `--write` |
| `cargo playground`, which runs your code in `examples/playground.rs` | needs `--write`, as in `LOCO_ACTOR=ada cargo playground -- --write` |
| `console`, `eval` | read-only without `--write` |
| `generate`, `destroy`, `app update`, `skills`, `db schema`, `db schema dump`, `db seed --dump`, `jobs dump` | runs: it only writes or deletes files in the folder you are in, or the one you name |
| `start`, `scheduler` without `--config`, `watch` | runs: it starts the app itself |
| everything else, such as `doctor`, `middleware`, `task` without a name, `db status`, `db version`, `jobs list` | runs: it changes nothing |

The rule for the commands that write files: they change your source code or save a copy of data, and leave the running app's database, queue and credentials as they are.

`db fixtures load --write` replaces rows: it deletes every row of each table that has a fixture file, and then inserts the rows of the file. Name a folder with `--from` that holds only the tables you mean to replace.

### What the app does as it starts

Most commands start your app, and with it your code in `Hooks::after_context`. In production, the commands of the table that only write files or change nothing start the app in the [read-only session of `eval`](/docs/how-to/use-the-console#what-a-read-only-session-does): a row, a job, a mail, a file in the storage or a key in a Redis cache that your code would write as the app starts is refused. What `Initializer::check` does in `doctor` is held too. The command then exits with status 3 and the error `read_only`, also when your code caught the error, and says what was refused.

Add `--write` and `LOCO_ACTOR` to let the app write as it starts, as in `LOCO_ACTOR=ada cargo loco db status --write`. That is recorded, as the other writes are.

- `routes`, `describe`, `version`, `skills`, `config show`, `scheduler --list`, `doctor --config` and `doctor --wiring` do not run that code at all.
- This holds in the environment called `production`. In another environment these commands do not look up whether the database is one of production, and there your code may write as the app starts.
- Code that goes around Loco, such as a pool of `sqlx`, a file or a program it runs, is not held.

### The audit file

Before such a command runs, it adds a line to `log/audit.jsonl` in the app's folder:

```json
{"time":"2026-12-23T10:15:00.123Z","actor":"ada","environment":"production","command":"db migrate --write"}
```

For `eval` and `runner` the line also has the code that is about to run, as `code`. `console --write` adds a line for everything you type, before it runs. A short form goes to stderr and the app's log.

- If the line cannot be written, the command exits with status 3 and does not run. Make `log/` writable, or name another file in `LOCO_AUDIT_LOG`. It has to be a regular file.
- The file is separate from the database, so it is still there when the database is gone. In a container, mount a volume on `log/`: otherwise the file goes away with the container.
- Values of [filtered parameters](/docs/how-to/configure-logging) are left out when their name is next to them, as in `password:x`, `--password x`, `password = 'x'` or `password.eq("x")`. A value without its name, as in `INSERT INTO users VALUES ('x')`, is recorded as it is.
- Whoever can run the command can also edit the file. Send it to another machine if you need a record that they cannot change.

The generated `bin/docker-entrypoint` already passes `--write` and an actor to `db prepare`. If your app was generated before this, add them.

### What writes to production without the flag

- **`cargo loco start` applies pending migrations** when `database.auto_migrate` is `true`, which is what the generated `config/production.yaml` says unless you set `DB_AUTO_MIGRATE`. Set it to `false` to migrate only with `db migrate --write`. When a production start is about to apply migrations, it adds a line to the audit file with their names as `changes`; the actor is `start`, unless `LOCO_ACTOR` is set. Unlike a command, the app starts even if the line cannot be written, and logs an error.
- **The scheduler runs its tasks with `--write`.** Adding a task to the schedule is the permission. A scheduler that runs in another environment does not add the flag, so its tasks are refused on a database of production. A schedule that you name with `--config` is not the deployed one, so that needs `--write` itself. Every run has a line in the audit file, with the actor `scheduler` unless you set `LOCO_ACTOR` for the scheduler. The line of a shell job says `scheduler --name <job>`, with the shell command as `code`. A scheduled job is not run if its line cannot be written.
- A command that connects to SQLite, such as `eval` or `task`, creates an empty database file if there is none. The `db` commands that need tables, such as `db status` and `db rollback`, end with an error instead.

## Reference

- [Configure logging](/docs/how-to/configure-logging): levels, filters, file appender.
- [Handle errors](/docs/how-to/handle-errors): what each error answers with.

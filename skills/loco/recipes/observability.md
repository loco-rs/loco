# Logs, errors and production writes

Look before you guess: the app records what each request did.

## The request log

`logger.format: rails` (development) prints one block per request: handler,
filtered params, each statement with the line that ran it, jobs enqueued,
status, timings. `format: json` (production) is one object per line. At level
`info` in production it has the count and time of the statements (`queries`,
`db_ms`), not their text or bound values; `RUST_LOG=info,loco_rs::sql=debug`
adds them. `db_ms` includes the wait for a free
pool connection: when even one-query requests have a high `db_ms`, look for a
transaction held open during slow work (`idle in transaction` in
`pg_stat_activity`), not for slow SQL. A transaction's own wait for a connection
is only in the total time.

In development, `cargo loco start` also writes `log/development.jsonl`:

```sh
cargo loco logs --since 5m                # 90s, 5m, 2h, 1d
cargo loco logs --level error --json      # the newest 100; `--limit 0` for all, `more` counts the rest
```

Production writes no file: it logs to standard output, which Docker, Kamal or
systemd keeps. Pipe that in, do not parse it by hand:

```sh
docker logs myapp 2>&1 | cargo loco logs --file - --since 5m --json
```

A server error in development answers with the raising line, the queries and
the request (JSON clients: a `debug` member). `errors.debug_page: false` turns
it off.

Do not log each request or statement by hand, and do not add a request-logging
middleware: both are built in.

## Tags and traces

- `database.query_log_tags: true` ends each statement with
  `/*action:show,controller:posts*/` (or `job:..`).
  `database.query_log_request_id: true` adds `request_id:5b0c..` and turns
  prepared statements off, which makes queries slower.
- From a request to its jobs: a job keeps the id of the request that queued it.
  It is on every line the job logs (`job`, `job_id`, `request_id`), in the tags
  of its SQL with `query_log_request_id`, and in `cargo loco jobs show <id>` and `cargo loco jobs list --json`.
- Spans: `process_action.controller`, `sql.orm`, `deliver.mailer`. On with
  `format: rails`, else `logger.spans: true`. `perform.job` is always on. Add an
  exporter layer in `Hooks::log_layers`.

## Reporting errors

A server error reports itself. So does every failed run of a job, an error or a
panic, next to one `Job failed` line (`job`, `job_id`, `attempt`,
`request_id`). For one you rescue:

```rust
if let Err(err) = NotifyCommentersJob::perform_later(&ctx, &post).await {
    ctx.errors.report(&err, loco_rs::context!(post_id = post.id));
}
```

Destinations implement `loco_rs::error_reporter::ErrorSink` (`name`, `report`),
are added with `ctx.errors.register(..)` in `Hooks::after_context`, and are
switched on by name in `errors.sinks` (`[log]` when unset).

## Strict loading

`database.strict_loading_by_default: true` (or
`#[model(strict_loading_by_default)]`, or `.strict_loading()` on a query) makes a
lazy read of an association's rows an error, for a single record too. Load with
`includes(..)`; `count`, `exists`, `find`, `sum` and a query built on the
association (`.filter(..)`, `.order(..)`, `.limit(..)`) still run. Off by default; set
it the same in `development.yaml` and `test.yaml`, or a green test hides a
development 500.

## Production writes

In production, a command that changes something (`db`, `jobs`, `task <name>`,
`credentials edit`, `runner`, `scheduler --config <file>`, `cargo playground -- --write`,
and `eval`/`console` that are to write) needs `--write` and `LOCO_ACTOR=<who runs it>`; without them it exits 3. It is first
recorded in `log/audit.jsonl` (or the file in `LOCO_AUDIT_LOG`), and does not run
if that fails. Never add `--write` to a command the user has not asked you to run
against production. A `start` that applies migrations (`database.auto_migrate`)
needs no flag, and is recorded there too, with their names in `changes`.

The same rule holds in every environment when the database is marked `production`
(`ar_internal_metadata`): `-e development` does not get around it. If a command says so,
check `database.uri` and ask the user; do not set `DISABLE_DATABASE_ENVIRONMENT_CHECK`
yourself. It is for a restored copy: `db migrate` with it marks the copy as development.

`eval` and `console` without `--write` read only: the database refuses writes,
`app` sends only GET, HEAD and OPTIONS, and mail, jobs, `ctx.storage` and
`ctx.cache` are left alone, and so is what the app opens with `db::connect` or
`create_queue_provider`. Code that goes around Loco (`sqlx`, a file, a process) is not contained.

In production the commands that only read (`db status`, `doctor`, `jobs list`, `middleware`,
`task` without a name) start the app in the same read-only session. Exit status 3 with
`while the app started, ..` means that `Hooks::after_context` tried to write something,
also when it caught the error: move that write to a task or a job. `db fixtures load --write`
deletes the rows of each table that has a fixture file before it loads them.

# Logs, errors and production writes

Look before you guess: the app records what each request did.

## The request log

`logger.format: rails` (development) prints one block per request: handler,
filtered params, each statement with the line that ran it, jobs enqueued,
status, timings. `format: json` (production) is one object per line.

In development, `cargo loco start` also writes `log/development.jsonl`:

```sh
cargo loco logs --since 5m                # 90s, 5m, 2h, 1d
cargo loco logs --level error --json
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
- Spans: `process_action.controller`, `sql.orm`, `perform.job`,
  `deliver.mailer`. On with `format: rails`, else `logger.spans: true`. Add an
  exporter layer in `Hooks::log_layers`.

## Reporting errors

A server error reports itself. For one you rescue:

```rust
if let Err(err) = charge(&post).await {
    ctx.errors.report(&err, loco_rs::context!(post_id = post.id));
}
```

Destinations implement `loco_rs::error_reporter::ErrorSink` (`name`, `report`),
are added with `ctx.errors.register(..)` in `Hooks::after_context`, and are
switched on by name in `errors.sinks` (`[log]` when unset).

## Strict loading

`database.strict_loading_by_default: true` (or
`#[model(strict_loading_by_default)]`, or `.strict_loading()` on a query) makes a
lazy association read an error. Load with `includes(..)`. Off by default; set it
in `config/development.yaml` and `config/test.yaml` alike, or tests pass on a
page that fails in development.

## Production writes

In production, a command that changes something (`db`, `jobs`, `task <name>`,
`credentials edit`, `runner`, and `eval`/`console` that are to write) needs
`--write` and `LOCO_ACTOR=<who runs it>`; without them it exits 3. It is first
recorded in `log/audit.jsonl` (or the file in `LOCO_AUDIT_LOG`), and does not run
if that fails. Never add `--write` to a command the user has not asked you to run
against production.

`eval` and `console` without `--write` read only: the database refuses writes,
`app` sends only GET, HEAD and OPTIONS, and mail, jobs, `ctx.storage` and
`ctx.cache` are left alone. A handler's own code outside `ctx` is not contained.

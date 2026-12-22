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

```rust,ignore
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
lazy association read an error. Load with `includes(..)`.

## Production writes

In production, `db`, `jobs` and `task` commands that write, `runner`, and
`eval`/`console` that are to write, need `--write`; without it they exit 3.
With it they print an audit line naming `LOCO_ACTOR`. Never add `--write` to a
command the user has not asked you to run against production.

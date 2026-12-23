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

`rails` prints one block per request: the `Started` line with the request id, the handler and its filtered params, each SQL statement with the line of your code that ran it, the jobs it enqueued, and the status with timings.

```text
Started POST /api/posts for 127.0.0.1 [req 5b0c..]
  Processing by posts#create as JSON params={"title":"Hello","password":"[FILTERED]"}
  Post Create (0.8ms) INSERT INTO ..  [..] ↳ src/controllers/posts.rs:31
  Enqueued NotifySubscribersJob (post 7)
Completed 201 Created in 4ms (DB: 0.8ms, 1 query)
```

`json` writes the same facts as one object per line, for a log aggregator. Names in [`logger.filter_parameters`](/docs/how-to/configure-logging#5-filter-secrets-out-of-the-log) are written as `[FILTERED]`. In the path, only the parts that a route names are filtered; a path no route takes is logged as it came, as in Rails.

## 2. Find a statement's caller in the database

With query tags on, every statement ends with a comment naming what sent it, so a slow query in the database's own log points back to a handler or a job:

```yaml
database:
  query_log_tags: true
```

```sql
SELECT .. /*action:show,controller:posts*/
```

## 3. Export traces

The same work shows as `tracing` spans: `process_action.controller`, `sql.orm`, `perform.job` and `deliver.mailer`. They are on with `format: rails`; with another format set `logger.spans: true`. Add an exporter, such as OpenTelemetry, in `Hooks::log_layers`, which returns extra `tracing` layers.

## 4. Read the error page in development

In development, a server error (500 and up) answers with the line that raised it, the queries the request ran and the request itself. A client that asks for JSON gets the same in a `debug` member. Other environments never do this; to turn it off in development:

```yaml
errors:
  debug_page: false
```

## 5. Search the development log

`cargo loco start` in development also writes `log/development.jsonl`:

```sh
cargo loco logs --since 5m
cargo loco logs --level error --json
```

`--since` takes `90s`, `5m`, `2h` or `1d`. `--level` is the least severity to show.

## 6. Report errors

A server error is reported by itself. Report one you rescued with `ctx.errors.report`, as with `Rails.error.report`:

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

Rails' strict loading: a lazy association read is an error, so you load with `includes(..)` instead.

```yaml
# config/development.yaml
database:
  strict_loading_by_default: true
```

It applies to the whole process. For one model use `#[model(strict_loading_by_default)]`, for one query `.strict_loading()`, and to allow a lazy read on one record `record.strict_loading_off()`.

## 8. Run a write command in production

In production, a command that writes needs `--write`: `db` commands that change the database, `jobs` commands that change the queue, `task <name>`, `runner`, and `console` or `eval` when they are to write. Without it the command exits with status 3 and changes nothing. With it, an audit line goes to stderr and the log, naming `LOCO_ACTOR`:

```sh
LOCO_ACTOR=ada cargo loco db migrate --write --environment production
```

```text
audit: actor=ada command="db migrate" environment=production
```

The generated `bin/docker-entrypoint` already passes `--write` to `db prepare`. If your app was generated before this, add it.

## Reference

- [Configure logging](/docs/how-to/configure-logging): levels, filters, file appender.
- [Handle errors](/docs/how-to/handle-errors): what each error answers with.

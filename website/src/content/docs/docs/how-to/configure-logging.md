---
title: Configure logging
description: Set logger level and format, understand the filtering precedence, and add a rotating file appender.
sidebar:
  order: 33
---

Goal: control what Loco logs, in what shape, and where — stdout for development, structured JSON for production, and (optionally) a rotating log file — without drowning in third-party crate noise.

Loco's logger is built on `tracing`. Every config file needs a `logger:` block with `enable`; `level` is `info` and `format` is `compact` when you leave them out.

## 1. Set the minimum config

```yaml
# config/development.yaml
logger:
  enable: true
  pretty_backtrace: true
  level: debug
  format: compact
```

- `level`: `off` | `trace` | `debug` | `info` | `warn` | `error`.
- `format`: `rails` | `compact` | `pretty` | `json`.
- `pretty_backtrace`: when `true`, captures backtraces of errors and prints one for a panic, as `RUST_BACKTRACE=1` does. It does not set the variable, so other crates that read it are not affected. It's a development convenience — turn it off in performance-sensitive production deployments.

## 2. Know the filtering precedence

Loco doesn't just apply `level` globally to every crate — by default it whitelists a small set of modules (`loco_rs`, `loco_orm`, `tower_http`, `sqlx::query`, `playground`, `loco_gen`) plus your own app crate, and applies `level` only to those. Everything else stays quiet.

Three ways to control this, in strict precedence order:

1. **`RUST_LOG` environment variable** — if set, it wins outright, ignoring both `level` and `override_filter`. It is read when the app starts. Use this for one-off debugging without touching config:
   ```sh
   RUST_LOG=debug cargo loco start
   ```
2. **`logger.override_filter`** — a raw `tracing-subscriber` `EnvFilter` directive string. Use this to permanently see traces from libraries outside the built-in whitelist:
   ```yaml
   logger:
     enable: true
     level: info
     format: compact
     override_filter: "trace" # or a directive like "myapp=debug,tower_http=debug"
   ```
3. **The built-in module whitelist + `level`** — what you get if neither of the above is set. This is the common case: set `level` and trust Loco's whitelist to keep noise down.

## 3. Choose a format per environment

- `rails` — one block per request with its SQL, as Rails' development log; what `loco new` writes for development. See [See what a request did](/docs/how-to/see-what-a-request-did).
- `compact` — human-readable single-line output.
- `pretty` — multi-line, more spacious human-readable output.
- `json` — structured, one JSON object per line; use this in production so a log aggregator (Loki, CloudWatch, Datadog, etc.) can parse fields directly.

The console lines have colours on a terminal only. A file, a pipe and `TERM=dumb` get none, nor does a terminal with `NO_COLOR` set.

```yaml
# config/production.yaml
logger:
  enable: true
  pretty_backtrace: false
  level: info
  format: json
```

With `json`, everything `start`, the scheduler and the `db` commands that change a database write to standard output is JSON. There is no banner: `listening on http://..` and the line of each migration are log lines, with the target `loco_rs::cli` and whatever `level` is. Commands that answer you, such as `db status` and `routes`, print plain text, or one JSON object with `--json`. What your own code prints with `println!`, for example in a task, stays as it is, and errors that end a command go to standard error.

## 4. Add a rotating file appender

`file_appender` writes logs to disk in a format of its own, also with `logger.enable: false`, which turns off only standard output. The file has a `level` of its own, which can be lower or higher than `logger.level`. A filter in `RUST_LOG` or `override_filter` is used in place of both levels ([section 2](#2-know-the-filtering-precedence)), so the file then gets the same lines as standard output.

```yaml
logger:
  enable: true
  level: info
  format: compact
  file_appender:
    enable: true
    non_blocking: false   # true offloads writes to a background thread
    level: info           # required: the level of the file
    format: json
    rotation: daily       # required: minutely | hourly | daily | never
    dir: ./logs           # default "./logs" if omitted
    filename_prefix: myapp
    filename_suffix: log
    max_log_files: 7      # required — old files beyond this count are pruned
```

With `rotation: daily` and the settings above, you'll get files like `./logs/myapp.<date>.log`, rotated once a day, with only the newest 7 kept around.

## 5. Filter secrets out of the log

Every log line is filtered, as Rails' `config.filter_parameters` but for all of the log: a value whose name contains one of the filter's parts is written as `[FILTERED]`. That covers `?token=..` in a URL, a `tracing` field, a JSON body, a `Debug` dump and the values in the SQL log. Without configuration the list is Rails', `card_number` and `apikey`:

```yaml
logger:
  filter_parameters: [passw, email, secret, token, _key, crypt, salt, certificate, otp, ssn, cvv, cvc, card_number, apikey]
```

A list you set replaces the default, so keep the parts you still want.

The names of `#[encrypts]` columns are added to the list when the app is compiled, for every model in its `src/` and in the crates it depends on by `path`, so they are filtered from the first request on. A model from a registry or git crate is added when it is listed in `Hooks::models`, else when it is first used, with a warning in the log. Rails adds the name with its model, `user.phone`; Loco adds `phone`, which hides that name everywhere.

A layer you add in `Hooks::init_logger` is filtered when it is built with `loco_rs::logger::init_layer` or writes through `loco_rs::logger::filter::Filtered`.

A layer from `Hooks::log_layers` is not filtered: it gets each log line as your code wrote it, with the value in `tracing::info!("got {password}")`. Write a text layer through `Filtered` too. For an exporter that sends the lines elsewhere, such as OpenTelemetry, leave secrets out of the lines or remove them in the exporter. The statement in the `sql.orm` span is filtered.

### Where the filter applies

The same filter hides values in:

- the arguments in `cargo loco jobs list` and `jobs show`, also with `--json`, nested and in lists. The text and the headers of a mail or a notification waiting to be sent are hidden there too, whatever their names. `cargo loco jobs dump` writes the raw arguments, because `jobs import` reads them back: see [secrets in arguments](/docs/how-to/add-worker#secrets-in-arguments);
- the text of any log line, of the development error page and of an error report, where the value has no name beside it: `tracing::info!("got {password}")`. Hidden this way are the filtered params of the request (path, query, JSON, form and multipart body), its `Authorization` header, its cookies of 8 characters or more (a shorter one is taken for a setting such as `theme=dark`, unless its name is filtered), other headers with a filtered name, the filtered arguments of a job, and every credential that the app read with `ctx.credential(..)` or a config file with `credential(name=..)`. The content of an uploaded file is not looked at, nor is a value that your code decrypted or computed and wrote into the text itself;
- the same text written by another thread or task, such as a closure given to `spawn_blocking`. It does not know which request it works for, so it loses the values of every request and job running at that moment. Once the request is answered, or the client has gone away, its values are no longer known there;
- the text of an SQL statement. A string or a number written into raw SQL is `[FILTERED]`, whatever its column is, in the log, in the error and on the error page. A value with a quote in it, written into the statement without escaping, breaks its literal; the statement is then shown only up to its first string. Text between double quotes is a name to the database, such as a table or a column, so it is shown unless it is a value the request sent under a filtered name. A bound value is shown unless its column or param is filtered, or the statement does not say which column it belongs to. So bind values you want to see. `sqlx`'s own statement log is off, because it cannot be filtered; only `queue.enable_logging: true` turns it on, for the statements of a queue in the database;
- the text of a panic: on stderr, on the development error page, in the error reporter and in a job's last error. The values of the filtered params of the request, or of the filtered arguments of the job, are also removed where the text has no name beside them;
- a database error that quotes a value. The value of a filtered column or param is written as `[FILTERED]`, and so is one that is written into the SQL text or has no known column. Other values stay. PostgreSQL's detail and hint are not part of the error at all.

Rails filters none of these texts; Loco does because `{params:?}` in a `panic!` is common in Rust.

A type that derives `FilteredDebug` in place of `Debug` hides its filtered fields wherever it is printed. The generators write it on params types:

```rust
use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(FilteredDebug, Deserialize)]
pub struct SignInParams {
    pub name: String,
    pub password: String, // printed as [FILTERED]
}
```

### What is not caught

- A value your code puts in a message on its own, `panic!("no user for {code}")`, when `code` is not the value of a filtered param or job argument. That includes one that was changed first, such as trimmed, decoded or lowercased.
- A filtered value shorter than 4 characters, unless the text has it between quotes; one of 4 to 7 characters inside a longer word. Removing those would garble the rest.
- What your code prints itself with `println!` or `dbg!`.
- The message of a panic hook you install after the app has booted: it gets the text as it was.
- A value after a name and a colon in running text, `tracing::info!("password: {password}")`, when it is not the value of a filtered param or job argument. `password=..`, `"password": ..` in JSON and the fields of a printed struct are filtered.
- An unquoted value in a line your code writes, when the filtered value of the request is too long to look for (more than 2 MB of them in one body, 64 KB in one multipart field) or its body is too broken to read. The text of an error is then left out altogether, and your own line is cut at its first quote.
- A path no route takes. `/passwords/<token>` is logged with the token filtered, because the route names that part; `/passwords/<token>/nope` is logged as it came, because nothing names it. Rails logs the path in clear in both cases, and filters only the query string.
- The same value in the path of the address a sign-in page sends people back to, `/session/new?return_to=/passwords/<token>`. The parameters in the query of such an address are filtered.

## 6. Verify

Start the app and confirm the shape you expect shows up:

```sh
cargo loco start
# ... watch stdout for lines in the format and level you set
```

If you enabled a file appender, tail the log directory:

```sh
tail -f ./logs/*.log
```

To confirm the filtering precedence, override it without touching the config file:

```sh
RUST_LOG=loco_rs=trace cargo loco start
```

You should see much more verbose output than `logger.level` alone would produce — confirming `RUST_LOG` took precedence.

## Reference

- Every `logger:` YAML key, including all `file_appender` sub-keys: [Configuration reference § logger](/docs/reference/configuration#logger)

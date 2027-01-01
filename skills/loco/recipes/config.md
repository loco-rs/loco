# Config and settings

`config/<env>.yaml` → `ctx.config`. **No `std::env::var` in application code**,
ever. This is stricter than Rails on purpose: Loco config is typed and
declarative, so an ad-hoc env read bypasses the one place a setting is supposed
to be discoverable.

---

## The environments

```
config/
  development.yaml     the default for `cargo loco start`
  test.yaml            used by the test harness
  production.yaml
```

Selected by `LOCO_ENV`, else `RAILS_ENV`, else `RACK_ENV`, else `NODE_ENV` (`development` when none is set). A `<env>.local.yaml` beside
any of them is merged over it and is git-ignored — that is where a developer's
personal overrides go, not in the committed file.

## Your own settings

Anything the framework does not define goes under the free-form `settings:` key,
read as **one typed struct**, parsed **once**, validated **at boot**.

`config/development.yaml` (and the same keys in `test.yaml` and `production.yaml`):

```yaml
settings:
  support_email: '<%= get_env(name="SUPPORT_EMAIL", default="support@example.com") %>'
  trial_days: 14
```

```rust
// src/settings.rs — `loco new` ships this file with `support_email`
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct AppSettings {
    pub support_email: String,
    #[serde(default = "default_trial_days")]
    pub trial_days: u32,
}

const fn default_trial_days() -> u32 { 14 }
```

Validate it in `Hooks::after_context`, so a typo fails `cargo loco start`
instead of the first request that reads it (the starter already does this):

```rust
async fn after_context(ctx: AppContext) -> Result<AppContext> {
    ctx.settings::<AppSettings>()?;   // error names the type and the bad field
    Ok(ctx)
}
```

Then read it where you need it — every read after the first is an `Arc` clone:

```rust
// a handler
async fn show(Settings(settings): Settings<AppSettings>) -> Result<Response> {
    format::text(&settings.support_email)
}
```

```rust
// a mailer, worker, task, or model method holding `&AppContext`
let settings = ctx.settings::<AppSettings>()?;
```

`Settings<T>` and `ctx.settings::<T>()` share one cache, keyed by `T`. A missing
`settings:` block reads as an empty map, so it fails only if `T` has a required
field.

`config.settings::<T>()` is for code that has a `Config` and no context yet. It
reads the whole block on every call, so with a `ctx` use `ctx.settings`.

A handler whose only extractors are `Settings`, `Service` or `Db` gives
`#[debug_handler]` no `State` to infer the state type from; write
`#[debug_handler(state = AppContext)]`.

## Services: `Service<T>`

Something built once at boot and shared by handlers (an API client, a pricing
engine) goes in `ctx.shared_store`, registered in `after_context` and read with
`Service<T>`:

```rust
// src/services/pricing.rs
use loco_rs::prelude::*;

use crate::settings::AppSettings;

pub struct Pricing {
    trial_days: u32,
}

impl Pricing {
    pub fn new(ctx: &AppContext) -> Result<Self> {
        Ok(Self { trial_days: ctx.settings::<AppSettings>()?.trial_days })
    }

    pub fn quote(&self) -> serde_json::Value {
        data!({ "trial_days": self.trial_days })
    }
}
```

```rust
use std::sync::Arc;

// src/app.rs, in `impl Hooks for App`
async fn after_context(ctx: AppContext) -> Result<AppContext> {
    ctx.settings::<AppSettings>()?;
    ctx.shared_store.insert(Arc::new(Pricing::new(&ctx)?));
    Ok(ctx)
}
```

```rust
use std::sync::Arc;

#[debug_handler(state = AppContext)]
pub async fn quote(Service(pricing): Service<Arc<Pricing>>) -> Result<Response> {
    format::json(pricing.quote())
}
```

Register an `Arc<Svc>`: the extractor clones the value per request. A service
that was never registered is a 500 whose log line names the missing type.

## Secrets

Secrets belong in config too — via interpolation (`get_env`, or `credential` for
the encrypted credentials), not via a direct env read in your code:

```yaml
database:
  uri: <%= get_env(name="DATABASE_URL", default="sqlite://dev.sqlite?mode=rwc") %>

settings:
  stripe_key: '<%= get_env(name="STRIPE_KEY") %>'
  support_email: '<%= get_env(name="SUPPORT_EMAIL", default="") %>'
```

The template function is evaluated when config loads. Your code still just reads
`ctx.config`, so there is exactly one place that knows a value came from the
environment. `get_env` without a `default` fails loudly at boot if the variable
is unset — which is what you want for a required secret. Every missing one is
reported in the same error (see below).

`<%= ... %>` is the config delimiter. Tera's `{{ ... }}` is
deprecated, prints a warning at boot, and is removed in 3.0.

**Quote every templated string under `settings:`: `key: '<%= get_env(...) %>'`.**
The template renders first and YAML parses the result, so an empty value
(`default=""`, or an env var set to empty) leaves `key:` with nothing after
it, which YAML reads as `null`. A `String` field then fails to load with
`invalid type: null, expected a string`, and a value such as `1234`, `true` or
`1e3` turns into a number or a bool. Single quotes keep it a string; use them
because the template already uses double quotes inside. Numbers and booleans the
framework reads (`port`, `max_connections`, `enable_logging`) stay unquoted.
A value containing `: ` or ` #` needs the quotes too.

An empty `default=""` on a secret is usually wrong in `production.yaml`: it
boots with an empty secret instead of refusing to. Leave the default off there.

**Never commit a real secret to `config/production.yaml`.** Interpolate it.

## `.env` files: what to know

- The overlay is loaded once per process (`OnceLock`): the first environment
  loaded wins, later loads are ignored.
- A real process variable always beats a `.env` value, including for
  `LOCO_ENV`/`RAILS_ENV`/`RACK_ENV`/`NODE_ENV` themselves.
- `RAILS_LOG_LEVEL` and `RAILS_MAX_THREADS` stand in for `LOG_LEVEL` and
  `DB_MAX_CONNECTIONS` in a new app's config. `SECRET_KEY_BASE` is not read: set
  `SESSION_SECRET`. `doctor` names a Rails variable that is set and not read.
- `${VAR}` substitution inside a `.env` file does not cross files.
- Only `Environment::Production` skips `.env` files by default;
  `Environment::Any("prod")` is not treated as production, so name it
  `production`.

## `.env` files

Outside production, Loco reads these from the app directory at boot, later
files winning:

```text
.env                      shared local defaults
.env.development          per-environment (.env.test, ...)
.env.development.local    your personal overrides
```

They feed `get_env` in every `config/*.yaml`. **The real environment always
wins**, and production skips the files entirely unless `LOCO_DOTENV=1` is set in
the real environment. `loco new` writes `.env.example` (the variables
`production.yaml` requires) and gitignores every other `.env` file.
`cargo loco doctor` lists the files it loaded and warns when `.env` is not
gitignored.

The values are **not** visible to `std::env::var`. That is deliberate: your code
reads config, and config reads the environment. A value set in `.env` (even an
empty one) beats the `default=` of the same `get_env`.

## Missing environment variables fail boot once

Every `get_env` without a `default=` whose variable is unset is collected, and
boot fails with all of them in one error (`Error::MissingEnvVars`):

```text
config/production.yaml references environment variables that are not set:
  DATABASE_URL, JWT_SECRET, REDIS_URL
Set them, give `get_env` a `default=`, or add them to .env (non-production only).
```

## Unknown keys and unsafe secrets fail boot

A key Loco does not know is an error in every environment; the message names the
closest valid key. The app's own values go under `settings:`, which is free-form.

Production does not start with a missing, short (under 32 characters),
placeholder (`changeme`, `TODO`, characters in order) or development `auth.session.secret` or `auth.jwt.secret` (the JWT
one only when the app uses JWT), nor with an empty or unreadable
`server.hosts`, or a `server.host` that names no single public host. Generate a secret with `openssl rand -hex 64`.

`cargo loco config show` prints the merged config with the secrets as
`[secret]`.

## Reaching config from each place

| Where | How |
|---|---|
| handler | `Settings(s): Settings<AppSettings>`; framework config via `State(ctx)` → `ctx.config` |
| model method | take `&AppContext` rather than `&Db` when you need config |
| job | `ctx.settings::<AppSettings>()?` / `ctx.config` |
| task | the `AppContext` argument to `run` |
| mailer | the `&ctx` it is called with |

If a model method needs one setting, prefer passing the value in as an argument
over threading `AppContext` everywhere — the model stays testable and the
handler keeps the knowledge of where settings come from.

## Hosts, log filtering, encryption key

- `server.hosts`: the hosts the app answers for. Without it, production
  checks the host in `server.host` and development allows local names and IP
  addresses; `["*"]` accepts any (`middleware.md`).
- `logger.filter_parameters`: a value whose name contains one of these parts is
  logged as `[FILTERED]`. It replaces the default list
  (`passw, email, secret, token, _key, crypt, salt, certificate, otp, ssn, cvv, cvc, card_number, apikey`).
  `#[encrypts]` columns are added by themselves. It also
  covers panic text, database errors, literals in raw SQL and `cargo loco jobs`; derive `FilteredDebug`
  instead of `Debug` on a params type.
- `LOCO_MASTER_KEY` (environment, not YAML): opens the encrypted credentials, and
  keys `#[encrypts]` columns when the credentials have no `active_record_encryption`
  (`model-and-migration.md`).
- `server.timeouts` (`headers`, `body`, `idle`, `write`, in ms, `0` = off): how
  long the server waits for a client. Not a limit on your handler; streams and
  websockets may be quiet.
- `server.max_connections`: open connections at once; none without it.
- `server.max_page_size` (100): the largest `page_size` a request gets.
- `shutdown_timeout` (25000 ms, top level): for requests and jobs in progress
  after the shutdown signal. Keep it below the platform's kill time.

## A missing block is seldom an error

`logger`, `server` and, with a database feature, `database` are required. So is
`queue` with `workers.mode: BackgroundQueue`, the mode of an app without a
`workers` block. Other sections you never write do not fail — they fall back to
a default. On SQLite, Loco sets production PRAGMAs (WAL, `busy_timeout`, `foreign_keys`, ...)
on every pooled connection; extend or override them with
`database.sqlite.pragmas:` (and `queue.pragmas:` for the SQLite queue), not
`run_on_start`, which reaches only one connection. `cache:` is one to know: `loco new` writes a
`cache:` block, but without one `ctx.cache` is a `Null` cache, where every read
misses and every write returns an error. See `recipes/cache.md`.

The general rule: if a subsystem "isn't working" and nothing is logged, check
that its block exists in the `config/<env>.yaml` for the environment you are
actually running — including `config/test.yaml`.

## Error responses: `errors:`

```yaml
errors:
  # unprocessable_entity: 422 with { error, description, errors: { field: [messages] } }
  # unprocessable_entity is the default; bad_request (alias legacy): 400 with the 1.x body
  validation_response: unprocessable_entity
```

This picks the status and body of every failed validation: `Valid` /
`ValidWith` rejections and a model's failed `#[validate(..)]` rules alike. `loco new` writes
`unprocessable_entity` into all three environments; an app upgraded from 1.x
has no block and answers `422` too, until it sets `bad_request`. Set it the same in
`test.yaml` as in production, or request tests assert a status production
does not send. See `recipes/endpoint.md`, "What the caller gets".

### `errors.pages`

```yaml
errors:
  pages: true   # the default; `false` always answers with JSON
```

On by default, and it does nothing unless `assets/views/errors/<status>.html`
exists, so an API app is unaffected. A browser's error then gets that page;
JSON clients never do. See `recipes/endpoint.md`, "HTML error pages".

## Rules

- No `std::env::var` in application code. If you are about to write it, the
  value belongs in `settings:` with `get_env` interpolation.
- Every environment that needs a setting must define it. A key present only in
  `development.yaml` is a production boot failure or a silent default.
- Config is typed at the edge — one `AppSettings` struct, validated in
  `after_context`, read with `Settings<T>` / `ctx.settings::<T>()`.
- `test.yaml` matters. A setting your tests need must be there too, or the
  request tests fail in a way that looks like a code bug.

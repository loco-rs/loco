---
title: Configuration
description: "Exhaustive reference for every YAML key in a Loco app's config file: loading precedence, environment resolution, and every sub-config struct."
sidebar:
  order: 1
---

This page is a dictionary of every key Loco's configuration loader understands. It documents `struct Config` (`src/config/mod.rs`) and its sub-structs (`src/config/{auth,server,database,logger,mailer,notifications,queue,cache,storage,webhooks,errors}.rs`). For how the file is found, rendered and merged, see [The configuration model](/docs/explanation/configuration-model).

## Loading & precedence

- Default config folder: `config/` (`Config::new`, `src/config/mod.rs`). Override with the `LOCO_CONFIG_FOLDER` env var (read by `Environment::load`, `src/environment.rs`).
- `Config::from_folder(env, path)` loads **both** `{path}/{env}.yaml` and `{path}/{env}.local.yaml` when they exist and **deep-merges** them, with the `.local.yaml` side winning key by key (`merge_yaml`). The merge recurses through mappings, so a local file only has to restate the keys it overrides; anything that is not a mapping — a scalar or a sequence — is replaced wholesale rather than combined. When only one of the two files exists, that file is used on its own. The loaded path is reported as `"{base} (merged with {local})"` when both were read.

  If neither exists, loading fails with `Error::Message("no configuration file found in folder: ...")`.
- Before parsing, the entire YAML file is rendered as a template (`src/config/template.rs`). Config files use the YAML-safe `<%= expr %>` / `<% stmt %>` / `<%# comment %>` delimiters — `<` is not a YAML indicator character, so a templated value like `port: <%= get_env(name="PORT", default="5150") %>` is still valid, unmangled YAML before it's ever rendered. Under the hood these are translated into Tera's native `{{ }}`/`{% %}`/`{# #}` delimiters (`to_tera_syntax`) and then rendered by `render_string` (`src/tera.rs`), which builds a bare Tera instance and registers Loco's own functions on it. It cannot use `Tera::one_off`, because that renders with only Tera's built-ins — and `get_env(name=.., default=..)`, used throughout the shipped config files, is **not** one of them: Tera 1 shipped it, Tera 2 dropped it, and Loco now registers its own. Tera's native `{{ }}`/`{% %}` delimiters still render for backward compatibility, but they are deprecated (they are YAML flow-mapping syntax, not a plain scalar, so a YAML formatter can rewrite and break them — see [The configuration model](/docs/explanation/configuration-model#the-yaml-is-templated-first-a-config-file-second)) and print a warning to stderr when used.
- `get_env` reads the process environment first, then the `.env` files (`.env`, `.env.<env>`, `.env.<env>.local`, later ones winning). Production skips those files unless `LOCO_DOTENV=1` is set. Every variable that is not set and has no `default` is named in one error (`Error::MissingEnvVars`).
- An unknown key is an error, in every environment: the message names the key, its path and the closest valid name. Free-form are `settings`, the app's own `initializers`, and maps whose names you choose (jobs, webhooks, providers, headers, SQLite pragmas, the `authorize_params` of an OAuth provider). A header or a parameter that is close to a well-known one is taken for a misspelling.
- A value from `get_env` or `credential` that is only digits, or `true`, still fills a string setting such as a password. Errors never quote a value that came from a variable or a credential.
- In production the app does not start with an unsafe [secret](#authsession-and-authoauth) or without [`server.hosts`](#server) when `server.host` names no public host.
- To see the result, run `cargo loco config show`. Secrets print as `[secret]`; see [Encrypted credentials](/docs/reference/credentials#seeing-the-config-without-the-secrets).
- `Config` implements `Display` by dumping itself back to YAML, with secrets masked in the same way.
- `Config::get_jwt_config(&self) -> Result<&JWT>` returns an error if `auth` or `auth.jwt` is absent.

### Environment resolution

`environment::resolve_from_env()` picks the active environment name with this precedence:

1. `LOCO_ENV`
2. `RAILS_ENV`
3. `RACK_ENV`
4. `NODE_ENV`
5. fallback: `"development"` (`DEFAULT_ENVIRONMENT`)

All four are looked up in the process environment first, then in the base `.env` file. `cargo loco -e <name>` overrides them.

## Top-level `Config`

`struct Config` — `src/config/mod.rs`. Every field is a top-level YAML key.

| Key | Type | Required? | Notes |
|---|---|---|---|
| `logger` | [`Logger`](#logger) | required | |
| `server` | [`Server`](#server) | required | |
| `database` | [`Database`](#database) | required, only with a database feature (`sqlite` or `postgres`) | An app built without one refuses the block |
| `cache` | [`CacheConfig`](#cache) | optional — `#[serde(default)]`, defaults to `Null` | |
| `storage` | [`StorageConfig`](#storage) | optional — `#[serde(default)]`, defaults to `Null` | |
| `queue` | `Option<`[`QueueConfig`](#queue)`>` | required when `workers.mode` is `BackgroundQueue` | |
| `auth` | `Option<`[`Auth`](#auth)`>` | optional | |
| `workers` | [`Workers`](#workers) | optional — `#[serde(default)]` | |
| `mailer` | `Option<`[`Mailer`](#mailer)`>` | optional | |
| `notifications` | `Option<Notifications>` | optional — `#[serde(default)]` | `notifications.rs`; Slack, webhook and email defaults plus `max_retries`, `retry_backoff_secs`, `timeout_secs`, `stub` (record instead of send, for tests), and `outbound` (`allow_private`, `allow`: which non-public addresses Slack and webhook deliveries may reach; refused by default). See [Send notifications](/docs/how-to/send-notifications#4-configure-the-channels) and [Private addresses are refused](/docs/how-to/send-notifications#private-addresses-are-refused) |
| `webhooks` | `BTreeMap<String, `[`Webhook`](#webhooks)`>` | optional — `#[serde(default)]`, empty | `webhooks.rs`; signing secrets for incoming webhooks, keyed by source name |
| `initializers` | `Option<Initializers>` (= `Option<BTreeMap<String, serde_json::Value>>`) | optional | See [below](#initializers-settings-scheduler) |
| `settings` | `Option<serde_json::Value>` | optional — `#[serde(default)]` | Free-form app settings; see [below](#initializers-settings-scheduler) |
| `shutdown_timeout` | `u64` (milliseconds) | optional, default `25000` | How long the process may take to stop after the shutdown signal; see [`shutdown_timeout`](#shutdown_timeout) |
| `scheduler` | `Option<scheduler::Config>` | optional | See [Schedule recurring jobs](/docs/how-to/schedule-jobs) |
| `errors` | [`Errors`](#errors) | optional — `#[serde(default)]` | How a failed request is answered and where errors are reported |

## `auth`

`struct Auth` — `src/config/auth.rs`.

```yaml
auth:
  strategies: [session]     # optional, default [session]
  jwt:
    location:              # optional, default: Bearer
      from: Bearer          # or: {from: Query, name: <string>} / {from: Cookie, name: <string>}
    secret: <base64 secret> # required — must be valid base64
    expiration: 604800      # required, u64 seconds (e.g. 7 days)
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `auth.strategies` | `Option<Vec<AuthStrategy>>` | optional, default `[session]` | How a request may say who it is, tried in order: `session` (the cookie), `jwt` (a token at `auth.jwt.location`), `api_key` (`Authorization: Bearer`). `CurrentUser` and `RequireAuthentication` read it |
| `auth.jwt` | `Option<JWT>` | optional | |
| `auth.jwt.location` | `Option<JWTLocationConfig>` | optional, default: `Bearer` | See below |
| `auth.jwt.secret` | `String` | required | **Must be valid base64**, which is decoded into the HMAC key; production does not start with a non-base64 string; elsewhere it fails when a token is generated or validated. Production also refuses the same secrets as for `auth.session.secret` |
| `auth.jwt.expiration` | `u64` (seconds) | required | |

`JWTLocationConfig` accepts either form:
- `Single(JWTLocation)` — a single location map
- `Multiple(Vec<JWTLocation>)` — a YAML list of location maps, tried in order until one yields a token

`#[serde(untagged)]` applies to `Serialize` only. `Deserialize` is hand-written and dispatches on the input's shape — a map is a single location, a sequence is a fallback list — so a malformed entry reports the actual reason (a wrong-case `from: cookie`, a `Cookie` missing its `name`) instead of an untagged enum's opaque "did not match any variant".

`JWTLocation` (`#[serde(tag = "from")]`):

| Variant | YAML shape | Notes |
|---|---|---|
| `Bearer` | `from: Bearer` | reads the `Authorization: Bearer <token>` header |
| `Query { name }` | `from: Query`<br>`name: <string>` | reads a query-string parameter |
| `Cookie { name }` | `from: Cookie`<br>`name: <string>` | reads a cookie |

Related, not YAML-configurable: default signing algorithm is **HS512** (`JWT_ALGORITHM`, `src/auth/jwt.rs`), not a config key. `JWT::algorithm(..)` changes it for a signer built in Rust; the `jwt` strategy accepts HS512 only.

### `auth.session` and `auth.oauth`

Read with the `auth` (`session`) and `oauth` features (`SessionConfig`, `OAuthConfig`, `OAuthProviderConfig` in `src/config/auth.rs`). See [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in).

```yaml
auth:
  session:
    secret: <%= get_env(name="SESSION_SECRET") %>
    cookie_name: loco_session   # optional
    max_age: 2592000            # optional, seconds (cookie store only)
    secure: true                # optional, default: on in production or with an https:// host
    sign_in_path: /login        # optional
    return_to_param: return_to  # optional
    navigational_formats: [html] # optional
    store: cookie               # cookie | database | redis
    ttl: 86400                  # optional, seconds; database or redis
    remember_for: 1209600       # optional, seconds; needs database or redis
  oauth:
    base_url: https://app.example.com
    after_sign_in_path: /
    after_sign_out_path: /
    failure_path: /login
    origin_param: return_to     # optional
    state_cookie_name: loco_oauth_state # optional
    providers:
      github:
        client_id: <%= get_env(name="GITHUB_CLIENT_ID") %>
        client_secret: <%= get_env(name="GITHUB_CLIENT_SECRET") %>
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `auth.session.secret` | `Option<String>` | required in production | Keys every signed and encrypted cookie (SHA-512-derived). Unset in development/test means a public default and a warning. Production does not start when it is missing, shorter than 32 characters, one of the common placeholders (`changeme`, `TODO`, `replace-with-…`, `$(openssl …)`, `<your secret>`), made of a few repeated characters or of characters in order, or the secret of the development or test config. The check cannot know every guessable text, such as a sentence of your own; `doctor` reports the same. Generate one with `openssl rand -hex 64` |
| `auth.session.cookie_name` | `Option<String>` | optional, default `loco_session` | |
| `auth.session.max_age` | `Option<u64>` | optional, default 30 days | Cookie store only: the cookie `Max-Age` and the server-enforced expiry inside the signed value. Server-side stores use `ttl`, and their session cookie has no `Max-Age` |
| `auth.session.ttl` | `Option<u64>` | optional, default 1 day | Server-side stores only: how long an idle session lives, in seconds, at least 1. A request starts it anew when less than half of it is left |
| `auth.session.secure` | `Option<bool>` | optional | Default: on in production, and wherever `server.host` starts with `https://`. `false` turns it off, for a production app served over plain HTTP, and production logs a warning at start |
| `auth.session.sign_in_path` | `Option<String>` | optional | Where `CurrentUser` redirects signed-out navigational requests (`?return_to=` appended); without it they get `401` |
| `auth.session.return_to_param` | `Option<String>` | optional, default `return_to` | The query parameter that redirect adds. Also the default of `auth.oauth.origin_param` |
| `auth.session.navigational_formats` | `Option<Vec<String>>` | optional, default `[html]` | `Accept` types that get the redirect rather than `401`: `html`, `turbo_stream`, `json`, `xml`, `"*/*"` (also matches a missing `Accept`), `any` (every request) or a media type. Devise's setting of the same name |
| `auth.session.store` | `cookie` \| `database` \| `redis` | optional, default `cookie` | `cookie`: the signed cookie holds the session. `database`: a `loco_sessions` table (Postgres and SQLite, created on first use); `redis`: keys with a TTL. Both server-side stores put only a random id in the cookie, and what they store cannot be used to sign in. See [Server-side sessions and remember me](/docs/how-to/oauth-sign-in#server-side-sessions-and-remember-me) |
| `auth.session.remember_for` | `Option<u64>` | optional, default 14 days | Lifetime of a remember-me series, in seconds. Fixed from the sign-in; rotation does not extend it. Unset, it is 14 days, or `ttl` plus one day when `ttl` is 13 days or more. Setting it with `store: cookie`, to no more than `ttl`, or over 400 days is a boot error |
| `auth.session.remember_cookie_name` | `Option<String>` | optional, default `loco_remember` | Must differ from `cookie_name` |
| `auth.session.redis_uri` | `Option<String>` | optional | Redis for `store: redis`; default is the `cache` Redis URI |
| `auth.oauth.base_url` | `Option<String>` | optional | Public origin for callback URLs; default `server.full_url()` |
| `auth.oauth.after_sign_in_path` | `Option<String>` | optional, default `/` | Used when neither `return_to` nor `SignIn::redirect_to` is set. Wins over the `Referer` |
| `auth.oauth.after_sign_out_path` | `Option<String>` | optional, default `/` | |
| `auth.oauth.failure_path` | `Option<String>` | optional | Default failure handler redirects here with `?error=&provider=`; without it, a minimal `401` page |
| `auth.oauth.origin_param` | `Option<String>` | optional, default `auth.session.return_to_param` | Query parameter of `/auth/{provider}` naming where to land after sign-in; same-site paths only; not `remember`. Without it, a same-site `Referer` is used when nothing else names a landing page |
| `auth.oauth.state_cookie_name` | `Option<String>` | optional, default `loco_oauth_state` | Prefix of the encrypted state cookie; `_<provider>` is appended |
| `auth.oauth.providers.<name>` | `OAuthProviderConfig` | at least one | `strategy` (`github`/`google`/`generic`; inferred from the name for `github`/`google`), `client_id`, `client_secret`, `scopes`, `base_url`, `api_url`, `authorize_url`, `token_url`, `userinfo_url`, `emails_url`, `redirect_uri`, `authorize_params` (map), `pkce` (default `true`), `token_auth` (`post`/`basic`) |

## `server`

`struct Server` — `src/config/server.rs`.

```yaml
server:
  binding: localhost     # optional, default "localhost"
  port: 5150             # required
  host: http://localhost # required
  ident: <string>        # optional — replaces `loco.rs` in the `X-Powered-By` response header
  hosts: [example.com]   # optional — the hosts the app answers for
  csp:                   # optional — Content-Security-Policy
    default_src: [self, https]
  timeouts:              # optional, milliseconds, 0 turns one off
    headers: 30000
    body: 30000
    idle: 65000
    write: 60000
  max_connections: 10000 # optional, default: no limit
  max_page_size: 100     # optional, default 100
  middlewares: {}        # optional, default {} — see the middleware catalog reference
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `server.binding` | `String` | optional — `#[serde(default = "default_binding")]` → `"localhost"` | The address to listen on |
| `server.port` | `i32` | required | The port to listen on |
| `server.host` | `String` | required | The app's public URL with its scheme, such as `https://example.com`: links in mails and from `url_for` start with it. Without a scheme the app logs a warning at start |
| `server.ident` | `Option<String>` | optional | The value of the `X-Powered-By` header, `loco.rs` when unset. `""` sends no header |
| `server.hosts` | `Option<Vec<String>>` | optional | Rails' `config.hosts`: `example.com`, `.example.com` (with subdomains), an address or range such as `10.0.0.0/8`, or `*`. Another host gets `403`. Without it, production allows the host in `server.host`, and does not start when that is no public host; development allows `localhost`, `.localhost`, `.test`, every IP address and the host in `server.host`; other environments allow any. `["*"]` turns the check off, with a warning in production, where an empty list does not start. See [`host_authorization`](/docs/reference/middleware#host_authorization) |
| `server.csp` | `Option<ContentSecurityPolicy>` | optional | No header without it. See [`content_security_policy`](/docs/reference/middleware#content_security_policy) for the directives |
| `server.timeouts.headers` | `u64` (milliseconds) | optional, default `30000` | For the complete headers of a request, from the first byte or from the opening of the connection |
| `server.timeouts.body` | `u64` (milliseconds) | optional, default `30000` | For the next piece of a request body. It starts again with every piece, so a slow upload that makes progress is not cut off. After it, reading the body fails in the handler |
| `server.timeouts.idle` | `u64` (milliseconds) | optional, default `65000` | For the next request on a connection that is kept open. Set it higher than the idle time of a load balancer in front of the app, or the balancer sends requests on connections that are just closing |
| `server.timeouts.write` | `u64` (milliseconds) | optional, default `60000` | For the client to take more of a response. It starts again whenever the client takes some |
| `server.max_connections` | `Option<usize>` | optional, default no limit | The most connections open at once, websockets included. One more waits, unanswered, until another closes. Without it (or with `0`) the operating system's limit on open files is the only one |
| `server.max_page_size` | `u64` | optional, default `100` | The largest `page_size` a request can ask for through `PaginationQuery`; `0` allows any. See [Paginate query results](/docs/how-to/paginate#the-largest-page) |
| `server.middlewares` | `middleware::Config` | optional — `#[serde(default)]` | See the [middleware catalog](/docs/reference/middleware) for every middleware's keys |
| `server.middlewares.respond_to` | `Option<respond_to::Config>` | optional, disabled by default | `enable`, `extension` (default `false`), `prefix`, `sign_in_path`. Serves routes as JSON at `<path>.json` and under `prefix`; see [Respond in multiple formats](/docs/how-to/respond-formats) |

The timeouts are about waiting for the client. They do not limit how long the app takes to answer (that is the [`timeout_request`](/docs/reference/middleware#7-timeout_request) middleware), so a stream or server-sent events may be quiet for as long as they like, and a websocket has no limit once it is open. They, and `max_connections`, belong to the default `Hooks::serve`; an app that overrides it has its own.

A request can have 100 headers, and gets `431` with more. A body can have 2 MB unless [`limit_payload`](/docs/reference/middleware#1-limit_payload) says otherwise.

HTTP/2 is off by default, as it is in axum. Turn on Loco's `http2` feature if a proxy in front of the app speaks unencrypted HTTP/2 to it.

Forgery protection is one of those middlewares, on by default in an app with `auth.session`:

```yaml
server:
  middlewares:
    forgery_protection:
      enable: true       # optional, default true
      mode: header       # header (default) | token (needs the `auth` feature)
      exempt: []         # path prefixes never checked; each starts with `/` and is longer than that
      trusted_origins: [] # extra origins allowed to post
```

See the middleware catalog (`forgery_protection`) for the token-mode keys.

`Server::full_url() -> String` returns `server.host`, the app's public URL, as written (without a trailing slash). Only a plain-HTTP loopback host that names no port (`http://localhost`) gets `:{port}` added.

## `shutdown_timeout`

```yaml
shutdown_timeout: 25000   # optional, milliseconds, default 25000
```

One limit for the whole process, counted from the shutdown signal (`SIGTERM` or Ctrl+C):

- The server takes no new connections. Connections with no request in progress, or with half a request, are closed.
- Requests and background jobs in progress go on, both at the same time, until they finish or the limit passes.
- What is left at the limit is cut off. Each request is logged as a warning with its method and path. Jobs go back to the queue, which can take a few seconds more.
- The exit status is 0 in both cases.

Keep it about 5 seconds below the time your platform waits before it kills the process. Kubernetes waits 30 seconds. `docker stop` waits 10, so with Docker raise that time or lower this setting, see [stopping a worker](/docs/how-to/choose-queue-backend#stopping-a-worker). `0` cuts everything off at once, and so does a second signal.

## `workers`

`struct Workers` — `src/config/server.rs`.

```yaml
workers:
  mode: BackgroundQueue  # required within block; BackgroundQueue without the block
  max_concurrent_jobs: 20 # optional, BackgroundAsync only
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `workers.mode` | `WorkerMode` | required within block | `BackgroundQueue` when there is no `workers` block. See below |
| `workers.max_concurrent_jobs` | `NonZeroUsize` | optional, default 5 for each processor | how many `BackgroundAsync` jobs run at once in one process; the others wait their turn in the order they were queued. The other modes ignore it: a queue has its own `num_workers`. `0` stops the app at boot |

`WorkerMode`:

| Variant | Default? | Notes |
|---|---|---|
| `BackgroundQueue` | yes | Workers run asynchronously via a queue backend. **Requires a configured `queue`**: without one the app does not start |
| `ForegroundBlocking` | no | Workers run in-process and block the caller until the task completes |
| `BackgroundAsync` | no | Workers run asynchronously in-process (async task, no external queue) |

## `database`

`struct Database` — `src/config/database.rs`. Only present and required with a database feature (`sqlite` or `postgres`).

```yaml
database:
  uri: postgres://root:12341234@localhost:5432/myapp_development  # required
  # replica_uri: postgres://... # optional, a read replica
  enable_logging: true       # required — SQL statement logging
  min_connections: 1         # required
  max_connections: 1         # required
  connect_timeout: 5000      # required, milliseconds
  idle_timeout: 300000          # required, milliseconds
  acquire_timeout: 5000      # optional, milliseconds; used in place of connect_timeout
  client_timeout: 35000      # optional, milliseconds, PostgreSQL only
  auto_migrate: true         # optional, default false
  dangerously_truncate: false # optional, default false
  dangerously_recreate: false # optional, default false
  run_on_start: <sql/pragma> # optional
  sqlite:                    # optional, SQLite only
    pragmas:
      synchronous: FULL      # PRAGMA name: value, merged over the defaults
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `database.uri` | `String` | required | E.g. `postgres://...` or `sqlite://db.sqlite?mode=rwc` |
| `database.replica_uri` | `Option<String>` | optional | A read replica of the same kind, with a pool of its own. Reads through `db.replica()` or `db.connected_to(Role::Reading)` go there; without it they go to `uri` |
| `database.enable_logging` | `bool` | required | Logs each SQL statement at `DEBUG` |
| `database.min_connections` | `u32` | required | The connections the pool keeps open |
| `database.max_connections` | `u32` | required | The most connections in the pool |
| `database.connect_timeout` | `u64` (ms) | required | How long one query waits for a connection. A request that runs several queries can wait this long for each, so a proxy's timeout has to be longer; new apps use `5000`, the five seconds of Rails' `checkout_timeout`. A server that refuses the connection, or whose host name is not found, fails the request and the `/_readiness` check at once; one that is starting up, has no connection left or cuts the login is tried again for this long. At start the app also waits for a server that is not there yet, for this long and at least five seconds. When it runs out the error says why: every connection was in use, or the server could not be reached, with its host, port and database name |
| `database.idle_timeout` | `u64` (ms) | required | How long a connection may be idle before it is closed |
| `database.acquire_timeout` | `Option<u64>` (ms) | optional | The same wait as `connect_timeout`, and used in its place when set |
| `database.client_timeout` | `Option<u64>` (ms) | optional | PostgreSQL only. How long the app waits for the answer to one statement before it gives the connection up. The server ends a statement after 30 seconds by itself; this is for a server or a network that says nothing at all, where a request would wait until TCP gives up, for many minutes. Set it above the longest statement you allow, migrations included |
| `database.auto_migrate` | `bool` | optional — `#[serde(default)]` | Default `false`. Runs pending migrations on boot; recommended for development, discouraged in production |
| `database.dangerously_truncate` | `bool` | optional — `#[serde(default)]` | Default `false`. Deletes row data on boot; typically used in `test`. Outside development and test each start logs a warning, and `doctor --environment production` fails |
| `database.dangerously_recreate` | `bool` | optional — `#[serde(default)]` | Default `false`. Drops the schema on boot and runs all migrations again, which deletes all data. Warns in the same way |
| `database.run_on_start` | `Option<String>` | optional | Arbitrary SQL statements executed once, on one connection, after the pool is up. Not a way to set per-connection SQLite PRAGMAs; use `database.sqlite.pragmas` |
| `database.sqlite.pragmas` | `Map<String, String>` | optional, default empty | SQLite only. Merged over Loco's defaults and applied to **every** connection of the pool: `journal_mode=WAL` (not for `:memory:`), `synchronous=NORMAL`, `busy_timeout=5000`, `foreign_keys=ON`, `journal_size_limit=67108864`, `mmap_size=134217728`, `cache_size=2000`. Names must be plain identifiers. See [Run SQLite in production](/docs/how-to/run-sqlite-in-production) |
| `database.strict_loading_by_default` | `bool` | optional, default `false` | Reading the rows of an association lazily is an error. Set it the same in development and test. See [Relate models](/docs/how-to/model-associations) |
| `database.query_log_tags` | `bool` | optional, default `false` | Ends each statement with a comment naming the action or job that sent it. See [See what a request did](/docs/how-to/see-what-a-request-did) |
| `database.query_log_request_id` | `bool` | optional, default `false` | Adds the request's id to that comment. Each statement's text is then new, so the database keeps no prepared statements |
| `database.session_pooler` | `bool` | optional, default `false` | PostgreSQL behind PgBouncer with `pool_mode = session`. Never set it for transaction mode. See [Behind PgBouncer](/docs/how-to/deploy#behind-pgbouncer) |

Note: the `db_min_conn()=1` / `db_max_conn()=20` / `db_connect_timeout()=5000` / `db_idle_timeout()=300000` helper functions in `database.rs` are **not** defaults for `Database` itself (whose numeric fields have no `#[serde(default)]` and are required) — they are reused as the `#[serde(default = ...)]` values for the Postgres/Sqlite [`queue`](#queue) configs below.

## `logger`

`struct Logger` — `src/config/logger.rs`.

```yaml
logger:
  enable: true            # required
  pretty_backtrace: false # optional, default false
  level: debug            # optional, default info — off|trace|debug|info|warn|error
  format: compact         # optional, default compact — compact|pretty|json|rails
  override_filter: <str>  # optional — EnvFilter directive string
  spans: false            # optional, default false — see below
  filter_parameters: [passw, token] # optional — see below
  file_appender:          # optional
    enable: true           # required within block
    non_blocking: false    # optional, default false, within block
    level: info            # required within block
    format: json           # required within block
    rotation: daily        # required within block — minutely|hourly|daily|never
    dir: ./logs            # optional, default "./logs"
    filename_prefix: <s>   # optional
    filename_suffix: <s>   # optional
    max_log_files: 7       # required within block
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `logger.enable` | `bool` | required | Writes the log to stdout |
| `logger.pretty_backtrace` | `bool` | optional — `#[serde(default)]` | When `true`, captures backtraces of errors and panics as `RUST_BACKTRACE=1` does, without setting the variable (development-friendly); turn off in performance-sensitive production deployments |
| `logger.level` | `logger::LogLevel` | optional, default `info` | Variants: `off`, `trace`, `debug`, `info`, `warn`, `error` |
| `logger.format` | `logger::Format` | optional, default `compact` | Variants: `compact`, `pretty`, `json`, `rails` (one block per request with its SQL; `json` writes the same as one object per line) |
| `logger.override_filter` | `Option<String>` | optional | A `tracing-subscriber` `EnvFilter` directive string, used in place of Loco's own filter. `RUST_LOG` wins over it |
| `logger.spans` | `bool` | optional, default `false` | Turns on the `process_action.controller`, `sql.orm` and `deliver.mailer` spans, for an exporter added with `Hooks::log_layers`. `format: rails` always has them on. See [See what a request did](/docs/how-to/see-what-a-request-did) |
| `logger.filter_parameters` | `Option<Vec<String>>` | optional | A value whose name contains one of these parts is logged as `[FILTERED]`. Replaces the default: `passw`, `email`, `secret`, `token`, `_key`, `crypt`, `salt`, `certificate`, `otp`, `ssn`, `cvv`, `cvc`, `card_number`, `apikey`. `#[encrypts]` column names are added. Also applies to panic text, database errors and `cargo loco jobs`. See [Configure logging](/docs/how-to/configure-logging#5-filter-secrets-out-of-the-log) |
| `logger.file_appender` | `Option<LoggerFileAppender>` | optional | Writes the log to files too |
| `logger.file_appender.enable` | `bool` | required within block | |
| `logger.file_appender.non_blocking` | `bool` | optional — `#[serde(default)]` | Default `false` |
| `logger.file_appender.level` | `logger::LogLevel` | required within block | The level of the files, whatever `logger.level` is. `RUST_LOG` and `logger.override_filter` are used in place of both |
| `logger.file_appender.format` | `logger::Format` | required within block | |
| `logger.file_appender.rotation` | `logger::Rotation` | required within block | Variants: `minutely`, `hourly`, `daily`, `never` |
| `logger.file_appender.dir` | `Option<String>` | optional, defaults to `"./logs"` when unset | |
| `logger.file_appender.filename_prefix` | `Option<String>` | optional | |
| `logger.file_appender.filename_suffix` | `Option<String>` | optional | |
| `logger.file_appender.max_log_files` | `usize` | required within block | |

## `mailer`

`struct Mailer` — `src/config/mailer.rs`.

```yaml
# development: send to a local mail catcher such as Mailpit
mailer:
  stub: false          # optional, default false
  smtp:
    enable: true       # required
    host: localhost    # required
    port: 1025         # required
    tls: none          # a local catcher has no TLS
```

```yaml
# production: implicit TLS on port 465 (SMTPS)
mailer:
  smtp:
    enable: true
    host: smtp.example.com
    port: 465
    tls: implicit       # starttls (default), implicit or none
    auth:
      user: postmaster@mg.example.com
      password: "<%= get_env(name='SMTP_PASSWORD') %>"
    hello_name: <string> # optional — EHLO client id
  defaults:              # optional — what every mail starts from
    from: Blog <notify@blog.example>
    reply_to: support@blog.example
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `mailer.stub` | `bool` | optional — `#[serde(default)]` | Default `false`. When `true`, mail is captured rather than sent |
| `mailer.smtp` | `Option<SmtpMailer>` | optional | |
| `mailer.smtp.enable` | `bool` | required | |
| `mailer.smtp.host` | `String` | required | |
| `mailer.smtp.port` | `u16` | required | |
| `mailer.smtp.tls` | `Option<MailerTls>` | optional | Default `starttls`: connects in cleartext, then upgrades (port 587); a server that does not offer the upgrade is refused. `implicit`: TLS from the first byte (SMTPS, port 465). `none`: cleartext |
| `mailer.smtp.secure` | `Option<bool>` | deprecated, removed in 3.0 | Write `tls`. `true` is `tls: starttls`, `false` is `tls: none`. `tls` wins when both are set |
| `mailer.smtp.auth` | `Option<MailerAuth>` | optional | |
| `mailer.smtp.auth.user` | `String` | required within block | |
| `mailer.smtp.auth.password` | `String` | required within block | |
| `mailer.smtp.hello_name` | `Option<String>` | optional | `EHLO` client identifier, sent instead of the hostname |
| `mailer.defaults` | `MailerDefaults` | optional | What every mail starts from; a mailer's `defaults()` and the call are applied on top. Keys, all optional: `from`, `reply_to`, `cc` and `bcc` (lists), `headers` (a map), `layout` (a name, or `false` for none; default `mailer`) |

## `queue`

`enum QueueConfig` — `src/config/queue.rs`, `#[serde(tag = "kind")]` with variants `Redis`, `Postgres`, `Sqlite`.

```yaml
# kind: Redis
queue:
  kind: Redis
  uri: redis://127.0.0.1                # required
  dangerously_flush: false              # optional, default false
  queues: [high, low]                   # optional — priority order, first = most important
  num_workers: 2                        # optional, default 2
  # process:                            # optional — workers that die or stop
  #   heartbeat_interval_seconds: 60    # optional, default 60
  #   alive_threshold_seconds: 300      # optional, default 300 — silent for longer counts as dead
  #   max_recoveries: 3                 # optional, default 3 — then the job is failed
  # reaper:                             # optional, disabled by default (opt-in)
  #   age_minutes: 10                   # requeue jobs stuck in `processing` for longer than this
  #   interval_seconds: 60              # optional, default 60 — how often to sweep
  # retention:                          # optional — how long finished jobs are kept
  #   completed_days: 1                 # optional, default 1
  #   cancelled_days: 1                 # optional, default 1
  #   failed_days: 180                  # optional, default 180; `null` keeps them forever

# kind: Postgres
queue:
  kind: Postgres
  uri: postgres://...                   # required
  dangerously_flush: false              # optional, default false
  enable_logging: false                 # optional, default false
  max_connections: 10                   # optional, default 10 — the queue's own pool, on top of the database's
  min_connections: 1                    # optional, default 1
  connect_timeout: 5000                 # optional, default 5000 (ms)
  idle_timeout: 300000                     # optional, default 300000 (ms)
  poll_interval_sec: 1                  # optional, default 1
  enable_listen_notify: true            # optional, default true — hear of jobs from other processes at once
  num_workers: 2                        # optional, default 2
  # process:                            # optional — workers that die or stop
  #   heartbeat_interval_seconds: 60    # optional, default 60
  #   alive_threshold_seconds: 300      # optional, default 300 — silent for longer counts as dead
  #   max_recoveries: 3                 # optional, default 3 — then the job is failed
  # reaper:                             # optional, disabled by default (opt-in)
  #   age_minutes: 10                   # requeue jobs stuck in `processing` for longer than this
  #   interval_seconds: 60              # optional, default 60 — how often to sweep
  # retention:                          # optional, disabled by default (opt-in); finished jobs only
  #   completed_days: 7                 # delete `completed` jobs this long after they finished
  #   cancelled_days: 7                 # optional — a status left out is kept forever
  #   failed_days: 30                   # optional
  #   interval_seconds: 3600            # optional, default 3600 — how often to sweep

# kind: Sqlite (same shape as Postgres)
queue:
  kind: Sqlite
  uri: sqlite://...
  poll_interval_sec: 1                  # optional, default 1 (own default fn)
  # ...remaining keys identical to Postgres except `enable_listen_notify`, `session_pooler` and the default `max_connections` of 20, including the optional `process`, `reaper` and `retention`
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `queue.kind` | tag: `Redis` \| `Postgres` \| `Sqlite` | required | `Postgres` and `Sqlite` need the feature of that name. `Redis` parses without the `redis` feature, and the app then does not start |
| **Redis** (`RedisQueueConfig`) | | | |
| `queue.uri` | `String` | required | |
| `queue.dangerously_flush` | `bool` | optional — `#[serde(default)]` | `true` runs `FLUSHDB` at start: it empties the whole Redis database, not only the queue |
| `queue.queues` | `Option<Vec<String>>` | optional | Declares named priority queues; first entry is most important |
| `queue.num_workers` | `u32` | optional, default `2` (`num_workers()`) | |
| `queue.process` | `WorkerProcessConfig` | optional | See below |
| `queue.reaper` | `Option<ReaperConfig>` | optional, default `None` (disabled) | See below |
| `queue.retention` | `RedisRetentionConfig` | optional, on by default | How long finished jobs are kept. See below |
| **Postgres** (`PostgresQueueConfig`) | | | |
| `queue.uri` | `String` | required | |
| `queue.dangerously_flush` | `bool` | optional, default `false` | |
| `queue.enable_logging` | `bool` | optional, default `false` | |
| `queue.max_connections` | `u32` | optional, default `10` (`pg_queue_max_conn()`) | The queue's own pool, on top of `database.max_connections`. Workers share it: a connection is in use while a statement runs, not while a job does |
| `queue.min_connections` | `u32` | optional, default `1` (`db_min_conn()`) | |
| `queue.connect_timeout` | `u64` (ms) | optional, default `5000` (`db_connect_timeout()`) | |
| `queue.idle_timeout` | `u64` (ms) | optional, default `300000` (`db_idle_timeout()`) | |
| `queue.poll_interval_sec` | `u32` | optional, default `1` (`pgq_poll_interval()`) | |
| `queue.enable_listen_notify` | `bool` | optional, default `true` | Postgres only. Workers hear of jobs queued by other processes through `LISTEN`/`NOTIFY`, for one more connection per worker process. See [the Postgres queue](/docs/how-to/choose-queue-backend#postgres) |
| `queue.session_pooler` | `bool` | optional, default `false` | As `database.session_pooler`, for the queue's `uri` |
| `queue.num_workers` | `u32` | optional, default `2` | |
| `queue.process` | `WorkerProcessConfig` | optional | See below |
| `queue.reaper` | `Option<ReaperConfig>` | optional, default `None` (disabled) | See below |
| `queue.retention` | `Option<RetentionConfig>` | optional, default `None` (disabled) | See below |
| **Sqlite** (`SqliteQueueConfig`) | | | |
| `queue.pragmas` | `Map<String, String>` | optional, default empty | SQLite PRAGMAs merged over the same defaults as `database.sqlite.pragmas`, on every connection of the queue's own pool |
| — | otherwise identical fields to Postgres except `enable_listen_notify` and `session_pooler`, including `queue.process`, `queue.reaper` and `queue.retention` | | `poll_interval_sec` defaults via its own `sqlt_poll_interval()=1`; all other defaults are shared with Postgres via the same `db_*` helper functions |
| **`WorkerProcessConfig`** (`queue.rs`, all three backends) | | | Heartbeats of the worker processes and recovery of the jobs of a dead one. Always on. See [when a worker dies](/docs/how-to/choose-queue-backend#when-a-worker-dies) |
| `queue.process.heartbeat_interval_seconds` | `u64` | optional, default `60` | Seconds between two heartbeats of a worker process. Each one also looks for dead processes |
| `queue.process.alive_threshold_seconds` | `u64` | optional, default `300` | A process silent for longer counts as dead, and its jobs go back to the queue. Must be more than the interval, or the app does not start |
| `queue.process.max_recoveries` | `u32` | optional, default `3` | How often in a row a job is taken back from a dead worker before it is marked `failed` |
| **`ReaperConfig`** (`queue.rs`, all three backends) | | | Opt-in visibility-timeout reaper: when set, the queue provider spawns a background task that periodically requeues jobs that have been `processing` for longer than an age you give. Jobs of a dead worker are recovered without it, see `queue.process`. |
| `queue.reaper.age_minutes` | `i64` | required (only if `reaper` is set) | Requeue jobs that have been `processing` for longer than this many minutes. While a reaper is configured a running job reports every quarter of this time, and its age counts from the last report, so a long job is left alone |
| `queue.reaper.interval_seconds` | `u64` | optional, default `60` (`default_reaper_interval_seconds()`) | How often the reaper sweeps for stale jobs |
| **`RetentionConfig`** (`queue.rs`, Postgres and Sqlite) | | | Opt-in: when set, a background task deletes finished jobs older than the age set for their status, in batches of 1000. Age counts from when the job finished (`updated_at`). `queued` and `processing` jobs are never deleted. Unset keeps every job, as before. |
| `queue.retention.completed_days` | `Option<i64>` | optional | Delete `completed` jobs this many days after they completed; unset keeps them |
| `queue.retention.cancelled_days` | `Option<i64>` | optional | Same, for `cancelled` |
| `queue.retention.failed_days` | `Option<i64>` | optional | Same, for `failed` (keep these longer if you retry them with `jobs retry`) |
| `queue.retention.interval_seconds` | `u64` | optional, default `3600` | How often the sweep runs |
| **`RedisRetentionConfig`** (`queue.rs`, Redis) | | | Redis holds the jobs in memory, so a finished one always expires unless you say otherwise. The expiry is set when the job finishes: a change applies to the jobs that finish after it. For each key `null` keeps the jobs forever and `0` deletes them as they finish. `queued` and `processing` jobs never expire. |
| `queue.retention.completed_days` | `Option<u32>` | optional, default `1` | Days a `completed` job is kept |
| `queue.retention.cancelled_days` | `Option<u32>` | optional, default `1` | Same, for `cancelled` |
| `queue.retention.failed_days` | `Option<u32>` | optional, default `180` | Same, for `failed`. Until then `jobs retry` can run it again |

## `cache`

`enum CacheConfig` — `src/config/cache.rs`, `#[serde(tag = "kind")]`. **Default variant: `Null`** (`#[default]`) — this is what `Config.cache`'s `#[serde(default)]` produces when the `cache` key is omitted entirely.

```yaml
cache:
  kind: InMem              # always built
  max_capacity: 33554432   # optional, default 33554432 entries

# --- or ---
cache:
  kind: Redis              # requires the `redis` feature
  uri: redis://...         # required
  max_size: 100            # required — max pool connections

# --- or (default) ---
cache:
  kind: "Null"             # stores nothing; used when `cache` key is omitted
                           # must be quoted — bare Null is YAML's null, not the string
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `cache.kind` | tag: `InMem` \| `Database` \| `Redis` \| `"Null"` | required if `cache` present | `Null` must be written quoted: unquoted, YAML resolves it to null and the tagged enum fails to deserialize |
| **InMem** (`InMemCacheConfig`) — always built | | | |
| `cache.max_capacity` | `u64` | optional, default `33554432` (`32 * 1024 * 1024`) | Counts entries; when full, the least recently used entry is evicted. From `16384` up, the cache is split by key into 16 parts that each hold and evict their share |
| **Redis** (`RedisCacheConfig`) — feature-gated on `redis` | | | |
| `cache.uri` | `String` | required | |
| `cache.max_size` | `u32` | required | Max pool connections |
| **Database** (`DatabaseCacheConfig`, `cache.rs`) — needs `sqlite` or `postgres` | | | Entries live in the `loco_cache` table of the app database (Postgres or SQLite), created on first use |
| `cache.sweep_every` | `u64` | optional, default `100` | Delete expired rows after this many writes. `0` turns the sweep off |
| `cache.sweep_batch` | `u64` | optional, default `1000` | The most expired rows one sweep deletes |
| **Null** | (no fields) | — | Default. Every read misses and every write returns an error |

Without the matching feature, the `Redis` and `Database` kinds fail to deserialize.

## `storage`

`enum StorageConfig` — `src/config/storage.rs`, `#[serde(tag = "kind")]`. **Default variant: `Null`** (`#[default]`) — this is what `Config.storage`'s `#[serde(default)]` produces when the `storage` key is omitted entirely (the same fallback the framework hardcoded before this field existed).

This produces the single default store at `ctx.storage.as_store("store")`. It does not cover multiple named stores — see [Configure file storage](/docs/how-to/configure-storage) for that.

```yaml
storage:
  kind: Local              # no extra feature required
  path: storage/uploads    # optional, defaults to the process working directory

# --- or ---
storage:
  kind: Aws                # requires the `storage-s3` feature
  bucket: my-app-uploads   # required
  region: us-east-1        # required
  endpoint: <%= get_env(name="S3_ENDPOINT", default="") %>              # optional
  access_key_id: <%= get_env(name="AWS_ACCESS_KEY_ID", default="") %>   # optional; falls back to env/instance profile if omitted
  secret_access_key: <%= get_env(name="AWS_SECRET_ACCESS_KEY", default="") %> # optional, same fallback
  session_token: <%= get_env(name="AWS_SESSION_TOKEN", default="") %>   # optional

# --- or ---
storage:
  kind: Gcp                 # requires the `storage-gcs` feature
  bucket: my-app-uploads    # required
  credential_path: /path/to/service-account.json  # required

# --- or ---
storage:
  kind: Azure                # requires the `storage-azure` feature
  container: my-container    # required
  account_name: my-account   # required
  access_key: <%= get_env(name="AZURE_STORAGE_KEY") %>  # required
  endpoint: https://my-account.blob.core.windows.net    # required

# --- or (default) ---
storage:
  kind: "Null"               # every operation errors; used when `storage` key is omitted
                             # must be quoted — bare Null is YAML's null, not the string
```

| Key | Type | Required? | Notes |
|---|---|---|---|
| `storage.kind` | tag: `Aws` \| `Gcp` \| `Azure` \| `Local` \| `"Null"` | required if `storage` present | `Null` must be written quoted: unquoted, YAML resolves it to null and the tagged enum fails to deserialize |
| **Local** (`LocalStorageConfig`) | | | |
| `storage.path` | `Option<String>` | optional | Root directory for stored files; defaults to the process working directory (`drivers::local::new()`) when omitted, otherwise `drivers::local::new_with_prefix(path)` |
| **Aws** (`AwsStorageConfig`) — feature-gated on `storage-s3` | | | |
| `storage.bucket` | `String` | required | |
| `storage.region` | `String` | required | |
| `storage.endpoint` | `Option<String>` | optional | S3-compatible endpoint override (e.g. MinIO) |
| `storage.access_key_id` | `Option<String>` | optional | With `secret_access_key` present, selects the credentialed constructor; otherwise falls back to environment/instance-profile credentials |
| `storage.secret_access_key` | `Option<String>` | optional | See above |
| `storage.session_token` | `Option<String>` | optional | Only used when `access_key_id`/`secret_access_key` are also set |
| **Gcp** (`GcpStorageConfig`) — feature-gated on `storage-gcs` | | | |
| `storage.bucket` | `String` | required | |
| `storage.credential_path` | `String` | required | Path to a service-account JSON key file |
| **Azure** (`AzureStorageConfig`) — feature-gated on `storage-azure` | | | |
| `storage.container` | `String` | required | |
| `storage.account_name` | `String` | required | |
| `storage.access_key` | `String` | required | |
| `storage.endpoint` | `String` | required | |
| **Null** | (no fields) | — | Default. Every operation errors |

If the corresponding feature (`storage-s3` / `storage-gcs` / `storage-azure`) is not compiled in, that `kind` value will fail to deserialize.

`Hooks::after_context` still runs after this config builds the default store (`boot::create_context`, `src/boot.rs`), and can freely replace `ctx.storage` — see [Configure file storage](/docs/how-to/configure-storage) for the multi-store/strategy case, which has no dedicated YAML key.

## `webhooks`

`struct Webhook` — `src/config/webhooks.rs`. One entry per incoming webhook source, keyed by the `NAME` of the `WebhookSource` type the `SignedWebhook<S>` extractor is given. See [Verify signed webhooks](/docs/how-to/verify-webhooks).

| Key | Type | Default | Notes |
|---|---|---|---|
| `secret` | `String` | required | Shared signing secret. Empty refuses every request (500) |
| `scheme` | `hmac` \| `timestamped` \| `loco` | `hmac` | `hmac`: `HMAC-SHA256(secret, body)` in one header (GitHub). `timestamped`: `t=<secs>,v1=<sig>` over `"{t}.{body}"` (Stripe). `loco`: what Loco's own notification webhooks send |
| `header` | `Option<String>` | per scheme | `X-Hub-Signature-256`, `Stripe-Signature`, `X-Loco-Signature` |
| `prefix` | `Option<String>` | `sha256=` | Text before the digest for `hmac` and `loco`; `""` for none |
| `encoding` | `hex` \| `base64` | `hex` | How the digest is written |
| `tolerance_secs` | `u64` | `300` | Replay window for `timestamped` and `loco` |

```yaml
webhooks:
  github:
    secret: <%= get_env(name="GITHUB_WEBHOOK_SECRET") %>
  stripe:
    secret: <%= get_env(name="STRIPE_WEBHOOK_SECRET") %>
    scheme: timestamped
```

## `errors`

`struct Errors` — `src/config/errors.rs`.

```yaml
errors:
  validation_response: unprocessable_entity
  pages: true
  sinks: [log]
```

| Key | Type | Default | Notes |
|---|---|---|---|
| `errors.validation_response` | `unprocessable_entity` \| `bad_request` | `unprocessable_entity` | The answer to a failed validation. `unprocessable_entity`: `422` with the messages of each field. `bad_request` (or `legacy`): `400` with the 1.x body. See [Error model](/docs/reference/errors) |
| `errors.pages` | `bool` | `true` | Answers a browser with `assets/views/errors/<status>.html` when the app has it. JSON clients always get JSON |
| `errors.debug_page` | `Option<bool>` | on in development | The debug page for a server error: the line that raised it, the request and its queries. Never used in other environments |
| `errors.sinks` | `Vec<String>` | `[log]` | Where `ctx.errors.report(..)` sends an error. See [See what a request did](/docs/how-to/see-what-a-request-did) |

## `initializers`, `settings`, `scheduler`

- `initializers: Option<BTreeMap<String, serde_json::Value>>` — a free-form map consumed by app initializers (e.g. an `oauth2` initializer reading `initializers.oauth2`). Keys and shapes are defined by whichever initializer reads them, not by `Config` itself. The one Loco checks is `multi_db`: a map of names to [`database`](#database) blocks.
- `settings: Option<serde_json::Value>` — arbitrary app-defined settings. Read them as your own type with `ctx.settings::<T>()`, which parses once, or with the `Settings<T>` extractor in a handler.
- `scheduler: Option<scheduler::Config>` — the jobs `cargo loco scheduler` runs. See [Schedule recurring jobs](/docs/how-to/schedule-jobs) for the keys.

## Environment variables

| Variable | Purpose | Source |
|---|---|---|
| `LOCO_ENV` | Selects the active environment; highest precedence | `src/environment.rs` |
| `RAILS_ENV` | Falls back to this if `LOCO_ENV` is unset | `src/environment.rs` |
| `RACK_ENV` | Falls back to this if the two above are unset | `src/environment.rs` |
| `NODE_ENV` | Falls back to this if the three above are unset | `src/environment.rs` |
| `LOCO_CONFIG_FOLDER` | Overrides the `config/` folder Loco loads from | `src/environment.rs` |
| `LOCO_DOTENV` | `1` reads the `.env` files in production too. Set it in the process environment | `src/env_vars.rs` |
| `LOCO_MASTER_KEY` | The key of the [encrypted credentials](/docs/reference/credentials) | `src/credentials.rs` |
| `LOCO_DATA` | The folder `loco_rs::data` loads files from; default `data` | `src/data.rs` |
| `LOCO_POSTGRES_DB_OPTIONS` | The options of the `CREATE DATABASE` statement of `cargo loco db create` and `db prepare` on Postgres; default `ENCODING='UTF8'` | `src/db/mod.rs` |
| `SCHEDULER_CONFIG` | Path to the scheduler config file, used in place of the `scheduler` block | `src/boot.rs` |
| `RAILS_LOG_LEVEL`, `RAILS_MAX_THREADS` | Rails' names for `LOG_LEVEL` and `DB_MAX_CONNECTIONS`. The config files of a new app read them for `logger.level` and `database.max_connections` when those are not set. `fatal` counts as `error`, and `unknown` as `off` | `config/*.yaml` |
| `SECRET_KEY_BASE`, `RAILS_MASTER_KEY` | Not read: set `auth.session.secret` (`SESSION_SECRET`) and `LOCO_MASTER_KEY`. While a variable of Rails is set and the config does not read it, `cargo loco start` and `cargo loco doctor` say so, with the setting to use | `src/doctor.rs` |
| `RUST_LOG` | A log filter that wins over `logger.level` and `logger.override_filter` | `src/logger.rs` |
| `DISABLE_DATABASE_ENVIRONMENT_CHECK` | Set to anything, `db drop`, `reset`, `truncate`, `seed --reset`, `schema load` and the `dangerously_*` switches no longer check which environment the database belongs to, a command no longer asks for `--write` because the database is one of production, and `db migrate` marks the database anew | `src/env_vars.rs` |
| `RUST_BACKTRACE` | `1` captures backtraces of errors and panics. `logger.pretty_backtrace: true` does the same for Loco's own, and does not set the variable | Rust's standard library |
| any name passed to `get_env(name=.., default=..)` in a config YAML file | Injected into the rendered YAML at load time by Loco's own `get_env` Tera function | `src/tera.rs` |

Secrets (JWT `secret`, SMTP `password`, database `uri` credentials) are plain `String` fields; inject them at config-load time with `<%= get_env(name="...") %>`, or with `<%= credential(name="...") %>` from the [encrypted credentials](/docs/reference/credentials), rather than hardcoding them in the YAML file.

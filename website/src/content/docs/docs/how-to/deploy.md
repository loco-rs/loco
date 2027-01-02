---
title: Deploy to production
description: Build a release binary, generate a Dockerfile or nginx config with cargo loco generate deployment, and review production config before shipping.
sidebar:
  order: 32
---

Goal: get a Loco app running on a production host. Loco compiles to a single binary — the target server needs neither `cargo` nor a Rust toolchain, just the binary, the `config/` folder and the files the app reads at run time, such as `assets/`.

## 1. Build the release binary

```sh
cargo build --release
```

The binary is called after your package, in snake case and with a `-cli` suffix (`myapp-cli`, or `my_app-cli` for `my-app`), and lands in `./target/release/`.

### A smaller binary (optional)

Cargo can trade build time for a smaller binary. `loco new` writes this setting; for an older app, add it to `Cargo.toml`:

```toml
# Optimise each dependency as one unit.
[profile.release.package."*"]
codegen-units = 1
```

Only a clean build takes longer. Smaller still, with a longer build each time:

```toml
# Optimise the whole program at once. This replaces the settings above.
[profile.release]
lto = "fat"
codegen-units = 1
```

Measure your own app before you choose.

On Linux with glibc 2.36 or later (Debian 12, Ubuntu 24.04), `RUSTFLAGS="-C link-arg=-Wl,-z,pack-relative-relocs"` makes the file smaller. The binary doesn't start on an older glibc. The generated `Dockerfile` already sets this flag, for its own build only.

## 2. Build an image (optional)

An app from `loco new` already has a `Dockerfile` and a `.dockerignore`. The image compiles on `rust:1.100-slim-trixie`, builds a `frontend/` on `node:22-alpine` when the app has one, and runs on `debian:trixie-slim` as a user without privileges. Its entrypoint, `bin/docker-entrypoint`, runs `db prepare`, when the app has a database or a SQL queue, before the server starts. The image also has the mail templates of `assets/`. With `loco new --kamal` there is also a `config/deploy.yml` for [Kamal](https://kamal-deploy.org).

The binary uses the glibc of the image, so it is not a static one, and templates and static files are files beside it. To have them inside the binary, choose [`embedded-assets`](/docs/how-to/serve-assets#6-embed-assets-into-the-binary-with-embedded-assets).

```sh
docker build -t myapp .
docker run -p 5150:5150 --stop-timeout 30 --env-file .env.production myapp
```

An app without a `Dockerfile` gets one from the generator; it leaves a file that exists alone:

```sh
cargo loco generate deployment docker
```

`kind` is a **positional** argument — `docker`, `nginx`, or `lambda`, not a `--kind` flag.

This writes two files to your project root:

- `Dockerfile` — multi-stage build: compiles with `cargo rustc`, optimised for size, in a `rust:1.100-slim-trixie` builder stage, then copies just the compiled binary and `config/` into a slim `debian:trixie-slim` runtime image. If your app has a `frontend/package.json` (client-side rendering), it also installs Node and runs `npm install && npm run build` in the builder stage. An `assets/` folder, which holds views and mail templates, and the folders `server.middlewares.static` and `spa` point to are copied into the final image too. When the first mailer comes later, add a `COPY` for `assets/`.
- `.dockerignore` — excludes `target/`, `.git`, every `.env` file, local config files and credential keys from the Docker build context.

This image runs `start --all`, which applies pending migrations when `database.auto_migrate` is on but does not create a PostgreSQL database, so run `db prepare` as a step of your release: `docker run --env-file .env.production -e LOCO_ACTOR=release myapp db prepare --write`. The image sets `LOCO_ENV=production`.

### An image built for size

Both images optimise the whole program at once, for size: the binary is much smaller and uses less memory than one from `cargo build --release`. The `Dockerfile` of `loco new` uses the `deploy` profile of `Cargo.toml` for this:

```toml
[profile.deploy]
inherits = "release"
opt-level = "s"
lto = "fat"
codegen-units = 1
```

An image compiles every dependency again after each change of the source, with either profile. An app that spends its time in its own calculations may run faster with `opt-level = 3`: measure yours. For the plain release build, write `--release` in place of `--profile deploy` in the `Dockerfile`, and `target/release` in place of `target/deploy`. The image of the generator has the same settings in a line `ENV CARGO_PROFILE_RELEASE_..`: delete it for the plain release build.

### The memory allocator

Both images set `GLIBC_TUNABLES=glibc.malloc.tcache_count=100`. Each thread then keeps more freed memory for reuse, which makes responses with many records faster, for a little more memory. To go back to glibc's own default, delete the line from the `Dockerfile`. An existing `Dockerfile` needs the line added by hand, in its last stage.

The variable is read when the process starts, so it has no effect in `.env` or `config/`. Without an image, set it where the app is started, as [below](#7-ship-it). It works on Linux with glibc, not with musl (Alpine).

## 3. Generate an nginx config (optional)

```sh
cargo loco generate deployment nginx
```

This writes `nginx/default.conf`, a reverse-proxy config derived from your current `server.host` / `server.port` (`config/<env>.yaml`) — it proxies both the bare domain and wildcard subdomains to your app.

## 4. Deploy to AWS Lambda (optional)

```sh
cargo loco generate deployment lambda
```

Loco builds a standard Axum `Router`, and both Axum and the AWS Lambda runtime are `tower::Service`s — so your app runs on Lambda with no rewrite. This writes:

- `src/bin/lambda.rs` — a Lambda entrypoint that boots your app in `ServerOnly` mode and hands the router to the Lambda HTTP runtime (`lambda_http::run`). It's a separate binary target, so `cargo loco start` and your CLI are untouched.
- adds `lambda_http` to your `Cargo.toml`.
- writes a `[package.metadata.lambda]` block to your `Cargo.toml` so build and deploy need few flags — it declares which runtime files ship in the zip (`config/`, plus `assets/` etc. when detected) and sensible deploy defaults (`memory`, `timeout`, `LOCO_ENV=production`). Nothing environment-specific is baked in — region, account, IAM role and secrets are supplied at deploy time.

Then deploy with [cargo-lambda](https://www.cargo-lambda.info). `--binary-name` is needed because the app has two binaries, its CLI and `lambda`; `myapp` is the name the function gets:

```sh
cargo install cargo-lambda
cargo lambda build --release --arm64 --output-format zip
cargo lambda deploy --enable-function-url --binary-name lambda myapp
```

`deploy` creates the function, an execution role, and a public **Function URL**, then prints the HTTPS endpoint. Set secrets by adding `--env-var DATABASE_URL=... --env-var JWT_SECRET=... --env-var SESSION_SECRET=...` to that command (or wire Secrets Manager).

### The deliverable

`cargo lambda build` produces a `.zip` under `target/lambda/lambda/` with a `bootstrap` executable (your compiled Rust binary) plus the runtime files declared in the metadata `include`. That zip is the *entire* artifact submitted to AWS — there's no managed runtime layer; it runs on the `provided.al2023` custom runtime. Lambda takes a direct upload of up to 50 MB zipped and 250 MB unzipped.

**What ships beyond the binary:** anything Loco reads from disk at runtime — always `config/`, plus `assets/` for views, static files, translations and mail templates. The generator lists `config/`, `assets/` when it exists, and the folders of the `static` and `spa` middleware in the metadata `include`; add any other file you read at runtime. (Alternatively, containerize — see below — which packages the whole app dir.)

### What this touches on the AWS side

Beyond the function itself, a working deploy involves:

- **A front door.** A [Lambda Function URL](https://docs.aws.amazon.com/lambda/latest/dg/urls-configuration.html) or an API Gateway (v2 HTTP API). `lambda_http` handles all three event shapes (Function URL, API GW v1/v2) transparently.
- **An IAM execution role.** CloudWatch Logs permissions at minimum (`cargo lambda deploy` can create a basic role, or pass `--role`); add VPC-access permissions if you attach to a VPC, plus permissions for anything the app calls (S3, SES, Secrets Manager).
- **Logs.** Loco's tracing output goes to stdout → CloudWatch Logs. Use JSON logging in production.
- **Config & secrets.** Set `LOCO_ENV` and secrets (`DATABASE_URL`, `JWT_SECRET`, `SESSION_SECRET`, …) as function env vars (`--env-var`) or via Secrets Manager/SSM.
- **Networking to a database.** To reach RDS in a VPC, attach the function to the VPC's subnets + a security group (needs the VPC-access role). Outbound calls to SES/S3/Secrets Manager then need a NAT gateway or VPC endpoints. **Strongly consider [RDS Proxy](https://docs.aws.amazon.com/lambda/latest/dg/services-rds-tutorial.html):** each warm Lambda instance holds its own DB connections, so scaling can exhaust Postgres connection limits — RDS Proxy pools them.

### Notes & limits

- **HTTP only.** Background workers and the scheduler aren't started in the Lambda entrypoint — they don't fit Lambda's request/response model. Run those on an always-on target (ECS/EC2), or drive them from SQS/EventBridge.
- **Keep migrations out of the request path.** Run `LOCO_ACTOR=ci cargo loco db migrate --write` from CI or a one-off task (in production, a command that writes [needs `--write` and `LOCO_ACTOR`](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production)), and point the runtime `LOCO_ENV` at a config that doesn't auto-migrate on boot.
- **Cold starts.** Loco boots the whole app (including DB connect) per cold start; VPC attachment adds ENI setup latency. Provisioned concurrency smooths this if needed.
- **Prefer zero code changes?** You can instead containerize your normal binary with the [AWS Lambda Web Adapter](https://github.com/awslabs/aws-lambda-web-adapter) on top of the generated `Dockerfile` — no `lambda.rs` needed, and the whole app dir (config, assets) ships in the image.

## 5. Set the environment variables production requires

There's no separate "production mode" — Loco picks a config file by environment, and **the default environment is `development`**. Set `LOCO_ENV=production` on the server (or pass `--environment production`), or your app will read `config/development.yaml` there and appear to work.

`config/production.yaml` was written for you at `loco new`, already tuned for production: backtraces off, `json` logs, `0.0.0.0` binding, a real connection pool.

What it deliberately does **not** contain is any secret or address. Those read from the environment with no fallback:

| Variable | Used for | Required |
| --- | --- | --- |
| `DATABASE_URL` | Database connection | yes, with a database |
| `JWT_SECRET` | Signing and verifying tokens | yes, with auth |
| `SESSION_SECRET` | Signing cookies and password reset tokens | yes, with auth or Inertia |
| `LOCO_MASTER_KEY` | Opens the encrypted credentials; keys `#[encrypts]` columns | only if the app has either |
| `LOCO_ACTOR` | Who runs a command with `--write` | for those commands |
| `LOCO_AUDIT_LOG` | The [audit file](/docs/how-to/see-what-a-request-did#the-audit-file), instead of `log/audit.jsonl` | no |
| `HOST` | The public URL, with `https://`, that links in outgoing mail point to, and the host requests are accepted for | yes |
| `SUPPORT_EMAIL` | The address users write to for help, in `settings:` | yes |
| `MAILER_HOST`, `MAILER_USER`, `MAILER_PASSWORD` | SMTP server and credentials | yes, with a mailer |
| `REDIS_URL` / `QUEUE_URL` | Queue backend | with a Redis queue / a SQL queue outside the app database |
| `PORT`, `BINDING`, `LOG_LEVEL`, `DB_MAX_CONNECTIONS`, `DB_AUTO_MIGRATE` | Overrides | no, sensible defaults. `RAILS_LOG_LEVEL` and `RAILS_MAX_THREADS` are read when `LOG_LEVEL` and `DB_MAX_CONNECTIONS` are not set |

Both secrets need at least 32 random characters; the app does not start with a shorter one, a common placeholder such as `changeme` or `TODO`, or one from `development.yaml` or `test.yaml`. It cannot recognise every guessable text, so generate them. A missing required variable stops the app at startup with the variable's name, rather than letting it run with a development secret or point at a database that isn't there. That is intentional: a boot failure you can read is better than an app that appears healthy and is signing tokens with a key committed to your repository.

```sh
export DATABASE_URL='postgres://user:password@db-host:5432/myapp_production'
export JWT_SECRET="$(openssl rand -hex 32)"
export SESSION_SECRET="$(openssl rand -hex 64)"
export HOST='https://myapp.example.com'
export SUPPORT_EMAIL='support@example.com'
```

### Security headers

A proxy or load balancer in front of the app does the TLS. It should also redirect `http://` to `https://`: Loco has no redirect of its own.

Every response has the default headers of a Rails app, listed under [`secure_headers`](/docs/reference/middleware#14-secure_headers). The one answer without them is the plain `403` for a host the app does not serve (`server.hosts`), as in Rails. A new `config/production.yaml` adds HSTS, with the value of Rails' `force_ssl`: for two years a browser opens your host **and its subdomains** over https only.

```yaml
server:
  middlewares:
    secure_headers:
      preset: rails
      overrides:
        Strict-Transport-Security: "max-age=63072000; includeSubDomains"
```

- The `config/production.yaml` of a 1.x app does not have this block. Add it.
- Drop `; includeSubDomains` while a subdomain is still served over http. A browser remembers the header, so to take it back, send `max-age=0` for a while instead of removing the block.
- A request that the proxy marks `X-Forwarded-Proto: http` gets no HSTS, as in Rails.
- Cookies are `Secure` in production without any setting.

**There is no Content-Security-Policy until you write one**, as in Rails: it would break every page that loads a script, style or font you did not list. To turn it on, start with `report_only`, look at the browser's console, then remove that line:

```yaml
server:
  csp:
    default_src: [self, https]
    font_src: [self, https, data]
    img_src: [self, https, data]
    object_src: [none]
    script_src: [self, https]
    style_src: [self, https]
    report_only: true
```

Inline scripts then need the nonce: `<script nonce="{{ csp_nonce() }}">`. See [`content_security_policy`](/docs/reference/middleware#content_security_policy).

### Hosts

In production a request for a host other than the one in `HOST` gets `403`. Set it to the public URL: with `http://localhost` and no `server.hosts` the app does not start. If the app answers to more names (an apex and `www`, an internal name), list them all in `server.hosts`; see [`host_authorization`](/docs/reference/middleware#host_authorization). The health checks answer whatever the host is.

At a `SIGTERM` the app stops taking connections and gives requests and jobs in progress 25 seconds to finish. Your platform must wait longer than that before it kills the process. Kubernetes waits 30 seconds, which is enough. Docker waits only 10, also under Kamal: the `config/deploy.yml` of `loco new --kamal` sets `stop-timeout: 30`, and elsewhere use `docker run --stop-timeout 30`, `docker stop --time 30` or `stop_grace_period: 30s` in Compose, or lower [`shutdown_timeout`](/docs/reference/configuration#shutdown_timeout) to about 5 seconds. If a load balancer keeps idle connections open for longer than 65 seconds, raise `server.timeouts.idle` above that.

If you migrate as a separate release step, set `DB_AUTO_MIGRATE=false`: neither the app nor `bin/docker-entrypoint` then runs a migration, and you run `db prepare --write` (or `db migrate --write`) yourself. That command also creates Loco's own tables, for the queue, the database cache and database sessions. An app that starts without them creates them, so its database user needs no right to create tables only if the release step has run first. Grant that user `SELECT`, `INSERT`, `UPDATE` and `DELETE` on all tables, Loco's included, and `USAGE` on the sequences. With it on, every instance migrates when it starts; of several that start together, one migrates and the others wait.

See [Configure logging](/docs/how-to/configure-logging) for logging, and the [Configuration reference](/docs/reference/configuration) for every key in the file.

Stop workers with `SIGTERM` and give them time. The same `shutdown_timeout` holds for them: a worker lets running jobs finish for 25 seconds and returns the rest to the queue. If the platform kills it before that, its jobs wait about 5 minutes for another worker to recover them, and a job is recovered only a few times before it fails. See [stopping a worker](/docs/how-to/choose-queue-backend#stopping-a-worker).

## 6. Run `loco doctor` before going live

```sh
myapp-cli doctor --environment production
```

Run this on the server, where the environment variables and the database it will actually use are. `doctor` opens the production config, connects to the DB and queue it names, and additionally reports settings that are safe in development and not in production — a loopback binding, a development or short secret, `dangerously_truncate`, backtraces left on. Any of these makes it exit with an error.

Add `-c`/`--config` to print the config after environment substitution, for inspection. Secrets and passwords show as `[secret]`:

```sh
myapp-cli doctor --config --environment production
```

## 7. Ship it

Copy the binary and the `config/` folder to the server (no source, no `Cargo.lock`, no toolchain needed). Copy `assets/` too when the app has one, and `frontend/dist` when it has a frontend. Paths are read from the folder you start the binary in:

```sh
scp -r target/release/myapp-cli config assets user@server:/opt/myapp/
ssh user@server 'cd /opt/myapp && LOCO_ENV=production GLIBC_TUNABLES=glibc.malloc.tcache_count=100 ./myapp-cli start --all'
```

## 8. Migrate the database

`LOCO_ACTOR=release myapp-cli db prepare --write` creates the database when it is missing, then runs the migrations. When the app has a `db/schema.rs` (`Hooks::schema`), an empty database is built from that file first, and only migrations it does not hold run. The file holds no data, so rows that a migration inserts are missing there, as in Rails: put rows every database needs in the `seed` hook. Several servers may run it at once: one migrates and the others wait. A database that had no tables yet also gets the seeds of `db/seeds`, when that folder is on the server. The `seed` hook of a new app loads nothing in production, because its seeds are sample users with a password everyone can read in the repository. Keep that check for sample data when you change the hook. The images above leave the folder out. The database role needs `CREATEDB` only when there is a database to create. To run the migrations it needs the right to create tables, which PostgreSQL 15 and later give only to the owner of the database: `GRANT USAGE, CREATE ON SCHEMA public TO myapp;`, or make the role the owner. When a migration lacks a right, the error names the user, the database and the statement to run.

An app that starts with `auto_migrate: false` logs a warning that names the migrations its database lacks, and `doctor` fails on them.

While a new version is rolled out, the old one still runs against the migrated database. These changes break the old version, or stop its writes, unless they are done in steps:

- **Remove a column.** First deploy code that does not use it: take the field out of the struct, and add `#[model(ignored_columns = ["subtitle"])]`. A column that is `NOT NULL` without a default also needs a migration that allows `NULL`, or inserts fail. Then remove the column in the next deploy, together with `ignored_columns`.
- **Rename a column or a table.** Add the new one, write to both, copy the old rows, read from the new one, and remove the old one in a later deploy.
- **Add an index to a large table** on PostgreSQL with `.concurrently()`, in a migration of its own: `s.add_index("posts", ["author_id"]).concurrently();`. Writes go on while it is built.
- **Change a column's type.** The old version fails on every read and write of the table when its field cannot hold the new type. Do as for a rename: add a column of the new type, write to both, copy, read from the new one, and remove the old one in a later deploy. For `integer` to `bigint` two deploys are enough, because an `i64` field also reads and writes an `integer` column, while an `i32` field cannot read a `bigint` one on PostgreSQL: first deploy the field as `i64`, then run the migration in the next deploy. It rewrites the table, and nothing reads or writes it until that is done. A connection that read the table before the change can fail once more in a transaction, with `cached plan must not change result type`; the request succeeds when it is sent again.
- **Add a value to an enum.** The old version cannot read a row that has the new value. First deploy the code that knows the value and does not write it yet. Write it from the next deploy on. A migration with `add_enum_value` cannot be rolled back.
- **Add a `NOT NULL` column without a default.** On a table with rows the migration is refused. On an empty table it runs, and the old version's inserts fail. Give the column a default, or add it as `NULL`able, and make it `NOT NULL` in a later deploy with `change_column_null`.
- **Add a unique index.** On a table with duplicates the migration is refused. After it has run, the old version's writes of a duplicate get a `409`.

Adding a column that is `NULL`able or has a default, and adding a table, are safe.

On PostgreSQL, a migration that alters a table waits for the transactions that use it, and other queries of the table wait behind it. After 5 seconds it gives up with a lock timeout and changes nothing. Run it again when the long transaction has ended.

### Behind PgBouncer

In transaction mode, each transaction may run on another server connection. Loco needs PgBouncer 1.21 or later with these settings:

```ini
; pgbouncer.ini
pool_mode = transaction
max_prepared_statements = 200
ignore_startup_parameters = extra_float_digits,options
```

- `max_prepared_statements` makes PgBouncer keep the prepared statements of its clients apart. Without it a query could get the rows of another client, so Loco sees that it is missing and does not connect.
- `ignore_startup_parameters` lets Loco connect. PgBouncer then drops the options Loco sends, among them the `statement_timeout` of 30 seconds. Set it for the database user: `ALTER ROLE myapp SET statement_timeout = '30s'`.
- Migrate with a `DATABASE_URL` that goes to the server directly, and set `DB_AUTO_MIGRATE=false` for the app. The lock that lets one instance migrate at a time does not work through transaction mode.
- An advisory lock, `SET` and a temporary table outlive a transaction, so use them only inside one, or on a direct connection. Loco does not connect when a session variable is set on the connection (`ConnectOptions::session_variable`). The time zone is safe: PgBouncer keeps it for each client.
- A request that is cut off does not cancel its running query on the server. On a direct connection it does.
- The Postgres queue works, but gets no notices. See [Choose a queue backend](/docs/how-to/choose-queue-backend).

In session mode, a client keeps its server connection and all of the above works as without PgBouncer. It still needs `ignore_startup_parameters`. PgBouncer tracks no prepared statements in this mode, so Loco cannot tell it from the unsafe one: say so in the config, for the queue too when it has the same `uri`.

```yaml
database:
  uri: <%= get_env(name="DATABASE_URL") %>
  session_pooler: true # only with pool_mode = session
```

## 9. Point the health checks at the app

Every app answers these, for any `Host` and without a sign-in:

| Path | Answers `200` when | Use it to |
|---|---|---|
| `/up` | the app has booted, as in Rails; `503` before | decide whether to restart the process, or to send traffic to a new one |
| `/_ping`, `/_health` | the server answers at all; the same check under two names | see that the port is served |
| `/_readiness` | the database, the queue and the cache answer, those the app has; else `503` | decide whether this instance gets traffic |

`/_readiness` says which part failed and how long each took. The error itself is only in the log:

```json
{"ok":false,"checks":{"database":{"ok":false,"latency_ms":5000.2},"queue":{"ok":true,"latency_ms":0.4}}}
```

A cache of `kind: Database` has no check of its own. Do not restart a process because of `/_readiness`: a restart does not bring a database back. Every check is written to the request log at `INFO`, like any other request.

Give the probe a timeout of its own, such as 2 seconds (`timeoutSeconds` in Kubernetes). When every connection is in use, or the server does not answer, the check waits as long as a query does, `database.connect_timeout`, which is 5 seconds in a new app.

## 10. Run one scheduler

If the app has [scheduled jobs](/docs/how-to/schedule-jobs), only one process of the whole deployment may run them, or each job runs once per process. `start --all`, which the images run, starts the scheduler with the server and the worker. With more than one instance, run `start --all` in one and `start --server-and-worker` in the others:

```sh
docker run --env-file .env.production myapp start --server-and-worker
```

That replaces the image's own start, so it does not run `db prepare`.

## Verify

- `myapp-cli doctor --environment production` exits 0 and reports all checks passing.
- `myapp-cli start` boots and logs `listening on http://..` with the environment you expect.
- Hitting the app's health/root route through nginx (if you generated one) returns a response, confirming the reverse proxy is wired to the right host/port.

## Reference

- `generate deployment` CLI shape (`docker`/`nginx`/`lambda` as `kind`): [CLI reference](/docs/reference/cli)
- Every config key referenced above (`logger`, `server`, `database`, `auth`, `mailer`, `queue`): [Configuration reference](/docs/reference/configuration)

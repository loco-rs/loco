---
title: Feature flags
description: "The complete loco-rs Cargo feature matrix: defaults, what each flag enables, and how flags interact."
sidebar:
  order: 4
---

`loco-rs` gates its optional functionality behind the Cargo features below, declared in the root `Cargo.toml`. This page is the exhaustive matrix — every flag, its default state, what it turns on, and how flags interact with each other and with `cargo loco`.

## Defaults

```toml
default = ["sqlite", "auth", "mailer", "cli"]
```

A plain `loco-rs = "..."` dependency (no `default-features = false`) pulls in loco-orm on SQLite, JWT and cookie auth, the mailer, and the `cargo loco` CLI. Postgres, Redis, cloud storage and notifications are opt-in. `loco new` writes an explicit feature list with `default-features = false`, so generated apps do not follow changes to this default.

Some things need no feature at all: the in-memory cache, background workers (the queue backend follows the database and Redis features), gzip for the `compression` middleware, multi-tenancy (with a database), and the local and in-memory storage drivers.

## The matrix

| Flag | Default | Enables (deps / sub-features) | Purpose |
|---|---|---|---|
| `sqlite` | **ON** | `dep:loco-orm`, `dep:sqlx`, `dep:ulid`, `loco-orm/{yaml,encryption,fixtures,msgpack,sqlite}`, `sqlx/sqlite`, `loco-gen?/with-db`, `dep:base64`, `dep:md-5`, `dep:mime_guess`, `tokio/rt-multi-thread` | The database on SQLite: loco-orm (`loco_rs::orm`, `AppContext::db`, `Hooks::migrations`), the `db` CLI commands, seeds and fixtures, multi-tenancy (`TenantModel`, `TenantQueryExt`), attachments, the database cache and session stores, the SQLite job queue, and the DB generators (`model`, `migration`, `scaffold`). |
| `postgres` | off | the same as `sqlite`, with `loco-orm/postgres` and `sqlx/postgres` | The same database layer on Postgres, the Postgres job queue and the Postgres test helpers. Either driver or both can be on. |
| `auth` | **ON** | `dep:hmac`, `dep:sha2`, `dep:base64`, `dep:argon2`, `dep:cookie`, `axum-extra/cookie-signed`, `axum-extra/cookie-private` | JWT authentication (HS256/HS384/HS512), `hash::hash_password` / `hash::verify_password`, API keys, signed (`SignedCookies`) and AES-256-GCM encrypted (`EncryptedCookies`) cookies, the cookie-backed `Session`, and the `CurrentUser<U>` / `MaybeCurrentUser<U>` extractors. Pure Rust; needs no C toolchain. `auth.session.store: database` needs a database feature, `redis` needs `redis`. |
| `oauth` | off | `auth`, `dep:reqwest` (rustls) | OAuth2 / OpenID Connect sign-in: `/auth/{provider}` routes, `OAuthHandler`, `Identity`, GitHub and Google presets plus generic providers, and `cargo loco generate oauth <provider>`. See [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in). |
| `http2` | off | `axum/http2`, `hyper/http2`, `hyper-util/http2` | HTTP/2 without TLS (h2c), for a proxy or a client that speaks it to the app. Browsers speak HTTP/2 over TLS only, which the proxy in front of the app handles. |
| `mailer` | **ON** | `dep:lettre`, `dep:include_dir` | The `Mailer` trait, SMTP and stub delivery, and the `mailer` queue worker. An app that sends no mail leaves it off to skip lettre and its SMTP parser and rustls stack. A config that enables a mailer (`stub: true` or an enabled `smtp` block) fails at boot without it. |
| `cli` | **ON** | `dep:clap`, `dep:rustix`, `dep:loco-gen`, `loco-gen/app-update`, `dep:loco-new`, `dep:include_dir` | The `cargo loco` runtime CLI (`src/cli.rs`), including `cargo loco generate` in debug builds. Off only when embedding Loco as a library. |
| `redis` | off | `dep:bb8-redis`, `dep:bb8`, `dep:redis`, `dep:ulid`, `dep:rustls`, `redis/tokio-rustls-comp`, `redis/tls-rustls-webpki-roots` | The Redis job queue, cache and session store, over plain TCP or TLS (`rediss://`, for managed providers such as ElastiCache, Upstash or Azure Cache) with webpki-bundled roots, so it stays portable to slim/distroless images. |
| `storage-s3` | off | `dep:opendal`, `opendal/services-s3`, `opendal/http-transport-reqwest`, `opendal/auto-register-services` | AWS S3 storage backend. |
| `storage-azure` | off | the same, with `opendal/services-azblob` | Azure Blob storage backend. |
| `storage-gcs` | off | the same, with `opendal/services-gcs` | Google Cloud Storage backend. |
| `notifications` | off | `dep:reqwest` (rustls), `dep:hmac`, `dep:sha2` | The `Notifier` trait (in the prelude), Slack, signed-webhook and email channels, the `notifications` queue worker, and `cargo loco generate notifier <name>`. The email channel also needs `mailer`. See [Send notifications](/docs/how-to/send-notifications). |
| `embedded-assets` | off | (empty — build-time flag) | Embeds the app's `assets/` directory into the compiled binary and swaps the view engine's asset loading accordingly, instead of reading assets from disk at runtime. |
| `compression-full` | off | `tower-http/compression-full` | brotli, deflate and zstd for the `compression` middleware, on top of the always-built gzip. zstd is a C build of libzstd. |
| `console` | off | `cli`, `loco-orm?/console`, `dep:rustyline` | `cargo loco console`, `eval` and `runner`. Needs a database feature. Apps from `loco new` with a database turn it on through their own `console` feature. |

Two more flags are for a `[dev-dependencies]` entry, not for the app itself:

| Flag | Enables | Purpose |
|---|---|---|
| `testing` | `dep:axum-test`, `dep:tree-fs` and the crates the helpers share with Loco | Test harness: request, mailer and database helpers. |
| `testing-html` | `testing`, `dep:scraper` | Adds the `assert_css_*` HTML selector assertions. |

Source: root `Cargo.toml`, and `src/Cargo.toml` for what each one turns on.

## Former names

The flags below are the names used in 1.x. They are kept for one release so existing manifests keep building, and will then be removed. Rename them when you next touch your `Cargo.toml`.

| Former name | Now |
|---|---|
| `db-sqlite` / `db-postgres` | `sqlite` / `postgres` |
| `with-db`, `orm` | no effect — the database comes with `sqlite` or `postgres` |
| `multi-tenancy`, `worker`, `cache_inmem`, `compression`, `macros` | no effect — always built |
| `generators` | `cli` |
| `auth_session`, `auth_session_encrypted` | `auth` |
| `auth_oauth` | `oauth` |
| `worker_redis`, `cache_redis`, `redis_tls` | `redis` |
| `storage_aws_s3` / `storage_azure` / `storage_gcp` | `storage-s3` / `storage-azure` / `storage-gcs` |
| `all_storage` | all three storage features |
| `storage_opendal` | `dep:opendal` only, for `storage::drivers::opendal_adapter` over another OpenDAL service |
| `embedded_assets` | `embedded-assets` |
| `testing-core` | `testing` |

Note that `testing` no longer includes the HTML assertions; add `testing-html` if your tests use `assert_css_*`.

## Interactions

- **A database feature unlocks the `db` subcommands.** `cargo loco db …` is compiled when `sqlite` or `postgres` is on (the `loco_db` cfg, set by `build.rs`). `cargo loco jobs …` is always there, for whichever queue `queue.kind` names.
- **`debug_assertions` (not a Cargo feature) gates `generate`.** `cargo loco generate` is compiled only in debug builds and needs `cli`. It is unavailable in `--release` builds regardless of features.
- **The queue backend is chosen at runtime, among the ones compiled in.** `postgres` builds in the Postgres queue provider, `sqlite` the SQLite one, `redis` the Redis one; which one runs is decided by `queue.kind` (`Postgres`, `Sqlite` or `Redis`) in your app config. Without the matching database feature, `Postgres` or `Sqlite` is an unknown variant when the config loads; `Redis` always parses, and without the `redis` feature the app fails at boot instead. See [Choose a queue backend](/docs/how-to/choose-queue-backend).
- **`auth` is pure Rust.** Loco signs and verifies its HMAC JWTs itself on the RustCrypto `hmac` and `sha2` crates, with a constant-time signature check, so JWT support needs no system C toolchain (e.g. OpenSSL) and pulls no RSA or elliptic-curve code.
- **`oauth` and `notifications` share one HTTP client.** Both bring reqwest 0.12 on rustls + ring; turning on both costs no more than one.

## Disabling defaults

To opt out of the default set (e.g. a DB-less app), depend with `default-features = false` and re-list only the flags you want:

```toml
loco-rs = { version = "...", default-features = false, features = ["cli"] }
```

A Postgres app with a Redis queue:

```toml
loco-rs = { version = "...", default-features = false, features = [
    "postgres", "auth", "mailer", "cli", "redis",
] }
```

Dropping `cli` as well removes `clap`, `loco-gen` and the app templates from the build, at the cost of the `cargo loco` command.

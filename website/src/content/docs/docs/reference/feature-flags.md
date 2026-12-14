---
title: Feature flags
description: "The complete loco-rs Cargo feature matrix: defaults, what each flag enables, and how flags interact."
sidebar:
  order: 4
---

`loco-rs` gates most of its optional functionality behind Cargo features, declared in root `Cargo.toml:41-109`. This page is the exhaustive matrix — every flag, its default state, what it turns on, and how flags interact with each other and with `cargo loco`.

## Defaults

```toml
default = [
    "auth", "cli", "with-db", "cache_inmem", "worker",
    "db-sqlite", "db-postgres", "compression", "generators", "mailer",
]
```

A plain `loco-rs = "..."` dependency (no `default-features = false`) pulls in JWT auth, the `cargo loco` CLI, loco-orm database support, the in-memory cache, the Postgres/SQLite drivers and queue workers, gzip for the `compression` middleware, and `cargo loco generate`. The Redis-backed queue worker (`worker_redis`) is *not* in the default set — opt in explicitly if your app uses a Redis queue.

## The matrix

| Flag | Default | Enables (deps / sub-features) | Purpose |
|---|---|---|---|
| `auth` | **ON** | `dep:hmac`, `dep:sha2`, `dep:base64`, `dep:argon2` | JWT authentication (HS256/HS384/HS512) and `hash::hash_password` / `hash::verify_password`. Pure Rust, so the flag stays self-contained and needs no C toolchain, even when enabled alone with `default-features = false`. |
| `auth_session` | off | `auth`, `axum-extra/cookie-signed`, `dep:cookie` | Signed cookies (`SignedCookies`), the cookie-backed `Session`, and the `CurrentUser<U>` / `MaybeCurrentUser<U>` extractors, all keyed off `auth.session.secret`. Adds no crypto beyond what `auth` already compiles. `auth.session.store: database` needs `with-db`, `redis` needs `cache_redis`. See [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in). |
| `auth_session_encrypted` | off | `auth_session`, `axum-extra/cookie-private` | `EncryptedCookies`: AES-256-GCM cookies the browser can neither read nor change. Adds `aes-gcm`. |
| `auth_oauth` | off | `auth_session_encrypted`, `dep:reqwest` (rustls) | OAuth2 / OpenID Connect sign-in: `/auth/{provider}` routes, `OAuthHandler`, `Identity`, GitHub and Google presets plus generic providers, and `cargo loco generate oauth <provider>`. |
| `cli` | **ON** | `dep:clap` | Enables the `cargo loco` runtime CLI (`src/cli.rs`). |
| `with-db` | **ON** | `dep:loco-orm`, `dep:sqlx`, `loco-orm?/yaml`, `loco-orm?/encryption`, `loco-orm?/fixtures`, `loco-orm?/msgpack`, `loco-gen?/with-db` | loco-orm database support (`loco_rs::orm`, `AppContext::db`, the `Hooks::migrations` hook). Gates the `db` CLI subcommand, seeds, the database cache and session stores, and the DB-dependent generators (`model`, `migration`, `scaffold`). Needs a driver: `db-postgres`, `db-sqlite`, or both. |
| `orm` | off | `with-db` | Alias: the former name of `with-db`, kept so existing `features = ["orm", ...]` manifests keep building. |
| `db-sqlite` | **ON** | `sqlx?/sqlite`, `loco-orm?/sqlite` | SQLite loco-orm/sqlx drivers and the SQLite queue worker backend. Postgres apps currently keep it on: loco-orm does not yet build without the SQLite driver, which is why `loco new` leaves it in a Postgres app's feature list. |
| `db-postgres` | **ON** | `sqlx?/postgres`, `loco-orm?/postgres` | Postgres loco-orm/sqlx drivers, the Postgres queue worker backend, and the Postgres test helpers. Leave it out with `default-features = false` on SQLite-only apps to skip `sqlx-postgres` and its dependencies. |
| `compression` | **ON** | `tower-http/compression-gzip` | The `compression` middleware, gzip only. Enough for the clients that send `Accept-Encoding: gzip`, which is practically all of them. |
| `compression-full` | off | `compression`, `tower-http/compression-full` | The `compression` middleware with brotli, deflate, gzip and zstd. zstd is a C build of libzstd. |
| `generators` | **ON** | `dep:loco-gen` | `cargo loco generate` (debug builds only). `loco-gen` brings a second, Tera 1, template engine through `rrgen`; leaving the feature out keeps it out of the build. |
| `mailer` | **ON** | `dep:lettre`, `dep:include_dir` | The `Mailer` trait, SMTP and stub delivery, and the `mailer` queue worker. An app that sends no mail leaves it off to skip lettre and its SMTP parser and rustls stack. A config that enables a mailer (`stub: true` or an enabled `smtp` block) fails at boot without it. |
| `notifications` | off | `dep:reqwest` (rustls), `dep:hmac`, `dep:sha2` | The `Notifier` trait (in the prelude), Slack, signed-webhook and email channels, the `notifications` queue worker, and `cargo loco generate notifier <name>`. The email channel also needs `mailer`. See [Send notifications](/docs/how-to/send-notifications). |
| `multi-tenancy` | off | `with-db` | Explicit tenant scoping for loco-orm models and queries through `TenantModel` and `TenantQueryExt`. See [Add row-level multi-tenancy](/docs/how-to/multi-tenancy). |
| `testing` | off | `dep:axum-test`, `dep:scraper`, `dep:tree-fs` | Test harness utilities. Enabled alongside `multi-tenancy` for docs.rs, and used by the crate's own `dev-dependencies`. |
| `cache_inmem` | **ON** | none | In-memory cache backend: a map in the process, entries expire, and the least recently used entry goes when `max_capacity` is reached. |
| `cache_redis` | off | `dep:bb8-redis`, `dep:bb8` | Redis-backed cache pool. |
| `worker` | **ON** | `dep:sqlx`, `dep:ulid` | Background job queue/workers: the Postgres backend with `db-postgres`, the SQLite backend with `db-sqlite`. Which one runs is chosen at runtime by `queue.kind` in config (`Postgres` or `Sqlite`), not by a separate feature per database. |
| `worker_redis` | off | `worker`, `dep:redis` | Adds the Redis-backed queue backend on top of `worker` (implies it). Enable this if your app's `queue.kind` is `Redis`. |
| `redis_tls` | off | `redis/tokio-rustls-comp`, `redis/tls-rustls-webpki-roots`, `dep:rustls` | Redis over TLS (`rediss://` URLs) for managed providers such as ElastiCache, Upstash, or Azure Cache. Arms both the worker and the cache Redis paths at once — they share the same `redis` crate — with webpki-bundled roots, so it stays portable to slim/distroless images. Enable it alongside `worker_redis`/`cache_redis` and point the config at a `rediss://` URL; no code changes are needed. |
| `all_storage` | off | `storage_aws_s3` + `storage_azure` + `storage_gcp` | Umbrella flag — turns on every cloud storage backend at once. |
| `storage_opendal` | off | `dep:opendal` | `drivers::opendal_adapter`, for wrapping any OpenDAL service. The cloud backends imply it; the local and in-memory drivers do not need it. |
| `storage_aws_s3` | off | `storage_opendal`, `opendal/services-s3` | AWS S3 storage backend. |
| `storage_azure` | off | `storage_opendal`, `opendal/services-azblob` | Azure Blob storage backend. |
| `storage_gcp` | off | `storage_opendal`, `opendal/services-gcs` | Google Cloud Storage backend. |
| `embedded_assets` | off | (empty — build-time flag) | Embeds the app's `assets/` directory into the compiled binary and swaps the view-engine's asset-loading path accordingly, instead of reading assets from disk at runtime. |

Source: root `Cargo.toml:41-109`.

## Interactions

- **`worker` unlocks the `jobs` subcommand.** `cargo loco jobs` (and its `cancel`/`tidy`/`purge`/`dump`/`import`/`requeue` subcommands) is compiled whenever the `worker` feature is enabled (`#[cfg(feature = "worker")]`, `src/cli.rs:27`). The same cfg gates the `JobStatus` import used by the jobs machinery. Since `worker_redis` implies `worker`, the `jobs` CLI is available for any queue backend — Redis, Postgres, or SQLite.
- **`debug_assertions` (not a Cargo feature) gates `generate`.** The `cargo loco generate` subcommand is compiled only in debug builds (`#[cfg(all(debug_assertions, feature = "generators"))]`). It is unavailable in `--release` builds regardless of which Cargo features are on. `generate` additionally needs the `generators` feature; without it, it is an unrecognized subcommand.
- **Missing features fail loudly.** Without `db-postgres`, `queue.kind: Postgres` is an unknown variant when the config loads. Without `compression`, a `compression` middleware with `enable: true` is a boot error naming the feature. A disabled `compression` middleware needs no feature.
- **`all_storage` is a pure umbrella.** It has no dependency of its own; it just turns on `storage_aws_s3`, `storage_azure`, and `storage_gcp` together.
- **`multi-tenancy` implies `with-db`.** Tenant helpers build on loco-orm; enabling `with-db` alone does not enable them.
- **`auth` is pure Rust.** Loco signs and verifies its HMAC JWTs itself on the RustCrypto `hmac` and `sha2` crates, with a constant-time signature check, so JWT support needs no system C toolchain (e.g. OpenSSL) and pulls no RSA or elliptic-curve code.
- **`with-db` is a prerequisite, not an implication.** Enabling `worker` does not itself pull in `with-db`; the two are independent flags that happen to share the `sqlx` dependency.
- **The queue backend is chosen at runtime, among the ones compiled in.** `worker` builds in the Postgres queue provider with `db-postgres` and the SQLite one with `db-sqlite`; which one actually runs is decided by `queue.kind` (`Postgres` or `Sqlite`) in your app config. `worker_redis` adds the Redis provider, selected the same way with `queue.kind: Redis`. See [Choose a queue backend](/docs/how-to/choose-queue-backend).

## Disabling defaults

To opt out of the default set (e.g. a DB-less app), depend with `default-features = false` and re-list only the flags you want:

```toml
loco-rs = { version = "...", default-features = false, features = ["cli"] }
```

This is the pattern the `loco new` generator itself uses when the app is created without a database (see the CLI reference's app-creation flow): it emits `default-features = false` with `features = ["cli", "generators", "compression"]`, plus `worker_redis` if a Redis-backed queue was selected, `worker` and `db-postgres` if a Postgres-backed queue was selected, or `worker` and `db-sqlite` if a SQLite-backed queue was selected.

A SQLite-only app that wants the smallest build lists the drivers and codecs it uses instead of taking the defaults:

```toml
loco-rs = { version = "...", default-features = false, features = [
    "cli", "with-db", "db-sqlite", "worker", "cache_inmem", "compression", "generators",
] }
```

Dropping `generators` as well removes `loco-gen` from the build, at the cost of `cargo loco generate`.

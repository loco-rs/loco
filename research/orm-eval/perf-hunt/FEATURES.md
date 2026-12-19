# Feature flags: audit and proposal

Scope: `loco-rs`, `loco-orm`, `loco-orm-macros`, `loco-gen`, `loco-new` and the
apps `loco new` writes. Goal: just enough flags, each one a use case a user
would name ("I use Postgres only", "I send email", "I need OAuth login").

Method: every number below is measured, not estimated. A throwaway app with a
path dependency on this checkout, `default-features = false` plus the feature
set under test, `[profile.dev.package."*"] debug = false` (as the starter
writes), the repo's `Cargo.lock`, `RUSTC_WRAPPER=` and `SCCACHE_DISABLE=1`.
For each set: unique crates from `cargo tree`, a clean `cargo build -j4` (wall
time and compiled units), then the extra time and units of the first
`cargo test --no-run`. rustc 1.97, 4 cores. Repeat runs vary by about ±4 s.

## 1. Inventory

### loco-rs

| Feature | Gates (cfg uses in src) | Pulls | Enabled by |
|---|---|---|---|
| `auth` | JWT, API key extractors (12) | hmac, sha2, base64, argon2 | default; starters with a DB |
| `auth_session` | cookie session store (29) | axum-extra/cookie-signed, cookie | — |
| `auth_session_encrypted` | private cookie jar (12) | + cookie-private (aes-gcm) | `auth_oauth` |
| `auth_oauth` | OAuth2 login (6) | + reqwest | — |
| `notifications` | webhook notifications (7) | reqwest, hmac, sha2 | — |
| `mailer` | mailer, templates (48) | lettre, include_dir | default; starters with a DB |
| `cli` | `cargo loco` CLI (3) | clap | default; every starter |
| `generators` | `cargo loco generate` (17) | loco-gen | default; every starter |
| `with-db` | ORM, migrations, fixtures (192) | loco-orm, sqlx, loco-orm yaml/encryption/fixtures/msgpack, loco-gen/with-db | default; DB starters |
| `orm` | alias of `with-db` (0) | — | CI only |
| `db-sqlite` | SQLite driver (14) | sqlx/sqlite, loco-orm/sqlite | default; sqlite starter, sqlite queue |
| `db-postgres` | Postgres driver (20) | sqlx/postgres, loco-orm/postgres | default; pg starter, pg queue |
| `multi-tenancy` | tenant scoping (3) | implies `with-db` | — |
| `worker` | background queue (21) | sqlx, ulid | default; starters with a queue |
| `worker_redis` | Redis queue (7) | + redis | Redis-queue starter |
| `cache_inmem` | in-memory cache (23) | nothing (dashmap is unconditional) | default; every starter |
| `cache_redis` | Redis cache (24) | bb8, bb8-redis, redis | — |
| `redis_tls` | nothing (0) | redis rustls, rustls | — |
| `compression` | gzip middleware (3) | tower-http gzip | default; every starter |
| `compression-full` | br/deflate/zstd (0, dep features only) | more codecs | — |
| `storage_opendal` | opendal driver (10) | opendal | the three below |
| `storage_aws_s3` / `storage_azure` / `storage_gcp` | backends (7 / 4 / 4) | opendal services | — |
| `all_storage` | (0) | the three backends | CI |
| `embedded_assets` | assets baked into the binary (14) | — | starter "embedded" option |
| `macros` | `loco-macros` re-export (2) | loco-macros | every starter (template adds it) |
| `testing` | `testing-core` + `testing-html` (0) | — | — |
| `testing-core` | test harness (10) | axum-test, tree-fs | starter dev-dependency |
| `testing-html` | HTML assertions (3) | scraper | — |

Default: `auth, cli, with-db, cache_inmem, worker, db-sqlite, db-postgres,
compression, generators, mailer`.

### loco-orm

| Feature | Gates (cfg uses) | Pulls | Enabled by |
|---|---|---|---|
| `sqlite` | driver (62) | sqlx/sqlite, loco-orm-sqlite-ffi | loco-rs `db-sqlite` |
| `postgres` | driver (71) | sqlx/postgres, bigdecimal | loco-rs `db-postgres` |
| `yaml` | YAML fixtures/IO (6) | serde_yaml | loco-rs `with-db` |
| `encryption` | encrypted columns (11) | aes-gcm | loco-rs `with-db` |
| `fixtures` | fixture loader (1) | yaml + encryption | loco-rs `with-db` |
| `msgpack` | msgpack columns (1) | yaml + encryption | loco-rs `with-db` |
| `guide` | doctest-only guide module (15) | — | docs builds |

Default: everything except `guide`. loco-rs uses `default-features = false`
and then forces yaml/encryption/fixtures/msgpack on via `with-db`, so through
loco-rs none of these four can be turned off. Inside loco-rs `yaml` costs
nothing extra: loco-rs already depends on the same YAML crate unconditionally.

### Other crates

- `loco-gen`: `with-db = []` (24 cfg uses), only set through loco-rs `with-db`.
- `loco-new`: `test-wizard = []`. **Dead**: the only reference is a
  commented-out `// #[cfg(feature = "test-wizard")]` in
  `loco-new/tests/wizard/new.rs:22`.
- `loco-orm-macros`, `loco-macros`, `loco-orm-sqlite-ffi`: no features.

### What starters write (`loco-new/src/settings.rs`, `base_template/Cargo.toml.t`)

| Starter choice | loco-rs features |
|---|---|
| DB sqlite | default minus `db-postgres`, + `macros` |
| DB postgres | default minus `db-sqlite`, + `macros` |
| No DB | `cli, generators, compression, cache_inmem, macros` |
| Queue Redis / Postgres / SQLite | + `worker_redis` / `worker,db-postgres` / `worker,db-sqlite` |
| Embedded assets | + `embedded_assets` |
| dev-dependency | `testing-core` |

Auth and mailer code is always generated when a DB is chosen; there is no
starter question for either.

### What CI builds alone

- `cargo hack check --each-feature --exclude-features orm` (loco-rs). The
  comment says `orm` is excluded because it needs a `db-*` driver; `orm` is now
  an alias of `with-db`, and `with-db` and `multi-tenancy` have the same
  problem (see 3.4) but are not excluded.
- `--lib --no-default-features --features auth_session,cache_redis`.
- Several fixed sets (`orm,auth,cli,worker,mailer,db-sqlite,db-postgres,testing-core`
  and a wide `--lib` set) and `--all-features` jobs.
- loco-gen and loco-new workflows: `--all-features` only. loco-orm: built with
  both drivers by its conformance crates; nobody builds a single driver alone.

## 2. Cost (clean dev build, -j4)

| App feature set | Crates (with dev) | Build | First `cargo test` extra (units) |
|---|---|---|---|
| no DB, starter set | 215 (230) | 38.0 s | 17–18 s (26) |
| no DB, `cli,cache_inmem` only | 202 | 37.6 s | — |
| no DB, no generators | 211 | 35.7 s | — |
| no DB, no compression | 207 | 34.2 s | — |
| no DB, no macros | 214 | 34.9 s | — |
| no DB + mailer | 236 | 44.4 s | — |
| **sqlite starter** | 310 (323) | 88.6–96.1 s | 54.3 s (25) |
| sqlite, no mailer | 302 | 85.9 s | 50.2 s |
| sqlite, no auth | 302 | 87.3 s | 51.0 s |
| sqlite, no generators | 308 | 87.6–91.5 s | — |
| sqlite, no worker | 309 | 90.4 s | — |
| sqlite + `testing` (html) as dev feature | 310 (353) | 88.6 s | 68.2 s (85) |
| sqlite + `auth_oauth` | 317 | 101.5 s | 33.6 s (13) |
| **postgres starter** | 316 (329) | 92.9–93.4 s | 53.1–55.8 s (24) |
| both drivers (current default) | 323 (336) | 100.0 s | 63.7 s (26) |
| loco-orm alone, sqlite, no extras | 142 | 52.8 s | — |
| loco-orm alone, sqlite + yaml/msgpack/encryption/fixtures | 161 | 56.3 s | — |

Target dir: ~0.9 GB without a DB, ~2.1 GB with sqlite.

Per-subsystem deltas (against the matching starter):

| Subsystem | Build time | Crates |
|---|---|---|
| a database (no DB → sqlite) | **+51 s** | +95 |
| second driver (sqlite → both) | +4–11 s | +13 (pg) |
| mailer | ~6 s | +21 (lettre, rustls/ring/webpki stack, …) |
| OAuth | ~+5–13 s | +7 (reqwest, hyper-rustls, …) |
| auth (JWT) | ≤ 5 s (noise) | +8 |
| generators, compression, macros, worker, cache_inmem | ≤ 3 s each (noise) | 1–8 each |
| loco-orm yaml/msgpack/encryption/fixtures | ~3.5 s standalone, less in loco-rs | +19 standalone |

Postgres adds bigdecimal, num-bigint, stringprep, unicode-normalization,
whoami and friends; SQLite adds libsqlite3-sys (C build), flume and the FFI
crate.

## 3. Findings

### 3.1 Dead or no-op flags
- `loco-new/test-wizard`: dead (commented-out sole use).
- `redis_tls`: zero cfg uses; it only flips dependency features.
- `cache_inmem`: gates code but pulls no dependency; every starter enables it.
- `orm`: alias of `with-db`, used only by CI.
- `testing`, `all_storage`, `compression-full`: pure bundles (fine, but see 4).

### 3.2 Flags nobody toggles independently
- loco-orm `yaml`, `msgpack`, `encryption`, `fixtures`: forced on by `with-db`,
  never off through loco-rs.
- `with-db` vs `db-*`: no valid app enables one without the other; `with-db`
  alone does not compile (3.4).
- `macros`: every starter adds it.
- `cli`, `generators`, `compression`, `cache_inmem`: every starter, DB or not.
- `worker` + driver: the queue choice already implies the driver.
- `storage_opendal`: never chosen by itself; only via a backend.

### 3.3 Flags that save under the noise floor
`generators`, `compression`, `macros`, `worker`, `cache_inmem` each save ≤ 3 s
on a clean build — inside run-to-run variation. They are not worth a flag on
build-time grounds; keep one only if it is also a real use case.

### 3.4 Combinations that do not compile
- loco-orm with no driver: the intended `compile_error!` ("loco-orm needs at
  least one of the features `sqlite` and `postgres`") fires, followed by a
  cascade of ~30 E0004 (non-exhaustive match on `&driver::Pool`, `&mut Conn`,
  `&RowInner`) and E0282 errors. So `yaml`, `msgpack`, `encryption`,
  `fixtures`, `guide` each fail `cargo hack --each-feature` and every
  `--feature-powerset --depth 2` pair without a driver. The single message is
  right; the cascade buries it.
- loco-rs `with-db` alone, `orm` alone, `multi-tenancy` alone, and
  `with-db,worker`: same failure through loco-orm (33 errors).
  `cargo hack check -p loco-rs --lib --each-feature --no-dev-deps` stops at
  `multi-tenancy` (20/33). CI excludes only `orm`, so its `--each-feature`
  step should hit `with-db` (not verified against a CI run here).
- Checked and fine: `worker`, `db-sqlite` alone, `with-db,db-sqlite,auth_session`,
  `with-db,db-postgres,multi-tenancy`, `mailer,worker`, `notifications,mailer`.

### 3.5 Test-vs-build feature unification
The first `cargo test` after `cargo build` recompiles 24–26 units and costs
**54 s on the sqlite starter** (more than half a clean build). Cause: the
`testing-core` dev-dependency (axum-test) turns on

- `hyper/client`, `hyper-util/client` + `client-legacy`,
- `futures-channel/default`, plus `anyhow`,

which changes the feature set of hyper, hyper-util, axum, axum-extra,
axum-client-ip, sqlx-sqlite, sqlx, loco-orm-sqlite-ffi, loco-orm and loco-rs,
so all of them rebuild.

Measured fix (in the app, adding those three dependency features as normal
deps so build and test agree): build unchanged (88.2 s, +2 crates), first
`cargo test` **54 s → 25 s, 25 → 13 units**; no-DB 17 s → 16.6 s. What remains
is loco-rs itself recompiling because its own `testing-core` feature flips; a
separate test-helper crate would remove that too (not measured).

`testing-html` (scraper) is far worse: 85 units / 68 s on first test, because
it pulls html5ever/selectors and unifies more of syn, icu, url.

## 4. Proposal

### Principles (from BUILDTIME-RESEARCH.md, last section)
Defaults = what a typical new app needs (axum). A few use-case flags over the
plumbing (Bevy). No empty default (tokio), no runtime×TLS×DB matrix (sqlx,
SeaORM), no "must pick exactly one" (Leptos, Dioxus). A flag must be a
subsystem a user would name **and** cost something measurable.

### Target flag set (loco-rs)

| Flag | Default | Use case | Replaces |
|---|---|---|---|
| `sqlite` | **on** | "I use SQLite" — ORM, migrations, fixtures, SQLite driver, DB queue | `db-sqlite`, `with-db`, `orm` |
| `postgres` | off | "I use Postgres" — same, Postgres driver | `db-postgres` |
| `auth` | **on** | "users log in" — JWT, API keys, session cookies (signed + encrypted) | `auth`, `auth_session`, `auth_session_encrypted` |
| `oauth` | off | "log in with Google/GitHub" | `auth_oauth` |
| `mailer` | **on** | "I send email" | `mailer` |
| `redis` | off | "I run Redis" — Redis queue, Redis cache, TLS | `worker_redis`, `cache_redis`, `redis_tls` |
| `storage-s3` / `storage-azure` / `storage-gcs` | off | "files go to S3/Azure/GCS" | `storage_aws_s3`, `storage_azure`, `storage_gcp`, `storage_opendal`, `all_storage` |
| `notifications` | off | "I post webhooks" | `notifications` |
| `embedded-assets` | off | "single binary with assets" | `embedded_assets` |
| `compression-full` | off | "br/zstd responses" | `compression-full` |
| `cli` | **on** | expert opt-out for library/embedded use | `cli` |
| `testing` (dev) | — | test harness, no HTML | `testing-core` |
| `testing-html` (dev) | — | HTML assertions | `testing-html` |

No DB = `default-features = false, features = ["cli"]` (plus `auth`/`mailer`
if wanted). Either driver can be on, or both; neither is a valid no-DB app, so
there is no exclusive choice.

**Made unconditional** (no flag): `cache_inmem`, `macros`, `generators`,
`compression` (gzip), `worker` (in-process + DB queue; Redis via `redis`),
`multi-tenancy` (with any driver), and loco-orm `yaml`, `msgpack`,
`encryption`, `fixtures`. Each costs ≤ 3 s; none is a use case anyone turns
off.

**Removed**: `loco-new/test-wizard` (dead), `orm`, `with-db`, `all_storage`,
`storage_opendal`, `redis_tls` (as names; see aliases).

**Internal, not user-facing**: loco-orm keeps `sqlite`, `postgres` and
`guide`; loco-gen keeps `with-db`, set by loco-rs `sqlite`/`postgres`.

Result: 13 user flags (from 31), 4 on by default. Under Bevy's ~10-flag
threshold for bundles per axis, so no collections needed.

Default = `sqlite, auth, mailer, cli`: the sqlite starter minus postgres.
That build is the measured sqlite starter (88–96 s) instead of today's
both-drivers default (100 s, +13 crates).

### What `loco new` writes
Always an explicit list with `default-features = false`, so the template does
not depend on the default:

| Choice | features |
|---|---|
| SQLite | `cli, sqlite, auth, mailer` |
| Postgres | `cli, postgres, auth, mailer` |
| No DB | `cli` |
| Redis queue | + `redis` |
| Embedded assets | + `embedded-assets` |
| dev-dependency | `testing` |

### Fixing the test rebuild
1. loco-rs: enable `hyper/client`, `hyper-util/client-legacy` and
   `futures-channel/default` in its normal dependencies (they are already in
   the tree via reqwest/lettre in most apps; cost measured at +2 crates, 0 s).
   Halves the first `cargo test` (54 → 25 s).
2. Later, optional: move the test harness to a `loco-testing` crate so loco-rs
   itself does not rebuild for tests.

### loco-orm without a driver
Keep the `compile_error!`, and stop the cascade: make `driver::Pool`, `Conn`
and `RowInner` carry an uninhabited variant (or gate the modules that match on
them) when no driver is on, so the user sees one error that names the
features. Then `cargo hack --each-feature` on loco-orm can run with
`--at-least-one-of sqlite,postgres`.

### Migration
For one release, keep old names as aliases that print nothing but map to the
new ones:

```toml
db-sqlite = ["sqlite"]
db-postgres = ["postgres"]
with-db = []                       # no-op; a driver flag now implies the ORM
orm = []
auth_session = ["auth"]
auth_session_encrypted = ["auth"]
auth_oauth = ["oauth"]
worker = []                        # now unconditional
worker_redis = ["redis"]
cache_redis = ["redis"]
redis_tls = ["redis"]
cache_inmem = []
macros = []
generators = []
compression = []
multi-tenancy = []
storage_opendal = []
storage_aws_s3 = ["storage-s3"]
storage_azure = ["storage-azure"]
storage_gcp = ["storage-gcs"]
all_storage = ["storage-s3", "storage-azure", "storage-gcs"]
embedded_assets = ["embedded-assets"]
testing-core = ["testing"]
```

One semantic change needs a release note: `with-db` alone used to mean "ORM,
pick a driver"; now a driver flag is the only way in. Apps written by
`loco new` already list a driver, so they keep compiling. Remove the aliases
the release after; update `docs/reference/feature-flags.md` and the ~20 doc
pages that name features, and the `LOCO_DEFAULT_FEATURES` mirror in loco-new.

CI after the change: `cargo hack check --each-feature` with no exclusions
(every flag compiles alone), plus `--feature-powerset --depth 2` over the 13
user flags.

### Comparison
- **axum**: 13 features, 9 on by default; defaults = a typical HTTP app, rare
  protocols opt in. The proposal follows this (4 of 13 on).
- **sqlx**: 44 features crossing runtime × TLS × database; the matrix is the
  main complaint. Loco hides runtime/TLS (tokio + rustls fixed) and exposes
  only the database axis.
- **Bevy 0.18**: hundreds of low-level flags under a few `2d`/`3d`/`ui`
  bundles. Loco is small enough that the use-case flags are the bundles.
- **Dioxus/Leptos**: mutually exclusive platform features with no working
  default; the proposal has none (both drivers may be on, default compiles).

---
title: Generators & field types
description: Every `cargo loco generate <kind>` component, its exact CLI syntax and output files, plus the complete field-type mini-language used by model/migration/scaffold generators.
sidebar:
  order: 3
---

`cargo loco generate <kind>` (alias `cargo loco g <kind>`) scaffolds application code from templates baked into the `loco-gen` crate. The `generate` subcommand itself is compiled only under `#[cfg(debug_assertions)]` (`src/cli.rs:140`) — it is available in ordinary (dev/debug) builds but is compiled out of `--release` binaries. The kinds that touch the database (`model`, `migration`, `scaffold`) are additionally gated behind a database feature (`sqlite`, on by default, or `postgres`) — see [feature flags](/docs/reference/feature-flags).

This page is the exhaustive dictionary of generator kinds and the field-type mini-language (`name:type`) they all share. It transcribes `loco-gen/src/lib.rs` (the `Component` enum), `loco-gen/src/column.rs` (the field-type/column model), `loco-gen/src/infer.rs` (naming/inflection conventions), and `src/cli.rs` (the CLI surface), re-verified against `HEAD`.

## Generator kinds

`Component` enum: `loco-gen/src/lib.rs:237`. CLI subcommand enum `ComponentArg`: `src/cli.rs:175` (also gated `#[cfg(debug_assertions)]`).

| Kind | CLI syntax | Feature gate | Notes |
|---|---|---|---|
| **model** | `cargo loco generate model <name> [field:type ...] [--without-tz]` | `sqlite` or `postgres` | Creates a `#[model]` struct in `src/models/<plural>.rs`, a migration in `src/migrations/` (registered in `src/migrations/mod.rs`), and a model test. `lib.rs:239`, `cli.rs:197` |
| **migration** | `cargo loco generate migration <name> [field:type ...] [--without-tz]` | `sqlite` or `postgres` | Standalone migration file in `src/migrations/`, registered in `src/migrations/mod.rs`; no model. Name-based operation inference (create/add/remove/join) — see [Migration-name inference](#migration-name-inference). `lib.rs:250`, `cli.rs:250` |
| **scaffold** | `cargo loco generate scaffold <name> [field:type ...] [--without-tz] [--no-auth]` | `sqlite` or `postgres` | Full CRUD: model, migration, views, controller, routes, and a model test — plus typed React hooks/pages when the app has a `frontend/`. Adaptive, no kind flag. `lib.rs:102`, `cli.rs:268` |
| **authentication** | `cargo loco generate authentication` | `sqlite` or `postgres` | Sign-in with email and password, as Rails 8's generator: `User` and `Session` models, their migration, `sessions` and `passwords` controllers, `PasswordsMailer` and the job that sends its mail, request tests, and the wiring in `app.rs` and `config/`. See [Authentication](#authentication) |
| **oauth** | `cargo loco generate oauth <provider>` | none | See [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in) |
| **controller** | `cargo loco generate controller <name> [action ...] [--auth]` | none | Controller (JSON API) + routes + a request test only — no model/migration. `lib.rs:117`, `cli.rs:299` |
| **task** | `cargo loco generate task <name>` | none | One-off/CLI task stub with a test, registered in `Hooks::tasks`. |
| **scheduler** | `cargo loco generate scheduler` | none | Writes `config/scheduler.yaml`. `lib.rs:288` |
| **job** | `cargo loco generate job <name>` | none | `Job` in `src/jobs/` with a test, registered in `Hooks::jobs`. |
| **mailer** | `cargo loco generate mailer <name>` | none | Mailer struct in `src/mailers/<name>.rs` + embedded `welcome/{subject,html,text}.t` templates. `lib.rs:293` |
| **notifier** | `cargo loco generate notifier <name>` | none (the app needs the `notifications` feature, which it enables in `Cargo.toml`) | Notifier struct in `src/notifiers/<name>.rs`, registered in `src/notifiers/mod.rs`, plus a `notifications:` block in `config/*.yaml`. See [Send notifications](/docs/how-to/send-notifications). |
| **data** | `cargo loco generate data <name>` | none | Data-loader struct + a `data/<name>/data.json` static file. `lib.rs:297` |
| **deployment** | `cargo loco generate deployment <docker\|nginx\|lambda>` | none | `kind` is a **positional** value, not a `--kind` flag (see [Deployment](#deployment)). |
| **override** | `cargo loco generate override [template_path] [--info]` | none | Copies built-in templates into the app's `.loco-templates/` so you can customize them. `cli.rs:373` |

### Model, migration, scaffold

All three take `name` and a list of `field:type` pairs (the [field-type mini-language](#field-type-mini-language) below), and accept `--without-tz` to omit the `created_at`/`updated_at` timestamp columns. `created_at`, `updated_at`, `create_at`, `update_at` field names are silently skipped if you pass them explicitly (`IGNORE_FIELDS`, `loco-gen/src/model.rs:16`) — they're generated automatically.

```bash
# empty model
cargo loco generate model posts

# model with fields
cargo loco generate model posts title:string! content:text

# model with a belongs-to reference (adds a `director_id` FK column on `movies`)
cargo loco generate model movies long_title:string director:references award:references:prize_id

# migration adding columns to an existing table
cargo loco generate migration AddNameAndAgeToUsers name:string age:int

# scaffold (model + views + controller; adds React hooks/pages if the app has a frontend/)
cargo loco generate scaffold posts title:string! user:references
```

After generating a `model`, `migration` or `scaffold`, apply it with `cargo loco db migrate`. There is nothing else to regenerate: the `#[model]` struct is the definition, and the generator never runs a database command for you. A `references` field also gets a `#[belongs_to]` on the new model and a matching `#[has_many]` injected into the target model.

### Authentication

`cargo loco generate authentication` needs a database, and stops without writing anything when `src/models/user.rs`, `users.rs` or `session.rs` exists. A new app with a database already has its output.

The app's shape decides the flavour. With `src/initializers/view_engine.rs` it writes HTML forms (`/session/new`, `/passwords/new`) and sets `auth.strategies: [session]`. In an [Inertia app](/docs/how-to/build-an-inertia-app) it writes the same as React pages in `frontend/src/pages/`. Otherwise, a JSON API (`/api/session`, `/api/passwords`) that answers a JWT naming a row in `sessions`, with `strategies: [jwt]`.

It adds `routes.layer(RequireAuthentication)` to `src/routes.rs`, so every route needs a signed-in user except the ones drawn in `routes.allow_unauthenticated(..)`, where the sign-in routes go. It also writes `tests/requests/prepare_data.rs` (`sign_in_ann`), which scaffolded request tests use. See [Protect a route](/docs/how-to/jwt-auth).

Once an app has `src/models/user.rs` and `session.rs`, `scaffold` and `controller` write no `auth::JWT` argument: the routes are protected by `RequireAuthentication`. A `references` column to `user` makes the scaffold take `CurrentUser<User>` and scope rows to that user, and `--no-auth` draws the routes in `routes.allow_unauthenticated(..)`.

### Scaffold / controller kind

**There is no kind flag.** The 1.0 generators are adaptive: `controller` always generates a JSON API controller, and `scaffold` generates the JSON API plus — when the app has a `frontend/` (a clientside React SPA) — typed React Query hooks and pages for the resource. In an [Inertia app](/docs/how-to/build-an-inertia-app) it generates a controller that renders Inertia pages, and those pages, instead of the JSON API. Headless apps get the backend only. Scaffold detects this from `frontend/src/routes.tsx` (`src/cli.rs`, `Component::Scaffold { frontend }`). For what the frontend half generates and how the TypeScript types stay in sync with your Rust views, see [Build a typed React SPA](/docs/how-to/build-a-spa).

### Authentication on generated routes

**In an app without `generate authentication`** (in one with it, see [Authentication](#authentication)):

A **scaffold is authenticated by default**: all five CRUD handlers take an `auth::JWT` extractor, so an anonymous request answers `401 Unauthorized`. This is deliberate — a scaffolded resource is backed by a real table, and shipping it open by accident is the more expensive mistake. Pass **`--no-auth`** to generate the same controller with public routes:

```bash
# authenticated (default) — requires `Authorization: Bearer <token>`
cargo loco generate scaffold posts title:string!

# public
cargo loco generate scaffold posts title:string! --no-auth
```

The authenticated scaffold prints a one-line reminder that its routes require a JWT, and points at `--no-auth`; `--no-auth` itself prints only the plain "controller was added" line (the note sits inside an `{% if auth %}` in `scaffold/api/controller.t:3`). Either way the React frontend half is unchanged: the SPA sends its bearer token when it has one, and a public API ignores it.

A generated **controller is public by default** — it has no model behind it yet, so there is nothing to protect until you write the handler bodies. **`--auth`** is the opt-in mirror, adding the same `auth::JWT` extractor to every handler (and generating a request test that asserts the route rejects anonymous callers):

```bash
cargo loco generate controller posts --auth
```

To add or remove auth after generating, add or delete the `_auth: auth::JWT,` argument on the handlers you care about — nothing else in the controller depends on it. For how the token is issued and where it is read from, see [JWT authentication](/docs/how-to/jwt-auth) and [JWT locations](/docs/how-to/jwt-locations).

The pre-1.0 `--api` / `--html` / `--htmx` flags (and `-k/--kind`, plus the `ScaffoldKind` enum) were removed with the adaptive rebuild. For backward compatibility the generators still **accept** `--api` (a no-op — it's the headless default) and `--html`/`--htmx` (which error with a pointer to the React SPA frontend that replaced server-rendered views), so existing tutorials and scripts don't fail with a clap `unexpected argument` error (`warn_legacy_scaffold_kind`, `src/cli.rs`).

### Deployment

`DeploymentKind` in `loco-gen` carries generator data (`loco-gen/src/lib.rs:57-75`):

```rust
pub enum DeploymentKind {
    Docker { copy_paths: Vec<PathBuf>, is_client_side_rendering: bool },
    Nginx { host: String, port: i32 },
    Lambda { db: bool, include_paths: Vec<PathBuf> },
}
```

but the **CLI-facing** enum (`src/cli.rs:568-573`) is a plain `clap::ValueEnum { Docker, Nginx, Lambda }` taken as a positional argument — every payload field (`copy_paths`, `is_client_side_rendering`, `host`, `port`, and Lambda's `db` + `include_paths`) is derived from the app's own `config/*.yaml` and filesystem at generation time, not passed on the command line:

```bash
cargo loco generate deployment docker   # writes Dockerfile, .dockerignore
cargo loco generate deployment nginx    # writes nginx/default.conf
cargo loco generate deployment lambda   # writes src/bin/lambda.rs, adds lambda_http
```

### Override

Copies a built-in `.t` template (or a whole folder) into the local `.loco-templates/` directory (`DEFAULT_LOCAL_TEMPLATE`, `loco-gen/src/template.rs:8`) so subsequent generation runs use your copy instead of the built-in one. Delete the local copy to revert to the built-in template.

```bash
# list all overridable templates
cargo loco generate override

# override one file
cargo loco generate override scaffold/api/controller.t

# override every template under a folder
cargo loco generate override scaffold/frontend

# preview what --info would show for a folder, without copying
cargo loco generate override scaffold/api --info

# override everything
cargo loco generate override .
```

## Field-type mini-language

Every `field:type` argument to `model`/`migration`/`scaffold` is resolved in `loco-gen/src/column.rs` — the `parse_column` function and the `ScalarType` enum. Transcribed in full below (re-verified against `HEAD`).

**Suffix convention:** no suffix = nullable `Option<T>`; **`!`** = required (non-null); **`^`** = unique (implies non-null). Not every base type has all three variants — `bool`, `tstz`, and `json` have no `^` (unique) form.

Writing both (`string!^`, `string^!`) is accepted and means the same as `^` alone, since `^` already implies non-null. On a parametrized type either flag may also ride on the base name ahead of the parameters — `decimal_len!:8:24` and `decimal_len:8:24!` are the same column.

**1.0 change:** `int` now maps to **`i64` / `BIGINT`** (`bigint`), matching the framework's i64 primary keys. Pre-1.0, `int` was `i32`. `unsigned` is an alias of `big_unsigned` (also i64). Use `small_int`/`small_unsigned` if you specifically need 16-bit columns.

| `type` (suffix variants) | Rust type | Migration column call | Arity |
|---|---|---|---|
| `uuid` / `uuid!` / `uuid^` | `Option<Uuid>` / `Uuid` / `Uuid` | `t.uuid(..)` | — |
| `string` / `string!` / `string^` | `Option<String>` / `String` / `String` | `t.string(..)` | — |
| `text` / `text!` / `text^` | `Option<String>` / `String` / `String` | `t.text(..)` | — |
| `small_int` / `!` / `^` | `Option<i16>` / `i16` / `i16` | `t.small_integer(..)` | — |
| `small_unsigned` / `!` / `^` | `Option<i16>` / `i16` / `i16` | `t.small_integer(..)` — same as `small_int`, see below | — |
| `int` / `!` / `^` **(⚠ i64, was i32 pre-1.0)** | `Option<i64>` / `i64` / `i64` | `t.bigint(..)` | — |
| `big_int` / `!` / `^` (alias of `int`) | `Option<i64>` / `i64` / `i64` | `t.bigint(..)` | — |
| `unsigned` / `!` / `^` (alias of `big_unsigned`) | `Option<i64>` / `i64` / `i64` | `t.bigint(..)` | — |
| `big_unsigned` / `!` / `^` | `Option<i64>` / `i64` / `i64` | `t.bigint(..)` | — |
| `float` / `!` / `^` | `Option<f32>` / `f32` / `f32` | `t.float(..)` | — |
| `double` / `!` / `^` | `Option<f64>` / `f64` / `f64` | `t.double(..)` | — |
| `decimal` / `!` / `^` | `Option<Decimal>` / `Decimal` / `Decimal` | `t.decimal_unbounded(..)` | — |
| `decimal_len` / `!` / `^` | `Option<Decimal>` / `Decimal` / `Decimal` | `t.decimal(.., p, s)` | **2** (precision, scale) |
| `bool` / `!` (no `^`) | `Option<bool>` / `bool` | `t.boolean(..)` | — |
| `tstz` / `!` (no `^`) | `Option<Timestamp>` / `Timestamp` | `t.timestamp(..)` | — |
| `date` / `!` / `^` | `Option<Date>` / `Date` / `Date` | `t.date(..)` | — |
| `time` / `!` / `^` | `Option<Time>` / `Time` / `Time` | `t.time(..)` | — |
| `date_time` / `!` / `^` | `Option<NaiveDateTime>` / `NaiveDateTime` / `NaiveDateTime` | `t.datetime(..)` | — |
| `json` / `!` (no `^`) | `Option<orm::Json<serde_json::Value>>` / `orm::Json<serde_json::Value>` | `t.json(..)` | — |
| `jsonb` / `!` / `^` | as `json` | `t.jsonb(..)` (`json` on SQLite) | — |
| `blob` / `!` / `^` | `Option<Vec<u8>>` / `Vec<u8>` / `Vec<u8>` | `t.binary(..)` | — |
| `money` / `!` / `^` | `Option<Decimal>` / `Decimal` / `Decimal` | `t.decimal(.., 19, 4)` | — |
| `binary_len` / `!` / `^` | `Option<Vec<u8>>` / `Vec<u8>` / `Vec<u8>` | `t.binary(..)` (the length is not kept) | **1** (length) |
| `var_binary` / `!` / `^` | `Option<Vec<u8>>` / `Vec<u8>` / `Vec<u8>` | `t.binary(..)` (the length is not kept) | **1** (length) |
| `array` / `!` / `^` | `Option<Vec<T>>` (see below) | `t.array(.., \|e\| { e.<element>(); })` | **1** (element type) |
| `enum` / `!` / `^` | `Option<T>` / `T` / `T`, where `T` is a `#[db_enum]` named model + column (`status` on `posts` → `PostStatus`) | `t.enum_text(.., ["draft", "published"])` | **1** (comma-separated values, e.g. `status:enum:draft,published`) |

The suffix becomes a modifier on the call: no suffix adds `.null()`, `^` adds `.unique()`. On text columns `!` and `^` also add `#[validate(presence)]` / `#[validate(uniqueness)]` to the model field (`Column::orm_validate`). The calls come from `Column::orm_call` and `Column::orm_rust_type` in `loco-gen/src/column.rs`.

`decimal`, `money`, and `decimal_len` all resolve to the same Rust type (`rust_decimal::Decimal`); the column call distinguishes the SQL representation. `decimal_len` and `money` also put `#[column(decimal(p, s))]` on the model field, so a value is rounded to the column's scale when it is assigned, as in Rails.

`small_unsigned` deliberately emits a **signed** `small_integer` column (`loco-gen/src/column.rs`). Neither SQLite nor Postgres has native unsigned integers, so the model and view field is `i16` on both backends.

### Enums

`enum` takes its values as a single comma-separated parameter: `status:enum:draft,published,archived`. The column is a text column with a CHECK over those values (`t.enum_text(..)`). The model file gets a `#[db_enum(text, crate = loco_rs::orm)]` Rust enum named after the model and column (`status` on `posts` → `PostStatus`), one variant per value, and the field is typed with it. The scaffold also generates a matching enum of the same name next to the view — `#[serde(rename_all = "snake_case")]`, `From` impls to and from the model enum, and a ts-rs export for the frontend — and the scaffolded form renders the field as a `<select>` over those values.

### Arrays

`array`/`array!`/`array^` take one parameter — the element type — written as a second colon segment: `tags:array:string`, `scores:array!:int`. Valid element types (per `array_inner_from_name` in `loco-gen/src/column.rs`) are `string`, `int`, `big_int`, `float`, `double`, `bool`, generating `Option<Vec<T>>` where `T` is:

| element | Rust `T` |
|---|---|
| `string` | `String` |
| `int` | `i64` |
| `big_int` | `i64` |
| `float` | `f32` |
| `double` | `f64` |
| `bool` | `bool` |

**Note:** array element types are consistent with the scalars in 1.0 — `array:int` generates a 64-bit array (`e.bigint()`, element type `i64`), matching the scalar `int` → `i64` change. Arrays are PostgreSQL-only: loco-orm rejects an array column on SQLite.

### References (belongs-to foreign keys)

A field typed `references` (not in the table above — handled separately in `loco-gen/src/infer.rs:29-54`) generates `t.references("<name>_id", "<names>").foreign_key(true)` (plus `.null()` for `references?`) instead of a regular column, and a `#[belongs_to]` on the model (`#[belongs_to(name: Target, optional)]` for `references?`). The attribute adds the `name_id: Id<Target>` field (`Option<Id<Target>>` when optional) itself; the struct declares none:

| Syntax | Meaning |
|---|---|
| `name:references` | Required FK to the `names` table, column `name_id` |
| `name:references:custom_id` | Required FK, explicit FK column name `custom_id` |
| `name:references?` | Nullable FK to the `names` table |
| `name:references?:custom_id` | Nullable FK, explicit FK column name |

Example: `director:references award:references:prize_id` on a `movies` model adds a required `director_id` FK to `directors` and a required `prize_id` FK to `awards`.

## Migration-name inference

For `cargo loco generate migration <Name> ...`, `guess_migration_type` (`loco-gen/src/infer.rs:56`) pattern-matches the **snake_cased** migration name to decide what to scaffold:

| Name pattern | Inferred operation |
|---|---|
| `Create<Table>` | `CreateTable` |
| `Add<ref>RefTo<Table>` | `AddReference` |
| `Add<Columns>To<Table>` | `AddColumns` |
| `Remove<Columns>From<Table>` | `RemoveColumns` |
| `Rename<Old>To<New>On<Table>` | `RenameColumn` (takes no `field:type` arguments — the column keeps its type) |
| `CreateJoinTable<A>And<B>` | `CreateJoinTable` — both sides are singularized (`loco-gen/src/infer.rs`), then the template (`loco-gen/src/migration.rs:53-60`) calls `s.create_join_table(<plural a>, <plural b>, ..)`, which names the table after both plurals sorted. So `CreateJoinTableUsersAndGroups` creates the table **`groups_users`**, with `group_id` and `user_id` key columns |
| anything else | `Empty` |

```bash
# renames movies.title to movies.name; `s.rename_column` is reversible, so `db down` renames it back
cargo loco generate migration RenameTitleToNameOnMovies
```

Multi-word names work — `RenameFirstNameToGivenNameOnUserProfiles` — because the parser anchors on the last `On` and the first `To` before it rather than counting words.

:::caution
`Empty` is the fallback for a name Loco can't read, and its `change` body is `todo!()` — running `cargo loco db migrate` will panic until you write the body. That's deliberate: a stub that silently succeeded would be recorded as applied and your schema would be permanently out of step. The generator says so when it creates one.
:::

## Inflection conventions (`cruet` vs `heck`)

Documented at `loco-gen/src/infer.rs:1-14`: **`cruet`** is used *only* for pluralization/singularization (`to_plural`/`to_singular` — table names); **`heck`** is used for *all* case conversion (snake_case columns, PascalCase model/struct names). The two crates disagree on acronym/digit casing (e.g. `i32`→`i_32` under `cruet` vs `i32` under `heck`; `HTTPServer`→`Httpserver` under `cruet` vs `HttpServer` under `heck`), so mixing them corrupts generated identifiers. The one deliberate exception: `guess_migration_type` normalizes the raw migration command name with `cruet`'s snake-casing before splitting it into keyword parts, because the parser is tuned to that specific behavior.

## Related reference pages

- [Feature flags](/docs/reference/feature-flags) — the Cargo features gating generators.
- [Schema DSL](/docs/reference/schema-dsl) and [Query DSL & pagination](/docs/reference/query-pagination) cover the migration-writer side (`create_table`, `add_column`, `add_reference`) and the query side in depth.

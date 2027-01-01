---
title: Generators & field types
description: Every `cargo loco generate <kind>` component, its exact CLI syntax and output files, plus the complete field-type mini-language used by model/migration/scaffold generators.
sidebar:
  order: 3
---

`cargo loco generate <kind>` (alias `cargo loco g <kind>`) scaffolds application code from templates baked into the `loco-gen` crate. The `generate` subcommand itself is compiled only under `#[cfg(debug_assertions)]` — it is available in ordinary (dev/debug) builds but is compiled out of `--release` binaries. The kinds that touch the database (`model`, `migration`, `scaffold`, `authentication`, `attachments`) are additionally gated behind a database feature (`sqlite`, on by default, or `postgres`) — see [feature flags](/docs/reference/feature-flags).

This page is the dictionary of generator kinds and of the field-type mini-language (`name:type`) that `model`, `migration` and `scaffold` share. It transcribes `loco-gen/src/lib.rs` (the `Component` enum), `loco-gen/src/column.rs` (the field-type/column model), `loco-gen/src/infer.rs` (migration names), and `src/cli.rs` (the CLI surface).

`cargo loco destroy <kind> <name>` (alias `d`) undoes a generator. See [Undo a generator](#undo-a-generator).

## Generator kinds

| Kind | CLI syntax | Feature gate | Notes |
|---|---|---|---|
| **model** | `cargo loco generate model <name> [field:type ...] [--without-tz]` | `sqlite` or `postgres` | Creates a `#[model]` struct in `src/models/<singular>.rs`, a `create_<plural>` migration in `src/migrations/` (registered in `src/migrations/mod.rs`), a test in `tests/models/<singular>.rs`, and the fixtures `one` and `two` in `tests/fixtures/<plural>.yml` |
| **migration** | `cargo loco generate migration <name> [field:type ...] [--without-tz]` | `sqlite` or `postgres` | Standalone migration file in `src/migrations/`, registered in `src/migrations/mod.rs`; no model. Name-based operation inference (create/add/remove/join) — see [Migration-name inference](#migration-name-inference) |
| **scaffold** | `cargo loco generate scaffold <name> [field:type ...] [--without-tz] [--no-auth]` | `sqlite` or `postgres` | Full CRUD: model, migration, controller, routes, tests, and what the app renders: JSON, HTML pages, or Inertia pages, plus typed React hooks/pages when the app has a `frontend/`. No kind flag |
| **authentication** | `cargo loco generate authentication` | `sqlite` or `postgres` | Sign-in with email and password, as Rails 8's generator: `User` and `Session` models, their migration, `sessions` and `passwords` controllers, `PasswordsMailer` and the job that sends its mail, request tests, and the wiring in `app.rs`, `routes.rs` and `config/`. See [Authentication](#authentication) |
| **attachments** | `cargo loco generate attachments` | `sqlite` or `postgres` | The migration for the two tables of file attachments, and the routes that serve them. See [Attach files](/docs/how-to/attach-files) |
| **oauth** | `cargo loco generate oauth <provider>` | none | See [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in) |
| **controller** | `cargo loco generate controller <name> [action ...] [--no-auth]` | none | Controller + routes + a request test only — no model/migration. `admin/posts` is a controller in the namespace `admin`. An action it does not know is drawn as a `GET`; the message lists every route, to change in `src/routes.rs`. See [What a controller writes](#what-a-controller-writes) |
| **task** | `cargo loco generate task <name> [action ...]` | none | One-off/CLI task stub with a test, registered in `Hooks::tasks`. `posts publish` is the task `posts:publish`, and several actions are a task each. |
| **scheduler** | `cargo loco generate scheduler` | none | Writes `config/scheduler.yaml`. |
| **job** | `cargo loco generate job <name>` | none | `Job` in `src/jobs/` with a test, registered in `Hooks::jobs`. |
| **mailer** | `cargo loco generate mailer <name> [mail ...]` | none | Mailer struct in `src/mailers/<name>_mailer.rs`, and `<mail>.html.tera` and `<mail>.text.tera` in `assets/views/<name>_mailer/` and a test in `tests/mailers/<name>_mailer.rs` for each mail. `user` and `UserMailer` name the same mailer |
| **notifier** | `cargo loco generate notifier <name>` | none (the app needs the `notifications` feature, which it enables in `Cargo.toml`) | Notifier struct in `src/notifiers/<name>.rs`, registered in `src/notifiers/mod.rs`, plus a `notifications:` block in `config/*.yaml`. See [Send notifications](/docs/how-to/send-notifications). |
| **data** | `cargo loco generate data <name>` | none | Data-loader struct + a `data/<name>/data.json` static file. |
| **deployment** | `cargo loco generate deployment <docker\|nginx\|lambda>` | none | `kind` is a **positional** value, not a `--kind` flag (see [Deployment](#deployment)). |
| **override** | `cargo loco generate override [template_path] [--info]` | none | Copies built-in templates into the app's `.loco-templates/` so you can customize them. |

### Model, migration, scaffold

All three take `name` and a list of `field:type` pairs (the [field-type mini-language](#field-type-mini-language) below), and accept `--without-tz` to omit the `created_at`/`updated_at` timestamp columns. A field named `created_at` or `updated_at` is refused without that flag, because the table gets both by itself.

```bash
# empty model
cargo loco generate model post

# model with fields
cargo loco generate model post title:string! content:text

# model with a belongs-to reference (adds a `director_id` FK column on `movies`)
cargo loco generate model movie long_title:string director:references award:references:prize_id

# the Rails spellings work too: no type is a string, `:index` and `:uniq` add an index
cargo loco generate model person name email:string:uniq born_on:date

# migration adding columns to an existing table
cargo loco generate migration AddNameAndAgeToUsers name:string age:integer

# scaffold (model + views + controller + pages, whichever the app renders)
cargo loco generate scaffold post title:string! user:references
```

Generators find the places to add code to by parsing `src/routes.rs`, `src/app.rs` and `src/migrations/mod.rs`, so those files can have any layout and need no marker comments. When a generator cannot add its code, for example because there is no `fn draw` in `src/routes.rs`, it says what is missing and writes nothing. When a file has the place once for each `#[cfg(..)]`, for example two `fn draw` in `src/routes.rs` or two `impl Hooks for App` in `src/app.rs`, the code goes into every one of them. When it is not clear which one is meant, for example with the hooks of two apps in one file, the generator names their lines and writes nothing.

After generating a `model`, `migration` or `scaffold`, apply it with `cargo loco db migrate`. There is nothing else to regenerate: the `#[model]` struct is the definition, and the generator never runs a database command for you. A `references` field also gets a `#[belongs_to]` on the new model and a matching `#[has_many]` injected into the target model.

### Authentication

`cargo loco generate authentication` needs a database, and stops without writing anything when a `User` or `Session` model exists. A new app with a database already has its output.

The app's shape decides the flavour. With `src/initializers/view_engine.rs` it writes HTML forms (`/session/new`, `/passwords/new`) and sets `auth.strategies: [session]`. In an [Inertia app](/docs/how-to/build-an-inertia-app) it writes the same as React pages in `frontend/src/pages/`. Otherwise, a JSON API (`/api/session`, `/api/passwords`) that answers a JWT naming a row in `sessions`, with `strategies: [jwt]` and, where a config file has none, the `auth.jwt` settings. Production reads `SESSION_SECRET` and, for the JSON API, `JWT_SECRET`.

A reset link lasts 15 minutes and sets one password: a second request with it, even at the same moment, gets the answer for an invalid link.

It adds `routes.layer(RequireAuthentication)` to `src/routes.rs`, so every route needs a signed-in user except the ones drawn in `routes.allow_unauthenticated(..)`, where the sign-in routes go. In an app that had no sign-in, the page or JSON at `/` is closed too, so the tests of `loco new` in `tests/requests/home.rs` fail until you draw their routes in `allow_unauthenticated`. It also writes `tests/requests/prepare_data.rs` (`sign_in_ann`), which scaffolded request tests use. See [Protect a route](/docs/how-to/jwt-auth).

The routes `scaffold` and `controller` draw are protected by `RequireAuthentication`. A `references` column to `user` makes the scaffold take `CurrentUser<User>` and scope rows to that user, and `--no-auth`, on either generator, draws the routes in `routes.allow_unauthenticated(..)`.

### Fixtures

`model` and `scaffold` write `tests/fixtures/<plural>.yml`, as Rails does, with two rows: `one` and `two`. Every test starts with them. A reference takes the first row of the other table's fixtures.

When a required column has no value to invent, such as a reference to a table without fixtures, the file has no rows and names the column in a comment.

### What a scaffold writes

There is no kind flag: `scaffold` looks at the app.

| The app | `scaffold` writes |
|---|---|
| renders HTML (`src/initializers/view_engine.rs`, from `loco new --assets serverside`) | a controller with Rails' seven actions, and `index`, `show`, `new`, `edit` and a form and a partial for one record (`_post.html`) in `assets/views/<plural>/` |
| is an [Inertia app](/docs/how-to/build-an-inertia-app) | a controller that renders Inertia pages, and the pages |
| has a React SPA in `frontend/` | a JSON API under `/api`, typed React Query hooks and pages. See [Build a typed React SPA](/docs/how-to/build-a-spa) |
| anything else | a JSON API under `/api`: `index`, `show`, `create`, `update` and `destroy` |

### What a controller writes

`controller` looks at the app too, and writes the actions you name and no other:

| The app | An action |
|---|---|
| renders HTML | answers at `/<name>/<action>` with the template `assets/views/<name>/<action>.html` |
| is an Inertia app | answers at `/<name>/<action>` with the component `frontend/src/pages/<name>/<Action>.tsx` |
| anything else | answers at `/api/<plural>/<action>` with an empty body |

`index`, `show`, `create`, `update` and `destroy` have the verb and the path of a resource, and so has `edit` where there are pages. `create`, `update` and `destroy` have no page.

### Authentication on generated routes

In an app with [authentication](#authentication), which every new app with a database has, the routes of a `scaffold` and a `controller` need a signed-in user: an anonymous request to a JSON route answers `401`, and a browser is sent to the sign-in page. Pass **`--no-auth`** to draw them in `routes.allow_unauthenticated(..)` instead:

```bash
# needs a signed-in user
cargo loco generate scaffold post title:string!

# public
cargo loco generate scaffold post title:string! --no-auth
cargo loco generate controller pages about --no-auth
```

In an app without authentication every route is public: `controller` needs no flag there, and `scaffold` stops until you pass `--no-auth` or run `generate authentication`. To change it later, move the line in `src/routes.rs` in or out of the `allow_unauthenticated` block: nothing in the controller depends on it. See [Protect a route](/docs/how-to/jwt-auth).

### Names a generator refuses

A generator checks every name before it writes anything, and says what to write instead:

- a Rust keyword as a model, a field, a controller, an action, a task, a job, a mailer or a notifier. A column can keep the name: `kind:string` in the generator, then `#[column(name = "type")]` on the field;
- a model called like a type the generated code uses: `Record`, `Query`, `Form`, `Json`, `Uuid` and a few more;
- a name that starts with a digit or ends with an underscore, or a table name over 63 characters;
- a field given twice, `id`, or a field called like a method of every model, such as `count`;
- a model or a table the app already has: change it with `generate migration Add<Column>To<Table>`;
- `references` to a table no model or migration has;
- an `array` column in an app whose development database is SQLite;
- a controller the app already has, as in Rails: add the action to it and its route to `src/routes.rs`;
- a controller or scaffold whose routes `src/routes.rs` already draws, a mailer the app already has, and a join table that exists, in either order;
- a model whose `Create<Table>` migration is there but lacks one of the columns you named.

An action is written in snake case: `aboutUs` becomes `about_us`.

### Undo a generator

```bash
cargo loco generate scaffold post title:string!
cargo loco destroy scaffold post
```

`destroy` deletes the files `generate` wrote and takes out the lines it added to other files: `mod` lines, routes, the migration's entry, the `#[has_many]` on another model. It reads what to undo from `.loco/generated/`, where `generate` records it; commit that directory.

A file several runs share, such as `src/jobs/mod.rs` or the mailer layouts in `assets/views/layouts/`, stays until the last run that needs it is undone. So do the feature in `Cargo.toml` and the settings in `config/` that the first mailer or notifier turned on. The first `oauth` provider can only be undone after the others, because they use its controller.

With the views of a scaffold go the TypeScript files `cargo test` exported from them to `frontend/src/bindings/`.

It stops, and changes nothing, when one of the files was edited since. `--force` deletes it anyway. It also stops, with `--force` too, when the database has applied the migration: roll it back first (`cargo loco db rollback`), because once its file is gone the migrator cannot.

### Deployment

`DeploymentKind` in `loco-gen` carries generator data (`loco-gen/src/lib.rs`):

```rust
use std::path::PathBuf;

pub enum DeploymentKind {
    Docker { copy_paths: Vec<PathBuf>, is_client_side_rendering: bool },
    Nginx { host: String, port: i32 },
    Lambda { db: bool, include_paths: Vec<PathBuf> },
}
```

but the **CLI-facing** enum (in `src/cli.rs`) is a plain `clap::ValueEnum { Docker, Nginx, Lambda }` taken as a positional argument — every payload field (`copy_paths`, `is_client_side_rendering`, `host`, `port`, and Lambda's `db` + `include_paths`) is derived from the app's own `config/*.yaml` and filesystem at generation time, not passed on the command line:

```bash
cargo loco generate deployment docker   # writes Dockerfile, .dockerignore
cargo loco generate deployment nginx    # writes nginx/default.conf
cargo loco generate deployment lambda   # writes src/bin/lambda.rs, adds lambda_http
```

A file that exists is left alone. An app from `loco new` already has a `Dockerfile` and a `.dockerignore`, so there `docker` writes nothing. See [Deploy to production](/docs/how-to/deploy).

### Override

Copies a built-in `.t` template (or a whole folder) into the local `.loco-templates/` directory (`DEFAULT_LOCAL_TEMPLATE` in `loco-gen/src/template.rs`) so subsequent generation runs use your copy instead of the built-in one. Delete the local copy, or run `cargo loco destroy override <path>`, to revert to the built-in template.

```bash
# list all overridable templates
cargo loco generate override

# override one file
cargo loco generate override scaffold/api/controller.t

# override every template under a folder
cargo loco generate override scaffold/frontend

# list the templates of a folder, without copying
cargo loco generate override scaffold/api --info

# override everything
cargo loco generate override .
```

## Field-type mini-language

Every `field:type` argument to `model`/`migration`/`scaffold` is resolved in `loco-gen/src/column.rs` — the `parse_column` function and the `ScalarType` enum. Transcribed in full below.

**Suffix convention:** no suffix = nullable `Option<T>`; **`!`** = required (non-null); **`^`** = unique (implies non-null). After the type, **`:index`** adds an index and **`:uniq`** (or `:unique`) a unique one, as in Rails; `:uniq` leaves the column nullable. A field with no type is a `string`. Not every base type has all three variants — `bool`, `tstz`, and `json` have no `^` (unique) form. An integer column called `lock_version` or ending in `_count` is a counter: it is required and starts at 0 whatever you write.

Writing both (`string!^`, `string^!`) is accepted and means the same as `^` alone, since `^` already implies non-null. On a parametrized type either flag may also ride on the base name ahead of the parameters — `decimal_len!:8:24` and `decimal_len:8:24!` are the same column.

**1.0 change:** `int` now maps to **`i64` / `BIGINT`** (`bigint`), matching the framework's i64 primary keys. Pre-1.0, `int` was `i32`. `unsigned` is an alias of `big_unsigned` (also i64). Use `small_int`/`small_unsigned` if you specifically need 16-bit columns.

**Rails names:** `integer` is `int`, `bigint` is `big_int`, `boolean` is `bool`, `datetime` and `timestamp` are `tstz`, `binary` is `blob`, `decimal{10,2}` is `decimal_len:10:2`, and `belongs_to` is `references`. Rails' `datetime` keeps a point in time, so it is `tstz` here; Loco's `date_time` is a date and a time without a zone.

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

The suffix becomes a modifier on the call: no suffix adds `.null()`, `^` adds `.unique()`. The model field gets the matching rules: `#[validate(presence)]` on a required text column and `#[validate(uniqueness)]` on any unique one (`Column::orm_validate`). The calls come from `Column::orm_call` and `Column::orm_rust_type` in `loco-gen/src/column.rs`.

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

**Note:** array element types are consistent with the scalars in 1.0 — `array:int` generates a 64-bit array (`e.bigint()`, element type `i64`), matching the scalar `int` → `i64` change. `array:float` (`e.float()`) is `real[]`, which `Vec<f32>` reads. Arrays are PostgreSQL-only: loco-orm rejects an array column on SQLite.

### References (belongs-to foreign keys)

A field typed `references` (not in the table above) generates `t.references("<name>_id", "<names>").foreign_key(true)` (plus `.null()` for `references?`) instead of a regular column, and a `#[belongs_to]` on the model (`#[belongs_to(name: Target, optional)]` for `references?`). The attribute adds the `name_id: Id<Target>` field (`Option<Id<Target>>` when optional) itself; the struct declares none:

| Syntax | Meaning |
|---|---|
| `name:references` | Required FK to the `names` table, column `name_id` |
| `name:references:custom_id` | Required FK, explicit FK column name `custom_id` |
| `name:references?` | Nullable FK to the `names` table |
| `name:references?:custom_id` | Nullable FK, explicit FK column name |
| `name:references{to_table=users}` | Required FK `name_id` to the `users` table |
| `parent:references?{to_table=categories}` | On `categories` itself: a nullable `parent_id` to the same table |
| `name:references{polymorphic}` | `name_type` and `name_id` columns, in a `migration` only: `model` refuses it, because a model has to name what it can belong to |
| `'name:morph{Post,Article}'` | The same columns, and in a `model` the field with those models. Quote it: a shell expands `{a,b}` |

A `scaffold` refuses the polymorphic ones, because a form cannot edit them: generate the model, and write the controller by hand.

The model of `parent:references?{to_table=categories}` gets `#[belongs_to(parent: Category, foreign_key = parent_id, optional)]`. For the other direction add `#[has_many(children: Category, foreign_key = parent_id)]` yourself.

The table's name is the plural of the model's, by Rails' rules (`person` → `people`, `taxon` → `taxons`), and no option changes it. For another name, edit three places before you migrate: `create_table` in the migration, `#[model(table_name = "taxa")]` on the struct, and the name of the file in `tests/fixtures/`.

Example: `director:references award:references:prize_id` on a `movies` model adds a required `director_id` FK to `directors` and a required `prize_id` FK to `awards`.

## Migration-name inference

For `cargo loco generate migration <Name> ...`, `guess_migration_type` (`loco-gen/src/infer.rs`) pattern-matches the **snake_cased** migration name to decide what to scaffold:

| Name pattern | Inferred operation |
|---|---|
| `Create<Table>` | `CreateTable` |
| `Add<ref>RefTo<Table>` | `AddReference` |
| `Add<Columns>To<Table>` | `AddColumns` |
| `Remove<Columns>From<Table>` | `RemoveColumns` |
| `Rename<Old>To<New>On<Table>` | `RenameColumn` (takes no `field:type` arguments — the column keeps its type) |
| `CreateJoinTable<A>And<B>`, or `CreateJoinTable<A><B> a b` as in Rails (`CreateJoinTablePostTag post tag`) | `CreateJoinTable` — the template calls `s.create_join_table(<plural a>, <plural b>, ..)`, which names the table after both plurals sorted. So `CreateJoinTableUsersAndGroups` creates the table **`groups_users`**, with `group_id` and `user_id` key columns |
| anything else | `Empty` |

```bash
# renames movies.title to movies.name; `s.rename_column` is reversible, so `db rollback` renames it back
cargo loco generate migration RenameTitleToNameOnMovies
```

Multi-word names work — `RenameFirstNameToGivenNameOnUserProfiles` — because the parser anchors on the last `On` and the first `To` before it rather than counting words. So do `CreateUserProfiles`, `AddAgeToUserProfiles` (the table follows the last `To`) and `RemoveAgeFromUserProfiles` (the first `From`).

:::caution
When no migration or model of the app has the table the name says, the file is written, as in Rails, and the generator prints a warning.

`Empty` is the fallback for a name Loco can't read. Its `change` body is empty, as in Rails: write it before `cargo loco db migrate`, which records the migration as applied either way. The generator says so when it creates one, and refuses fields it would have to drop.
:::

## How a name is spelled

A model has one name, whichever way you type it. `Post`, `post` and `posts` all give the struct `Post` in `src/models/post.rs` and the table `posts`. Plurals are Active Support's, the same rules `#[model]` uses for the table name. Digits stay with the word before them, as in Rails: `item01`, `item_01` and `Item01` all give `Item01`, `item01.rs` and `item01s`, and `item01:references` points at `item01s`.

## Related reference pages

- [Feature flags](/docs/reference/feature-flags) — the Cargo features gating generators.
- [Schema DSL](/docs/reference/schema-dsl) and [Query DSL & pagination](/docs/reference/query-pagination) cover the migration-writer side (`create_table`, `add_column`, `add_reference`) and the query side in depth.

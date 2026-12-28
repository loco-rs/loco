---
title: Generate code with cargo loco generate
description: "Scaffold models, migrations, controllers, jobs, and more with `cargo loco generate <kind>`, using the shared field:type mini-language."
sidebar:
  order: 60
---

Goal: scaffold application code (models, migrations, controllers, jobs, mailers, deployment files, ...) from Loco's built-in templates instead of hand-writing boilerplate.

## 1. Know the constraint: debug builds only

`cargo loco generate` (alias `g`) is compiled only in debug builds. It's available whenever you run your app the normal dev way (`cargo run`, `cargo loco start`, `cargo test`), but it is **not present in a `--release` binary**. `model`, `migration`, `scaffold`, `authentication` and `attachments` also need a database feature: `sqlite` (on by default) or `postgres`.

## 2. Run a generator

```sh
# an empty model (model file + migration + test + fixtures)
cargo loco generate model post

# a model with typed fields
cargo loco generate model post title:string! content:text

# a full CRUD resource: model + migration + views + controller + routes + tests
cargo loco generate scaffold post title:string! user:references

# controller only, no model/migration, with the actions you name
cargo loco generate controller posts index show publish

# in a namespace: src/controllers/admin/posts.rs
cargo loco generate controller admin/posts index

# non-DB generators
cargo loco generate task cleanup_old_sessions
cargo loco generate task posts publish   # the task `posts:publish`
cargo loco generate job send_digest
cargo loco generate mailer user welcome
cargo loco generate scheduler
cargo loco generate data countries
cargo loco generate deployment docker
```

Every generator writes files relative to your project root and prints what it created (and injects the wiring: `mod` lines, the migration's entry in `src/migrations/mod.rs`, routes in `src/routes.rs`, jobs and tasks in `src/app.rs`).

## 3. Pick the right kind

| Kind | Needs a database | What you get |
|---|---|---|
| `model` | yes | `#[model]` struct in `src/models/<singular>.rs` + a `create_<plural>` migration in `src/migrations/` + a starter test in `tests/models/` + two rows in `tests/fixtures/` |
| `migration` | yes | Standalone migration file in `src/migrations/` (add/remove columns, join tables, or an empty stub — inferred from the name) |
| `scaffold` | yes | Full CRUD: model, migration, controller, routes, tests, and HTML pages, Inertia pages or JSON, whichever the app uses — plus typed React hooks/pages when it has a `frontend/` |
| `authentication` | yes | Sign-in by email and password; a new app with a database already has it |
| `attachments` | yes | The tables and routes of [file attachments](/docs/how-to/attach-files) |
| `oauth` | no | [Sign-in with GitHub, Google or another OAuth2 provider](/docs/how-to/oauth-sign-in) |
| `controller` | no | Controller + routes + tests, no model, and a page for each action in an app that renders them |
| `task` | no | One-off/CLI task stub, registered automatically |
| `scheduler` | no | `config/scheduler.yaml` starter |
| `job` | no | A `Job` and its test, registered in `Hooks::jobs` |
| `mailer` | no | Mailer struct + an HTML and a text template and a test for each mail you name |
| `notifier` | no | [A notification](/docs/how-to/send-notifications) to Slack, webhooks and email |
| `data` | no | Data-loader struct + a static `data/<name>/data.json` |
| `deployment` | no | `docker`, `nginx`, or `lambda` deployment files |
| `override` | no | Copies a built-in template locally so you can edit it — see [Override built-in templates](/docs/how-to/override-templates) |

`scaffold` has no kind flag: it writes what the app renders. In an app from `loco new --assets serverside` that is HTML pages with all seven actions; in an API app it is JSON.

In an app with authentication, which every new app with a database has, the routes of a `scaffold` and a `controller` need a signed-in user, so `curl`-ing one without a token answers `401` (a browser is sent to the sign-in page). Pass `--no-auth` for public routes; an app without authentication needs the flag for a `scaffold`. See [Authentication on generated routes](/docs/reference/generators#authentication-on-generated-routes).

This is a summary for orientation only — the dictionary of every kind, every flag, and migration-name inference rules is the [Generators & field types reference](/docs/reference/generators); the raw CLI flag shapes are also in the [CLI reference](/docs/reference/cli#24-generate-subcommands).

## 4. Use the field-type mini-language

`model`, `migration`, and `scaffold` all take `name:type` pairs after the resource name. The full table of types (with their `!`/`^` suffix variants, arities, and Rust types) lives in the [field-type mini-language reference](/docs/reference/generators#field-type-mini-language) — check it before guessing a type name. The Rails spellings work: `name` alone is a string, `email:string:uniq`, `age:integer`, `done:boolean`, `at:datetime`. A few load-bearing facts to keep in mind while typing field lists:

- No suffix = nullable (`Option<T>`); `!` = required; `^` = unique (implies required). Not every type has a `^` form (`bool`, `tstz`, `json` don't).
- `:index` after the type adds an index, `:uniq` a unique one. `:uniq` leaves the column nullable; `^` does not.
- **`int` is `i64`/`BIGINT`**, and `big_int` is an alias. Use `small_int`/`small_unsigned` if you need a 16-bit column.
- `name:references` adds a required belongs-to foreign key (`name_id`); `name:references?` makes it nullable; `name:references:custom_id` (nullable: `name:references?:custom_id`) picks the FK column name explicitly. The model it points at must exist already.
- `array` types take the element type as a second colon segment: `tags:array:string`, `scores:array!:int`. They need PostgreSQL; an app on SQLite uses `json`.

```sh
cargo loco generate model director name:string
cargo loco generate model award name:string
cargo loco generate model movie long_title:string director:references award:references:prize_id
```

## 5. Apply generated migrations

Generating a `migration` (standalone or via `scaffold`/`model`) only writes the file — it doesn't touch the database. Apply it:

```sh
cargo loco db migrate
```

Nothing is regenerated afterwards: the `#[model]` struct is the model. When a standalone migration adds or removes columns, edit the struct's fields in `src/models/<name>.rs` to match.

## 6. Undo a generator

```sh
cargo loco destroy model post
```

It deletes the files and the wiring `generate` wrote, and stops if you edited one of them (`--force` deletes it anyway). Roll the migration back first: `destroy` refuses while the database has it applied. `generate` records what it wrote in `.loco/generated/`; commit it. `cargo loco destroy override <path>` removes the template copies of `generate override <path>`. See [Undo a generator](/docs/reference/generators#undo-a-generator).

## Verify it

```sh
cargo build          # generators need a debug build to even be available
cargo loco generate model post title:string!
cargo loco db migrate
cargo test
```

A successful generator run prints the list of files it created/modified; `cargo build` (or `cargo check`) then confirms the generated code compiles, and `cargo test` runs the starter test the generator scaffolded for you.

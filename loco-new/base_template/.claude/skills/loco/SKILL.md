---
name: loco
description: Use when writing, reviewing, or debugging a Loco app (loco-rs, "Rails for Rust") — anything involving AppContext, controllers, loco-orm models and migrations, background jobs, tasks, the scheduler, mailers, middleware, or `cargo loco`. Carries Loco's doctrine, its full public API index, and task recipes, so you can write idiomatic Loco without guessing at API names or reading framework source.
---

# Building Loco apps

Loco is **Rails for Rust**. When unsure how something should work, the answer is
almost always "the way Rails does it." `doctrine.md` has one table of what is
different, and why.

## The three rules that prevent most mistakes

1. **Generate, then edit.** `cargo loco generate <thing>` writes the file *and*
   the wiring (`mod` declarations, route registration, job registration).
   Rust has no autoloading, so hand-written wiring is where "the code exists but
   is never reached" bugs come from.
2. **Use the batteries.** Loco ships an ORM, queue, scheduler, mailer, task
   runner, storage, cache, and test harness. Adding a crate — or hand-writing
   infrastructure — for something Loco already does is the most common way
   agent-written Loco code goes wrong. See the P1 table in `doctrine.md`.
3. **Fat model, slim controller.** Finders, creation and state transitions on
   the model's `impl` (`impl User`). Handlers parse, call one or two model
   methods, and render.

## Everything hangs off `AppContext`

Handlers receive it as `State(ctx): State<AppContext>`. Eleven fields, and they
are the answer to most "how do I get at X" questions:

| Field | Use |
|---|---|
| `ctx.db` | `Db` — loco-orm calls take no database argument: they run on the one in scope (see [how a query finds its database](https://loco.rs/docs/explanation/finding-the-database)); name another with `.on(&db)` |
| `ctx.config` | typed `config/<env>.yaml`; **the only** source of settings. Your own `settings:` block: `ctx.settings::<T>()` (parsed once), `Settings(s): Settings<T>` in a handler |
| `ctx.mailer` | mailer transport (mailers use it via `&ctx`) |
| `ctx.storage` | file storage abstraction |
| `ctx.cache` | cache abstraction |
| `ctx.queue_provider` | background queue (jobs use it via `&ctx`) |
| `ctx.shared_store` | `Arc<SharedStore>`, typed DI slot; populated in `Hooks::after_context`, read in a handler with `Service(svc): Service<Arc<Svc>>` |
| `ctx.environment` | current environment |
| `ctx.clock` | the current time: `ctx.clock.now()` (or `loco_rs::clock::now()` without a ctx); tests move it with `ctx.clock.travel(..)` |
| `ctx.routes` | the route table: `ctx.path(posts::show, id)` / `ctx.url_for(..)` build a URL from the handler (in a handler: `path(posts::show, id)`), `ctx.routes.routes()` lists every route |
| `ctx.errors` | error reporter: `ctx.errors.report(&err, loco_rs::context!(..))`, to the sinks `errors.sinks` names |

## Which file does what

```
src/
  app.rs                  Hooks impl: jobs, tasks, seeds, initializers
  routes.rs               every route: `draw(routes: &mut RouteSet)`
  controllers/            thin `pub` handlers
  models/
    <name>.rs             the `#[model]` struct (fields = columns) + your domain logic
  migrations/             loco-orm migrations (`impl Change`), listed in mod.rs
  views/                  your own response types: `common.rs` (ApiError) + one per scaffolded model, `PostView::new(&post)`
                          — either way, models never go on the wire directly
  jobs/                   Job impls (`perform_later`), registered in Hooks::jobs
  mailers/                mailer structs; their templates are in assets/views/<name>_mailer/
  tasks/                  Task impls (the `rake task` equivalent)
  initializers/           startup wiring
config/<env>.yaml         all settings, incl. middleware and scheduler
tests/requests/           request tests via `loco_rs::testing::prelude`
```

## Read next — pick by what you are doing

Three files cover the situation you are in. Read the matching one first:

| Situation | File |
|---|---|
| **Setting up a new app**, or you just landed in one | **`starter-app.md`** — what `loco new` asks, what it produces, and which existing file is the working example of the thing you are about to write |
| **Making a change** to an app | **`workflow.md`** — the generate → migrate → edit → verify loop, the generator list, the column DSL, and what to edit after each generator |
| **The compiler is angry** | **`errors.md`** — symptom → cause. Check here *before* changing code; the common errors point away from their own cause |

Then, by subject:

| File | When |
|---|---|
| **`doctrine.md`** | **Read this before writing any Loco code.** What good looks like, the table of differences from Rails, the task/job/scheduler decision table, and the ranked smell list. |
| `cli.md` | Every `cargo loco` command and flag. Generated from the command line parser. |
| `app.md` | This app's models, routes, jobs and tasks. `loco new` writes it and `cargo loco skills` rewrites it from the compiled app; `cargo loco skills --check` fails when it is stale. It is in an app's own copy of these files, not in the published ones. |
| `api-index.md` | You need to know whether a `loco_rs` symbol exists or what it is called. Generated from rustdoc — it cannot drift. Check here *before* guessing an API name. |
| `orm-index.md` | **Anything touching the database.** The complete public surface of loco-orm (`loco_rs::orm`), generated from rustdoc JSON. The ORM is API you write directly, not a detail the framework hides: columns are associated constants (`Post::title`), and their operators (`eq`, `ge`, `ilike`, `in_list`) live on traits the prelude imports for you. |
| `recipes/model-and-migration.md` | Adding or changing a model, columns, relations, migrations |
| `recipes/endpoint.md` | Adding a controller, route, params, response |
| `recipes/background-job.md` | Work that must outlive the request |
| `recipes/task-and-schedule.md` | CLI tasks and anything recurring |
| `recipes/mailer.md` | Sending email |
| `recipes/cache.md` | Caching anything. **Read before using `ctx.cache`** — a `Null` cache (no `cache:` block) stores nothing and its writes error |
| `recipes/config.md` | Settings, environments, secrets, and anything that differs between dev and production |
| `recipes/middleware.md` | Middleware composition, ordering, config |
| `recipes/auth.md` | Sign-in, protecting routes, JWT, API keys, OAuth, rate limits |
| `recipes/testing.md` | Request tests, model tests, fixtures, snapshots |
| `recipes/observability.md` | Why did a request fail or run slowly: request log, `cargo loco logs`, error reporting, strict loading, production `--write` |

## Do not guess API names

`api-index.md` and `orm-index.md` are the complete public surfaces of
`loco_rs` and loco-orm (`loco_rs::orm`), generated from rustdoc JSON and grouped
by module.
Symbols that sound plausible but **do not exist**: `loco_rs::app::AppState`,
`loco_rs::controller::Controller`,
`loco_rs::mailer::send_mail`, `loco_rs::db::Pool`. If you are about to write an
import or call you have not verified, check the index first.

The inverse mistake is more common: reaching for the Rails or SQL name of a
method that exists under another one. `.ge()` not `.gte()`, `.in_list()` not
`.is_in()`, `a | b` not `Cond::or`, `change().set(Post::title, ..).update()` not
`save()`. See `errors.md` §1 before concluding a method is missing.

## Escape hatch — reading framework source

If the index and recipes do not answer it, the framework source is already on
disk as a Cargo dependency:

```sh
cargo pkgid loco-rs                         # exact version in use
ls ~/.cargo/registry/src/*/loco-core-*/     # the source tree; `loco-rs` only re-exports it
```

Use this **last**, and grep a specific module — not the tree. It is large,
and it answers "how is the framework built," which is a *different question*
from "how should my app be written." Framework internals use patterns
application code must not copy. For "what does good app code look like," read
`doctrine.md` and the recipes instead.

## The CLI

```sh
cargo loco start                          # run the server
cargo loco generate model post title:string content:text
cargo loco generate scaffold post title:string   # JSON, HTML, Inertia or React pages, whichever the app uses
cargo loco generate controller|job|mailer|task|migration <name>
cargo loco destroy scaffold post                 # undo a generate, wiring included
cargo loco db migrate|rollback|reset|status|seed
cargo loco task <name>                    # run a task
cargo loco scheduler --list               # inspect scheduled jobs (needs `scheduler:` in config)
cargo loco routes                         # every registered route
cargo loco describe --json                # models, columns, associations, scopes, routes, jobs, tasks
cargo loco test                           # `cargo test`, with any of its arguments
cargo loco dbconsole                      # psql or sqlite3 on the app's database; production's psql needs --write
cargo loco eval 'Post::count()' --json    # one expression; the database refuses writes unless --write
cargo loco console --sandbox              # a prompt over the models; rolled back on exit
cargo loco runner script.rs               # full Rust with `ctx` and `db` in scope
cargo loco skills                         # rewrite cli.md and app.md from the compiled app
cargo loco doctor                         # diagnose environment/config
cargo loco doctor --wiring                # find jobs/tasks/controllers never registered
cargo loco version
```

**Ask the app before reading its source.** `describe` and `eval` run the
compiled app, so they cannot be out of date; a grep can. `console`, `eval` and
`runner` need the `console` cargo feature, and see the models listed in
`Hooks::models`. Console syntax is Rhai, close to Rust: `Post::find(1).title`,
`app.get("/api/posts/7").status`, `sql("SELECT 1")`. `#[scope]` functions are
callable as they are; mark other methods `#[console]`.

## Before you call it done

- `cargo fmt --all`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`
- No model serialized straight to a response; no `tokio::spawn`; no
  `std::env::var`; no `.unwrap()` in a handler.

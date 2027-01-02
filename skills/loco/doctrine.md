# The Loco doctrine

Loco is Rails for Rust. That is not a tagline — it is the design contract. When
you are unsure how something should work in Loco, the answer is almost always
"the way Rails does it." Where it is not, the [table of
differences](#where-loco-differs-from-rails) says what Loco does instead, and
whether Rust forced that or Loco chose it.

This file tells you what good Loco code looks like. Read it before writing any.

---

## What Loco inherits from Rails

**Convention over configuration.** File layout, naming, and wiring are fixed,
as in Rails; the paths themselves are Loco's. `src/models/user.rs`,
`src/controllers/sessions.rs`, `src/mailers/passwords_mailer.rs`,
`src/migrations/mYYYYMMDD_HHMMSS_name.rs`. Models are singular files,
controllers and views plural. Do not invent a layout. Do not add a
`services/` or `repositories/` or `utils/` directory — Rails does not have them
and neither does Loco. If you feel the need for one, the code belongs on a model.

**The menu is omakase.** Loco ships an ORM, a queue, a scheduler, a mailer, a
task runner, storage, caching, and a test harness. They are chosen for you and
they are wired together for you. Adding a crate to do something Loco already
does is the single most common way agent-written Loco code goes wrong.

**Fat model, slim controller.** Domain logic lives on the model. The controller
parses input, calls one or two model methods, and renders.

**Integrated systems over decoupled purity.** There is no repository layer, no
service objects, no DTO-mapping ceremony between "domain" and "persistence."
The model *is* the domain object and it knows how to persist itself. That is
Active Record, on purpose.

---

## Where Rust forced a difference — and what it looks like

This is the part you must internalize, because these are the places where
guessing "what would Rails do" produces code that does not compile, and guessing
"what would idiomatic Rust do" produces code that fights the framework.

### 1. No `method_missing` → you write the finders yourself

Rails synthesizes `User.find_by_email(...)` at runtime. Rust has no such thing,
so Loco's convention is that you **write it explicitly on `impl User`**. The
doctrine is unchanged — a named finder on the model — only the implementation is
manual.

```rust
impl User {
    /// # Errors
    /// On a database error. A missing user is `Ok(None)`.
    pub async fn find_by_email(email: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email.eq(email)).await
    }
}
```

A raw `User::filter(...)` inside a controller is the fat-controller smell. It
means a finder that should exist on the model does not.

### 2. Ownership → state transitions consume `self` and return the persisted record

Rails mutates in place: `user.update!(verified_at: Time.now)`. A loco-orm record
is a plain value — assigning a field changes nothing in the database, and there
is no `save` — so Loco's convention is a **consuming transition on the model**
that says what changes and returns the updated record:

```rust
impl Post {
    pub async fn publish_now(self) -> orm::Result<Self> {
        self.change().set(Post::published_at, Some(loco_rs::clock::now())).update().await
    }
}
```

Called as `post.publish_now().await?`. Same doctrine as Rails — a named
domain operation on the model, not a field poke in a controller. Ownership just
made it a consuming method instead of a mutating one.

### 3. No autoloading → the generators are not optional

Rails autoloads `app/models/*.rb`. Rust requires explicit `mod` declarations,
route registration, and job registration in `src/app.rs`. That wiring is
mechanical, easy to get subtly wrong, and there is a generator for every piece
of it. **This makes `cargo loco generate` more important in Loco than `rails g`
is in Rails, not less.** Generate first, then edit the generated file.

There is no generated layer to keep in sync: the `#[model]` struct in
`src/models/<name>.rs` *is* the model, and its fields must match the columns the
migrations create. Change the schema with a migration, then change the struct.

### 4. No inheritance → `ApplicationController` becomes middleware + extractors

Rails puts cross-cutting behavior in a base class: `before_action :authenticate`.
Rust has no class inheritance, so Loco splits that into two mechanisms:

- **Cross-cutting, per-request infrastructure** (CORS, compression, timeout,
  logging, limits) is **middleware**, configured in `config/*.yaml`.
- **Who may call it** is `routes.layer(RequireAuthentication)` for whole groups
  of routes, and an **extractor** in the handler signature:
  `CurrentUser(user): CurrentUser<User>`. A handler that takes it cannot run
  signed out.

The middleware stack reads **outermost first**, as in Rails: the first entry
sees the request first and the response last, and `stack.push(..)` in
`Hooks::middleware` adds next to the routes. See `recipes/middleware.md`.

### 5. Exceptions → `Result`

Rails raises and a rescue handler turns it into a 500. Loco returns
`loco_rs::Result<T>` and `?` propagates. Consequences:

- Handlers return `Result<Response>`. Use `?`. Never `.unwrap()` or `.expect()`
  in a handler or job — a panic there answers a bare 500 and skips the typed
  errors below.
- `ModelError` converts into `Error` automatically, so a model call inside a
  handler is just `.await?`.
- Return the framework's typed errors (`Error::NotFound`,
  `Error::Unauthorized`, `unauthorized(...)`, `bad_request(...)`) so the right
  status code comes out. A stringly-typed `Error::string("not found")` returns
  500 and is wrong.
- To bubble up a foreign error (or a `None`) with your own message, use
  `.or_err("...")` from the prelude instead of `.map_err(|e| Error::string(..))`.
  It keeps the original error as `source()`. It is not named `context`, so it
  does not clash with `anyhow::Context`.
- Rust has no `!` or `?` in method names, so the ORM spells Rails names one way:
  - a write under its Rails name raises in Rails and returns `Result` here
    (`destroy` is `destroy!`, `create` is `create!`); the Rails non-bang
    is `try_`: `try_destroy` answers `Ok(false)` when a `restrict_with_error`
    relation refuses, and an error when `before_destroy` aborts;
  - a finder under its Rails name answers `Option`; the bang finder is
    `_or_fail` (`first_or_fail` is `first!`, `take_or_fail` is `take!`);
  - a bang that writes at once is `_now` (`increment_now` is `increment!`,
    `toggle_now` is `toggle!`);
  - a predicate drops the `?` (`has_changes_to_save()` on a change, `new_record()`
    on what `find_or_initialize_by` answers, `loaded()`), and keeps `is_` only where the plain
    name is already the builder (`is_strict_loading`).
- `destroy` runs callbacks, `dependent` relations, counter caches and touches;
  `delete` is one `DELETE` with none of them, as in Rails.

### 6. Mixins → traits

Rails uses `include Concern`. Loco uses traits, and the important ones are:

| Trait | Rails ancestor | Purpose |
|---|---|---|
| `#[validate(..)]` on a field | `validates :email, ...` | declarative validation, run by every `create`/`update` |
| `Callbacks` (opt in with `#[model(crate = loco_rs::orm, callbacks)]`) | `before_save` callbacks | lifecycle hooks: fill derived fields, halt a write |
| `SessionUser` | Devise's user contract | lets `CurrentUser` find your user, whatever the strategy (session, JWT, API key) |
| `Hooks` | `config/application.rb` | app-level wiring: routes, jobs, tasks, seeds |

### 7. Ruby's runtime config → typed, declarative YAML

Rails initializers are arbitrary Ruby. Loco config is `config/<env>.yaml`
deserialized into typed structs, reachable at `ctx.config`. Because it is
declarative and typed, the rule is stricter than in Rails: **application code
does not read `std::env::var`.** If a value is configurable, it belongs in
`config/*.yaml`. Secrets come in via config with env interpolation, not via
ad-hoc env reads scattered through handlers.

---

## Where Loco differs from Rails

Everything not listed here should work the way Rails does it. "Rust" means the
language or its compile step leaves no other way; "Choice" means Rails' way was
possible and Loco took another one.

| Rails | Loco | Why |
|---|---|---|
| **Files** | | |
| `app/models`, `app/controllers`, `app/jobs`, .. | `src/models`, `src/controllers`, `src/jobs`, .. | Choice: `src/` is where Cargo looks by default; a `path` in `Cargo.toml` could say `app/` |
| `posts_controller.rb`, `PostsController` | `src/controllers/posts.rs`, a module of functions with no suffix | Choice of name; there is no class to name |
| `generate model admin/thing`: `Admin::Thing` in `app/models/admin/thing.rb` | `AdminThing` in `src/models/admin_thing.rs`; the scaffold, jobs and mailers are flat too. `generate controller admin/things` does make `src/controllers/admin/` | Choice: models are found by one name, so one flat folder is simpler |
| `config/routes.rb` | `src/routes.rs` | Choice: routes are Rust code, so they live with the rest of it |
| the first route drawn wins | the most specific one wins; `cargo loco routes` warns where the order would matter | axum: its router does not try routes one by one |
| `db/migrate/20240101000000_create_posts.rb` | `src/migrations/m20240101_000000_create_posts.rs` | Choice: migrations are compiled in, and a module name cannot start with a digit; `#[path = ".."]` could have kept Rails' file name |
| `public/` | `assets/static/` | Choice: all assets are in one folder |
| `app/views/posts/show.html.erb` | `assets/views/posts/show.html` (Tera); `src/views/` holds the response structs | Choice |
| `app/views/layouts/application.html.erb` around every page | none: each page that `generate scaffold` or `generate controller` writes is a whole HTML document. Mails do have a layout, `assets/views/layouts/mailer.html.tera` | Choice: Tera has `{% extends %}`, so you can add a layout of your own |
| `/rails/mailers` finds the previews by itself | `/_loco/mailers`; each preview is registered in `src/app.rs` | Rust: no autoloading |
| `g controller Posts index` draws `get "posts/index"`; a JSON app has no `/api` | `index`, `show`, `create`, .. have the path of a resource, `GET /posts`; JSON is under `/api` and the plural | Choice: the routes are those a scaffold draws |
| `lib/tasks/posts.rake`, `rails posts:publish` | `src/tasks/`, `cargo loco task posts:publish` | Choice |
| `test/controllers`, `test/models` | `tests/requests`, `tests/models` | Choice: `tests/` is where Cargo looks by default; a `path` in `Cargo.toml` could say `test/`. `requests` is RSpec's name |
| `test/fixtures/posts.yml` | `tests/fixtures/posts.yml` | Choice: the fixtures lie beside the tests that use them; Cargo asks nothing of them |
| `db/seeds.rb` | `Hooks::seed`, which loads `db/seeds/*.yaml` | Choice |
| `config/environments/*.rb` and initializers in Ruby | one typed `config/<env>.yaml`; code in `src/initializers/` | Rust has no script to evaluate at boot; YAML is a choice |
| `config/database.yml` | the `database:` block of `config/<env>.yaml` | Choice: one file per environment |
| `RAILS_MASTER_KEY`, `config/credentials.yml.enc` | `LOCO_MASTER_KEY`, a credentials file per environment | Choice |
| **Wiring** | | |
| Zeitwerk loads a file by its name | a `mod` line, and jobs and tasks listed in `src/app.rs`; the generators write both | Rust |
| columns are read from the database at boot | columns are the fields of the `#[model]` struct; a migration that adds one needs the field too | Rust: fields are checked at compile time. Writing them by hand rather than generating them is a choice |
| `class CreatePosts` in the migration | `struct Migration` in every migration | Choice: `migrations!` finds each by its module, so the file name is the one name there is to keep unique |
| `config/locales/en.yml` | `assets/i18n/en-US/main.ftl` | Choice: messages are Fluent, which has plurals and genders per language and one folder for each, and they lie beside the templates that use them |
| `db/schema.rb` is written after every migrate | `cargo loco db schema dump` writes `db/schema.rs` when you ask | Choice |
| **Models** | | |
| `User.find_by_email(..)` | `User::find_by(User::email.eq(..))`, or a finder you write | Rust: no `method_missing` |
| `post.title = ..; post.save` | `post.change().set(Post::title, ..).update()` | Choice: a record is a plain value, so a changed field cannot be mistaken for a saved one |
| `save` answers `false`, `save!` raises | `create`/`update`/`destroy` return `Result`; `try_destroy` answers `Ok(false)` when a `restrict_with_error` relation refuses | Rust: no `!` in a method name, and no exceptions |
| `first` / `first!` | `first()` / `first_or_fail()` | Rust: the same |
| `where(age: 18..)`, `in: [..]` | `User::filter(User::age.ge(18))`, `.in_list(..)`; in a rule, `in_range` and `when` for `in:` and `if:` | `where` is a Rust keyword. `in_range` and `when` are a choice: `in` and `if` are keywords too, but our macro could have read them |
| `validates :password, confirmation: true` | `#[validate(confirmation)]` on the field and a `#[transient]` field `<name>_confirmation` | The same |
| `uniqueness: { case_sensitive: false }` | `#[validate(uniqueness(case_insensitive))]` | Choice of name |
| `after_create_commit` | `after_commit_on` | Choice |
| `eager_load(:items).order("items.id").many?` looks at the first two joined rows, and may say `false` when `count` is 4 | `many` and `exactly_one` always agree with `count` | Choice |
| `transaction { }` inside a transaction joins it; `requires_new: true` | the same for `transaction(..)`; the savepoint is `tx.transaction(..)` | The nesting is Rails'; the spelling is a choice |
| **Controllers and views** | | |
| `/posts/:id` | `/posts/{id}`; a `:id` in a route is an error at boot | Choice: the syntax of axum, the router underneath, with no second one on top |
| `ApplicationController`, `before_action` | layers on routes and extractors in the handler's arguments | Rust: no inheritance |
| `before_action :set_post` | `Record(post): Record<Post>` | The same idea as an extractor |
| `params.require(:post).permit(..)` | a params struct with the fields a client may send | Rust: a body has a type |
| `render json: @post` | `format::json(PostView::new(&post))` | Choice: a model has no `Serialize`, so a password hash cannot leak |
| `post_path(post)` | `path(posts::show, &post)` | Choice: the handler is the name, so a stale link does not compile |
| instance variables in a mailer | a struct of locals, passed to `Self::mail(..)` | Rust: no instance variables to copy |
| `ApplicationMailer` with `default from:` | `fn defaults()` in each mailer; for one sender everywhere, call one function of yours from it | Rust: no inheritance |
| `app/helpers/posts_helper.rb` | a Tera function or filter, registered in `src/initializers/view_engine.rs`; or a field of the view struct | Choice: what a template needs is passed to it or registered by name |
| `app/assets/stylesheets/application.css` | none: a generated page carries no stylesheet of its own; put yours in `assets/static/` and link it | Choice: no asset pipeline, and no look to undo |
| **Commands** | | |
| `rails db:migrate`, `rails server`, `rails g`, `rails d` | `cargo loco db migrate`, `start`, `generate`, `destroy`; the Rails spellings are accepted | Choice |
| `rails dbconsole`, `rails db` | `cargo loco dbconsole`; in production only with `--write` | Choice: `db` is the group of `db` commands |
| `rails test test/models` | `cargo loco test models::`, which is `cargo test` | Rust: a test is chosen by its name, not its file |
| `rails routes -E`, `rails routes --unused` | `cargo loco routes --expanded`, with no short form; nothing for unused routes | `-E` is a choice. There are no unused routes to find: a route names its handler, and one that does not exist does not compile |
| `db:schema:cache:dump`, `db:schema:cache:clear` | none | There is no cache file to write or clear: the columns are the fields of the `#[model]` struct, compiled in |
| `RAILS_LOG_LEVEL`, `RAILS_MAX_THREADS`, `SECRET_KEY_BASE` | the first two are read; `SESSION_SECRET` for the third, and `doctor` says so | Choice |
| `generate authentication`: `users.email_address` | `users.email` | Choice: the shorter name, which Loco has always used |
| `RAILS_ENV`, `RACK_ENV` | `LOCO_ENV`; the other two are read, in that order, when it is not set | Choice of name |
| `belongs_to :author` refuses a missing author | `#[belongs_to(author: Author)]` leaves that to the foreign key; add `required` for Rails' check and message | Choice: a foreign key in the database refuses such a row already |
| `dependent: :destroy`, `dependent: :delete_all` | `dependent = delete`, `dependent = delete_all` | Choice of name: `delete` takes each child through its own `delete`, callbacks included, and `delete_all` is one statement |
| `rails about`, `stats`, `notes`, `secret` | none | Choice: not built |
| `db:setup` | `db prepare` (`db:setup` runs it) | Choice |
| `db:migrate VERSION=x`, `db:migrate:up`, `:down`, `:reset` | `db migrate --to x`, `--up x`, `--down x`, `db reset --no-seed`; the Rails spellings are accepted | Choice |
| `rails destroy` works the file names out again and deletes edited files too | `destroy` reads the record `generate` left in `.loco/generated/` and stops at a file you edited | Choice |
| `string`, `integer`, `boolean`, `datetime`, .. | the same names, or Loco's `int`, `bool`, `tstz`, ..; `!` marks a column required, as in Rails 8 | Choice: Loco has more types to name |
| `integer` in a generator is 4 bytes on PostgreSQL | a bigint, `i64` in the model; `small_int` for less, and `t.integer(..)` in a migration is 4 bytes | Choice: a counter does not run out, a sum in Rust needs no cast, and SQLite has one integer anyway |
| a column in a migration takes `NULL` unless it says `null: false` | `t.string("title")` is `NOT NULL`; add `.null()`. A generated field is still optional without `!` | Choice: `String` and `Option<String>` are two types, and the plain one is the safe one |
| `db:reset` loads `db/schema.rb` | `db reset` runs every migration again, then the seeds; `db schema load` loads the schema | Choice: `db/schema.rs` is written only when you ask, so the migrations are the truth |
| `rails server` listens on port 3000 | `cargo loco start` listens on 5150; `server.port` in the config or `--port` | Choice: a Loco app and a Rails or Node app can run side by side |
| the development SQLite file is in `storage/` | it is in the app's folder, as `database.uri` says | Choice of place |
| `g migration CreateJoinTable..` writes its indexes as comments | it writes a unique index on the two columns | Choice: a pair is joined once, and the database keeps it so |
| `db:encryption:init`, `log:clear`, `tmp:clear` | none | Choice: not built |
| `db:test:prepare`, `zeitwerk:check`, `rails -T`, `encrypted:edit` | not by these names: `boot_test` prepares the test database; `cargo loco doctor --wiring` finds files that are not declared or registered; `cargo loco task` lists the tasks and `cargo loco help` the commands; `cargo loco credentials edit` is for the credentials only | Choice |
| `dev:cache`, `db:system:change`, `restart`, `assets:precompile`, `plugin new` | none. Set `cache:` in `config/development.yaml`; change `database.uri` and the `sqlite` or `postgres` feature of `loco-rs`; restart the process, which `cargo loco watch` does after an edit; build the frontend with its own bundler; make a crate with `cargo new --lib` | Choice: a setting or another tool does it |
| `initializers`, `db:environment:set`, `credentials:diff` | none | Choice: not built |
| `date_time` does not exist | Loco's `date_time` has no time zone; Rails' `datetime` becomes `tstz` | Choice |
| generators `resource`, `helper`, `channel`, `mailbox`, `system_test`, `integration_test`, `jbuilder`, `scaffold_controller`, `script`, `benchmark`, `generator`, `application_record` | none | Choice: not built |
| `test/models/post_test.rb` | `tests/models/post.rs` | Choice: everything in `tests/` is a test, so the name does not say it again |
| `db:fixtures:load FIXTURES=posts` | `cargo loco db fixtures load` loads every file of the folder | Choice: picking files is not built |
| `rails r`, `rails t` | `cargo loco runner`, `cargo loco test`; `t` is `task` | Choice |
| `/up` answers a green or red page | `/up` answers JSON, 200 or 503 | Choice: machines read it |
| `slug:string:uniq` adds `index_posts_on_slug` | the column is `UNIQUE`, and the database names the constraint | Choice: the rule stands with the column |
| `g model Post user:references slug:string` keeps the order you typed | the `references` columns come after the others | Choice: a model lists its own fields first, then what it belongs to |
| `turbo:install`, `stimulus:install`, `importmap:install` and their `:node` and `:bun` forms | none; a script tag in your layout loads Turbo, and `loco_rs::controller::turbo` answers it | Choice: no JavaScript tool is chosen for you |
| `db:seed:replant` empties the tables | `db seed --reset` drops them, runs the migrations and seeds (`db:seed:replant` runs it) | Choice: one way to start over |

---

## Task vs. Job vs. Scheduler

Rails answers this cleanly and Loco copies the answer exactly. Getting this
wrong is the most common structural mistake in generated Loco code.

| Loco | Rails ancestor | Triggered by | Runs in | Use when |
|---|---|---|---|---|
| **`Task`** | `rake task` | a human, at a CLI: `cargo loco task <name>` | its own process, runs once, exits | one-off or operational work: backfills, reports, imports, admin surgery |
| **`Job`** | Active Job | your code, during a request: `perform_later` | a queue worker process | the request must return before the work finishes: email, thumbnails, webhooks |
| **Scheduler** | `whenever` / cron | the clock, per the `scheduler:` block in `config/<env>.yaml` | **shells out** to a task or command | something must happen on a wall-clock schedule |

The critical structural fact: **the scheduler does not contain work.** Its `Job`
struct holds a `run: String` that is "a task name and also task arguments," and
it executes it as a subprocess. So recurring work in Loco is always *two*
pieces — a `Task` that does the thing, and a scheduler entry that runs that task
on a cron expression. Exactly like `whenever` generating a crontab that calls
`rake`.

Decision procedure:

- Does a user's HTTP request need to return before this finishes? → **Job**.
- Does it need to happen every night at 3am? → **Task**, plus a **scheduler**
  entry pointing at it.
- Will a human run it by hand, once or occasionally? → **Task**.
- Is it "every night at 3am, and it's slow"? → still a **Task** on a schedule.
  The scheduler runs it in its own process; it does not need to be a worker.

`tokio::spawn` is never the answer. It is not durable, not retried, not
observable, and dies with the process. If you find yourself reaching for it, you
want a `Job`.

---

## The principles, operationally

Check your own output against these before you finish.

### P1 — Use the batteries

Loco ships the infrastructure. Reaching for an external crate, or hand-writing
infrastructure, when Loco ships the capability is the single most common failure
mode in agent-written Loco code.

| You need | Use | Not |
|---|---|---|
| send email | a mailer in `src/mailers/`, `PostMailer::updated(&post, &user).deliver_later(&ctx)`; one with a token goes through a job on the record | `lettre`, a hand-built SMTP client |
| sign users in | `cargo loco generate authentication` | hand-written sign-in |
| store a password | `#[has_secure_password]` on the model | `argon2`, `bcrypt`, `rand` directly |
| hash another secret | `loco_rs::hash::hash_password` / `verify_password` | the same |
| run work out-of-band | `Job` + `perform_later` | `tokio::spawn` |
| retry a failing job | the queue's retry configuration | a hand-rolled loop with `tokio::time::sleep` |
| store a file | `ctx.storage` | `std::fs`, an S3 SDK |
| cache a value | `ctx.cache` | a `HashMap` in a `OnceLock` |
| a unique public id | a `Uuid` column filled by `#[column(generate = ..)]` | your own id scheme |
| paginate | `Query<PaginationQuery>` in, `.paginate(page, page_size)`, `Pager` out | manual `LIMIT`/`OFFSET` arithmetic |
| validate | `#[validate(..)]` on the model | `if` checks in a handler |
| read a setting | one `AppSettings` struct: `Settings<T>` in a handler, `ctx.settings::<T>()` elsewhere; `.env` for local values | `std::env::var`, `dotenvy` |
| the current time | `ctx.clock.now()`, or `loco_rs::clock::now()` where no ctx is in reach | `Utc::now()`, `Local::now()`, `SystemTime::now()` |

Reinvention does not always show up in `Cargo.toml`. A hand-rolled retry loop
adds no dependency and is still a P1 violation.

### P2 — Fat model, slim controller

Finders, creation and state transitions on the model's `impl` (`impl User`).
Transitions consume `self` and return the updated record. The handler
orchestrates:

```rust
use crate::{
    jobs::notify_commenters_job::NotifyCommentersJob, models::post::Post, views::posts::PostView,
};

#[debug_handler]
async fn publish(State(ctx): State<AppContext>, Record(post): Record<Post>) -> Result<Response> {
    let post = post.publish_now().await?;
    NotifyCommentersJob::perform_later(&ctx, &post).await?;
    format::json(PostView::new(&post))
}
```

If `src/models/<name>.rs` is nothing but the `#[model]` struct while the
controller is 80 lines, the design is inverted.

### P3 — Validation and invariants live on the model

`#[validate(..)]` on the field for rules (`email`, `length(minimum = 2)`,
`uniqueness`); every `create` and `update` runs them. `#[column(generate = ..)]` for
derived fields (a public id, a slug), and `Callbacks` for anything that needs code.
Do not duplicate a rule inline in a handler that the model already enforces.

The shape of a request is checked at the edge instead: `Valid<Json<T>>` runs the
params struct's `validator` rules before the handler body, and `ValidWith` adds
rules that need the database (`recipes/endpoint.md`, "Validating input").

### P4 — Config, not environment

`config/<env>.yaml` → `ctx.config`. No `std::env::var` in application code.

### P5 — Respect the framework's contracts

- A multi-statement invariant needs a transaction: `transaction(async |_tx| { .. }).await`.
  A check-then-insert without one is a race, not a validation.
- Never serialize a model straight to the client. `#[model]` does not derive
  `Serialize`, and adding it so `format::json(user)` compiles leaks the
  password hash and API key. Render a view struct from
  `src/views/`.
- Use `loco_rs::prelude::*`. If you are importing `axum::` types directly in a
  controller, you are probably re-deriving something the prelude gives you.

**Never block the thread in a handler.** All requests share a few threads (one
per CPU core), and a thread is free only at an `.await`. `std::thread::sleep`,
`std::fs` on large files, a blocking client, or heavy CPU work stops every other
request on that thread; a few at once stop the whole server, `/_ping` included.
Use the async version, wrap it in
`tokio::task::spawn_blocking(move || ..).await`, or make it a `Job`.

### P6 — Generate, then edit

`cargo loco generate model|scaffold|controller|job|mailer|task|migration`.
The generator writes the file *and* the wiring. Hand-written wiring is where
"the code exists but is never reached" bugs come from.

---

## The smells, ranked

If you produce any of these, the code is not idiomatic Loco:

1. A model serialized directly to a response (leaks credentials).
2. `tokio::spawn` for background work, or blocking code in a handler (P5).
3. A new dependency for something in the P1 table.
4. Business logic or raw queries in a handler while the model file is empty.
5. `std::env::var` in application code.
6. A hand-rolled retry/backoff loop.
7. Check-then-insert with no transaction.
8. Inline `if` validation duplicating a `#[validate]` rule.
9. A field assigned on a record (`user.name = ..`) and expected to persist →
   `user.change().set(User::name, ..).update()`.
10. `.unwrap()` / `.expect()` in a handler or worker.
11. `Utc::now()` / `Local::now()` in app code → `ctx.clock.now()` (or
    `loco_rs::clock::now()`), so tests can travel the clock instead of sleeping.
12. `ctx.config.settings::<T>()` in a handler → `Settings<T>` (parsed once,
    validated in `after_context`).
13. `ctx.shared_store.get::<T>().ok_or(..)` in a handler → `Service<T>`.
14. A hand-rolled uniqueness or existence query in a handler
    (`Post::filter(..).count()` before an insert) → `Rules::unique` /
    `Rules::exists` in a `ValidateWith` impl, extracted with `ValidWith`.
15. A counter kept with `ctx.cache.get` then `insert` (loses updates when two
    requests overlap) → `ctx.cache.increment` / `increment_with_expiry`. The
    same goes for a "is someone already doing this" flag → `ctx.cache.lock`.
16. `.await?.ok_or(Error::NotFound)?` or a local `not_found()` helper →
    `.await.or_404()?` (`OrNotFound`, in the prelude).
17. A hand-written `impl From<MyError> for loco_rs::Error` (usually via
    `CustomError`) → `impl HttpError for MyError`, or
    `#[derive(HttpError)]`.
18. `format!("/posts/{}", id)` (or a URL typed into a template) for one of
    your own routes → `path(posts::show, &post)` in a handler,
    `ctx.url_for(posts::show, id)` in a mailer or worker,
    `{{ path(to='posts::show', id=post.id) }}` in a view. A renamed handler
    then fails to compile instead of leaving a dead link.

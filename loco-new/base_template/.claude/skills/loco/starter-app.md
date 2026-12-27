# The app you are standing in

`loco new` does not produce an empty project. It produces a working app with
authentication, a user model, mailers, example tasks, an example job, and a
passing test suite. **Most of what you are about to be asked to build already
has a working example in the tree.**

Read this before exploring the app by hand. Exploring costs turns and this file
is exact.

---

## Setting up a new app

Six templates. After picking one you answer the questions its row says "asks" for, and, with
serverside assets, whether to embed them:

| Template | DB | Background | Assets |
|---|---|---|---|
| Saas App with server side rendering | asks | asks | **serverside** (pinned) |
| Saas App with client side rendering | asks | asks | **clientside** (pinned) |
| Saas App with Inertia | asks | asks | **inertia** (pinned) |
| Rest API (with DB and user auth) | asks | asks | **none** (pinned) |
| lightweight-service | **none** (pinned) | **async** (pinned) | **none** (pinned) |
| Advanced | asks | asks | asks |

The three answers, with their CLI flag values:

| Flag | Values | Meaning |
|---|---|---|
| `--db` | `sqlite` (default), `postgres`, `none` | SQLite is a file, zero setup. Postgres needs a reachable instance. |
| `--bg` | `queue-sqlite` / `queue-postgres` (default, matching `--db`), `async` (default with `--db none`), `queue-redis`, `blocking` | `async` runs jobs in-process — no separate worker process. `queue-*` needs that backend reachable and a `cargo loco start --worker`. `blocking` **blocks the request** until the job finishes; it is for tests. |
| `--assets` | `serverside` (default), `clientside`, `inertia`, `none` | `serverside` = Tera templates in `assets/`. `clientside` = a React SPA in `frontend/` over a JSON API. `inertia` = React pages in `frontend/` that controllers render, no JSON API. `none` = pure JSON API. |

**Supplying all three flags skips every prompt.** Add `--name` and the run is
fully non-interactive, which is how you should always invoke it:

```sh
loco new --name blog --db sqlite --bg async --assets none
```

`--embedded-assets` bakes static files into the binary. Serverside only — it is
**silently ignored** for the others. `--kamal` also writes `config/deploy.yml`.

### What to ask the user before running it

You need exactly three facts, and there are good defaults for all of them. Ask
in this order, and stop asking as soon as the answers are determined:

1. **What kind of app** — JSON API, server-rendered pages, React pages rendered by
   controllers (Inertia), or a React SPA over a JSON API?
   That picks the template and pins `--assets`. If they do not care: JSON API for
   an app without pages, else server-rendered pages (Tera). Inertia for React pages
   that no other client shares; the SPA when the API has other clients too.
2. **Which database** — SQLite unless they say otherwise, or they mention
   deploying somewhere with a managed Postgres. `none` only if they explicitly
   want no persistence.
3. **Background work** — `async` unless they need jobs to survive a restart or
   to run on separate machines, which means a `queue-*` backend.

Do not ask about anything else. Auth, mailers, and the test harness are not
choices — they come with a database.

---

## What you land in

With a database (`--db sqlite|postgres`), which is the common case:

```
src/
  app.rs                    Hooks impl — jobs, tasks, initializers are registered HERE
  routes.rs                 every route is drawn HERE
  controllers/sessions.rs   sign in and out
  controllers/passwords.rs  reset a password by mail
  models/
    user.rs                 the `#[model]` User: `#[has_secure_password]`, finders, validation
    session.rs              one row per signed-in browser or client
  mailers/passwords_mailer.rs  the reset link; templates in assets/views/passwords_mailer/
  jobs/password_reset_job.rs  sends that mail; the queue holds the address, not the link
  tasks/user_create.rs      a working Task
  tasks/user_delete.rs      a second working Task
  jobs/download_job.rs      a working Job
  views/common.rs           ApiError; `scaffold` adds views/<plural>.rs (a ts-rs `<Model>View`) beside it
  migrations/mod.rs         `orm::migrations!` — the list of migrations, in order
  migrations/m..._create_users_and_sessions.rs  the users and sessions tables
db/seeds/users.yaml         seed data for `cargo loco db seed`
tests/
  requests/sessions.rs      request tests for signing in
  requests/prepare_data.rs  sign_in_ann: signs the `ann` fixture (tests/fixtures/users.yml) in
  tasks/user_create.rs      task tests (and user_delete.rs)
config/{development,test,production}.yaml
```

Each config file includes a `cache:` block (`InMem` in development and test; `Database` in production when the app has a database, else `InMem`), so `ctx.cache` stores values out of the box.

Conditional pieces:

| Condition | You also get |
|---|---|
| `--assets serverside` | `assets/` (Tera views, i18n, static files) and `src/initializers/view_engine.rs`; sign-in is HTML forms and a cookie |
| `--assets clientside` | `frontend/` — a Vite + React + react-router SPA with a typed API client, login and password reset pages, and auth guard |
| `--assets inertia` | `frontend/` — Vite + React pages rendered by controllers, with a worked page and form (`src/controllers/greetings.rs`, `frontend/src/pages/Home.tsx`, `tests/requests/greetings.rs`); sign-in is React pages and a cookie. See `recipes/endpoint.md` |
| `--db none` | **no** models, migration, mailers, fixtures, or auth. You get `src/controllers/home.rs` + `src/views/home.rs` instead. |

Auth and mailers are tied to the database: a db app always has both, a `--db
none` app has neither. There is no flag to separate them.

**`cargo loco start` works immediately**, on PostgreSQL once `cargo loco db prepare` has
created the database. So does `cargo test`, which makes its own. If either fails
on a freshly generated app, the problem is the environment, not your code.

---

## The starter app is your best reference

Before reading a recipe, read the working example that is already on disk. It
compiles, it is idiomatic by construction, and it is shorter than prose.

| Writing this | Read this first |
|---|---|
| a model with finders and validation | `src/models/user.rs` |
| a migration | `src/migrations/m..._create_users_and_sessions.rs` |
| a controller with routes and params | `src/controllers/sessions.rs` |
| a `Task` | `src/tasks/user_create.rs` |
| a `Job` | `src/jobs/download_job.rs` |
| a mailer, with templates | `src/mailers/passwords_mailer.rs` |
| a request test | `tests/requests/sessions.rs` |
| a request test that needs a signed-in user | `tests/requests/prepare_data.rs` |
| a test with the database and fixtures | `tests/tasks/user_create.rs` |
| registering anything | `src/app.rs` |

`src/routes.rs` and `src/app.rs` are the most important files to read. Every
route is drawn in the first; every job, task and initializer is registered in
the second. They show you the exact shape your own must take.

---

## What authentication already gives you

This is the output of `cargo loco generate authentication`. Do not rebuild any
of it:

- `User::register`, `find_by_email`, `reset_password`, `sign_out_everywhere`
- password hashing, `authenticate` and reset tokens, from `#[has_secure_password]`
- `Session::start` / `Session::end`, so a sign-in can be revoked
- `CurrentUser<User>` in any handler
- every route behind `RequireAuthentication` except the ones listed in
  `allow_unauthenticated`, so what you generate is protected
- `sign_in_ann` in `tests/requests/prepare_data.rs`
- a rate limit on sign-in and on the reset mail
- `#[validate(..)]` rules (email format, unique email), run by every create and update

There is no registration, email verification or magic link. If a request
involves users, extend `src/models/user.rs` rather than creating a parallel
model. See `recipes/auth.md`.

---

## First moves after `loco new`

```sh
cd <app>
cargo loco db prepare      # creates the database and its tables; `doctor` fails without them
cargo loco doctor          # confirms DB reachability and config before you write anything
cargo loco routes          # what is already served
cargo test                 # the baseline is green; keep it that way
```

Run `cargo loco routes` again after every generator. It is the cheapest proof
that what you generated is actually reachable — a route that does not appear
there is not wired, no matter what the file contains.

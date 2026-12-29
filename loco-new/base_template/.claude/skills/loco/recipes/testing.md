# Recipe: testing

Loco ships the harness. `use loco_rs::testing::prelude::*;` gives you app boot,
a database, and an HTTP client — do not stand up a server or a connection
yourself.

## `boot_test`

`boot_test::<App>()` boots the app in the `test` environment and returns a
`TestApp`: `app.request` (the HTTP client) and `app.ctx`. Each test runs in its
own transaction that is rolled back when the test ends, so tests run in parallel
and need no `#[serial]`, truncation or cleanup.

`myapp` below is a placeholder for **your crate's name**, the `name` under
`[package]` in `Cargo.toml`.

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App;
use myapp::models::user::User;

#[tokio::test]
async fn can_sign_in() {
    let app = boot_test::<App>().await.unwrap();
    let user = User::new()
        .set(User::email, "test@loco.com")
        .set(User::password, "12341234");
    app.scope(user.create()).await.unwrap();

    let response = app
        .request
        .post("/api/session")
        .json(&serde_json::json!({
            "email": "test@loco.com",
            "password": "12341234"
        }))
        .await;

    assert_eq!(response.status_code(), 200);
}
```

A request finds the test database by itself. A test that calls model code
directly wraps the call in `app.scope(..)`; a query goes in an `async` block:
`app.scope(async { Post::count().await }).await?`.

Options go before the `.await`: `.fixture_path("tests/fixtures")`,
`.isolated()` (a database of its own, for tests that need a real commit or a
second connection),
`.config(config)` and `.request_config(..)`.

On Postgres all tests share one database, and two that change the same row, or
insert the same unique value (an email), run one after the other: the second
waits until the first test ends. So a test that updates or destroys a row
creates its own, with its own unique values; where that is awkward, boot
`.isolated()`.

Everything the app does in a test runs on the test's connection: requests, jobs,
mailers, tasks, `loco_rs::spawn`, replicas and `multi_db` databases. A
`transaction(..)` or `ctx.db.begin()` is a savepoint there, and `after_commit`
runs when it commits. A failed create, update or destroy (a unique violation)
undoes only itself, so the test can go on; a failed raw statement aborts the
test's transaction on Postgres, unless it is in a `transaction(..)`. A spawned
task that outlives the test gets an error and writes nothing: await its handle
when the test needs its rows. `db.acquire()` and `db.connection_pool()` checkouts
are refused in a test that is not `.isolated()`.

(An app with server-rendered pages signs in with a form at `/session`; its
`tests/requests/sessions.rs` shows that.)

Behind session auth (`auth.strategies` has `session`), sign in with `sign_in`
from the prelude (Devise's `sign_in user`) instead of posting a form:

```rust
let mut app = boot_test::<App>().await?;
// the value your `SessionUser::find_by_session_id` looks up; with the generated
// sign-in, the `token` of `Session::start(&user, RemoteIP::None, None)`
let session_id = "1";
sign_in(&mut app.request, &app.ctx, session_id).await?;
app.request.get("/dashboard").await.assert_status_ok();
app.request.clear_cookies(); // signed out
```

`assert_response(&res, Expected::Success)` is Rails' `assert_response :success`
(also `Redirect`, `Missing`, `Error`, or a number: `422`); a failure shows the
body or the redirect's target.

In an Inertia app, `inertia_page(&res)` is the page a response carries, HTML or
JSON: `inertia_page(&res)["props"]["errors"]`. No frontend build is needed.

With `strategies: [jwt]`, send the token of `POST /api/session` with
`.authorization_bearer(&token)`.

## Fixtures

One YAML file per table under `tests/fixtures/` (`users.yml`), rows keyed by
name. `boot_test` loads them and a test asks for a row by that name:

```rust
let ann = app.fixture::<User>("ann").await?;
```

## Jobs, mail and tasks

`boot_test` swaps the configured queue for an in-memory one and stubs the
mailer, so these work without Redis, Postgres queues or `mailer:` config:

```rust
let app = boot_test::<App>().await?;
let params = serde_json::json!({ "title": "Hello", "body": "World" });
app.request.post("/api/posts").json(&params).await.assert_status_ok();

app.assert_enqueued_jobs(1);
app.perform_enqueued_jobs().await?;  // runs them, and any they enqueue

app.assert_emails(1);                // mail actually delivered
assert!(app.deliveries().messages[0].contains("Welcome"));

app.run_task("prune_drafts", &[("days", "30")]).await?;
```

With `workers.mode: ForegroundBlocking` (the generated `test.yaml`) jobs are
recorded *and* run as soon as they are enqueued. With `BackgroundQueue` they
are only recorded until `perform_enqueued_jobs()`, which is how to test
"enqueued but not yet sent": `assert_enqueued_emails(1)` then
`assert_no_emails()`. Counts are since boot or the last
`clear_enqueued_jobs()`.

## Model tests

Run the model code in `app.scope(..)`:

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App; // `myapp` is the name of your package
use myapp::models::user::User;

#[tokio::test]
async fn can_create_user() {
    let app = boot_test::<App>().await.unwrap();

    let user = User::new()
        .set(User::email, "new@example.com")
        .set(User::password, "12341234");

    assert!(app.scope(user.create()).await.is_ok());
}
```

## Time travel

Expiry rules — a reset token older than 15 minutes, a trial that ends after 30
days — are tested by moving the app's clock, not by sleeping or back-dating
rows. Read the time through `ctx.clock.now()` (or `loco_rs::clock::now()` in a
model method that has no ctx) and the test controls it:

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App;

#[tokio::test]
async fn reset_tokens_expire() {
    let app = boot_test::<App>().await.unwrap();
    // ... request a reset token ...

    app.ctx.clock.travel(chrono::Duration::minutes(16));

    // ... the reset now fails ...
}
```

| Call | Effect |
|---|---|
| `ctx.clock.freeze()` | stop the clock at the current time |
| `ctx.clock.travel(duration)` | jump forward (or back, with a negative duration) and stay frozen there |
| `ctx.clock.travel_to(datetime)` | jump to a fixed `DateTime<Utc>` and stay frozen there |
| `ctx.clock.travel_back()` | return to wall time |
| `ctx.clock.scope(fut).await` | run `fut` with `loco_rs::clock::now()` reading this clock |

Every clone of `ctx.clock` shares one state, and every request runs inside its
scope, so JWT expiry, sessions, sealed cookies, webhook timestamps and the
in-memory and database caches all follow it. A model method called directly
from a test (not through a request) reads the travelled time through
`ctx.clock.now()`; if it uses `loco_rs::clock::now()`, wrap the call in
`app.scope(..)`. The scope also covers routes and layers added in
`Hooks::after_routes` and `Initializer::after_routes`, jobs, tasks, streamed
bodies (SSE, Turbo Streams) and what `loco_rs::spawn` starts.

Not travelled — these read the wall clock:

- Redis TTLs (the cache and session store expire server-side);
- `loco_rs::clock::now()` in anything a handler starts with `tokio::spawn`
  (another reason not to): use `loco_rs::spawn`;
- the scheduler's cron timing.

## Test configuration

`config/test.yaml` is what makes tests deterministic:

```yaml
workers:
  mode: ForegroundBlocking     # jobs run inline, before `perform_later` returns
mailer:
  stub: true                   # capture mail instead of sending it
```

`ForegroundBlocking` is the important one. With `BackgroundQueue` a job waits for
`app.perform_enqueued_jobs()`.

## Snapshots

The repo convention is `insta`. Redact anything non-deterministic — ids,
timestamps, tokens — or the snapshot fails on every run:

```rust
use insta::{assert_debug_snapshot, with_settings};

with_settings!({filters => cleanup_user_model()}, {
    assert_debug_snapshot!(user);
});
```

`loco_rs::testing::prelude` ships redaction helpers (`cleanup_user_model`
and `cleanup_email`) — use them rather than hand-writing regexes.

Review the `.snap` diff before accepting a regenerated snapshot, and delete any
stray `*.snap.new`.

## Running

```sh
cargo test                       # everything
cargo test --all-features
cargo test can_sign_in           # one test by name
```

## Before calling work done

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

A change is not finished until all three are clean.

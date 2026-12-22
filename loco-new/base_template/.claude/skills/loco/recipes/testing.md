# Recipe: testing

Loco ships the harness. `use loco_rs::testing::prelude::*;` gives you app boot,
a database, and an HTTP client — do not stand up a server or a connection
yourself.

## Request tests

`myapp` below is a placeholder for **your crate's name** — the `name` under
`[package]` in `Cargo.toml`. Getting this wrong produces
`cannot find module or crate`.

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App;
use myapp::models::user::User;
use serial_test::serial;

#[tokio::test]
#[serial]
async fn can_sign_in() {
    request::<App, _, _>(|request, _ctx| async move {
        User::register("test@loco.com", "12341234").await.unwrap();

        let response = request
            .post("/api/session")
            .json(&serde_json::json!({
                "email": "test@loco.com",
                "password": "12341234"
            }))
            .await;

        assert_eq!(response.status_code(), 200);
    })
    .await;
}
```

(An app with server-rendered pages signs in with a form at `/session`; its
`tests/requests/sessions.rs` shows that.)

`request::<App, _, _>(...)` boots the app, hands you an HTTP client and the
`AppContext`, and tears down afterwards.

**`#[serial]` is not optional** for tests that touch the database. Without it,
concurrent tests share one database and interfere — a class of flake that looks
like a real bug.

Behind session auth (`auth.strategies` has `session`), sign in with `sign_in`
from the prelude (Devise's `sign_in user`) instead of posting a form:

```rust no-syntax-check="closure body fragment"
request::<App, _, _>(|mut request, ctx| async move {
    let session = Session::start(&user, RemoteIP::None, None).await.unwrap();
    sign_in(&mut request, &ctx, session.token.clone()).await.unwrap();
    request.get("/dashboard").await.assert_status_ok();
    request.clear_cookies(); // signed out
})
```

With `strategies: [jwt]`, send the token of `POST /api/session` with
`.authorization_bearer(&token)`.

## Asserting that mail was sent

With `mailer: { stub: true }` in `config/test.yaml`, nothing leaves the process
and every message is recorded. Read them off the context — there is no mock to
install and no SMTP server to stand up:

```rust
#[tokio::test]
#[serial]
async fn deactivating_emails_the_user() {
    request::<App, _, _>(|request, ctx| async move {
        // ... do the thing that should send mail ...

        let deliveries = ctx.mailer.deliveries();
        assert_eq!(deliveries.count, 1);
        assert!(deliveries.messages[0].contains("your account is closed"));
    })
    .await;
}
```

`deliveries()` returns `Deliveries { count: usize, messages: Vec<String> }`,
where each message is the full rendered mail including headers. It is available
under the `testing` feature, which the generated app already enables for tests.

`ctx.mailer` is always present. Without a `mailer:` block it has no transport:
sending fails and `deliveries()` is empty, so a zero count here can mean the
block is missing from `config/test.yaml`, not that mail was not sent.

## Jobs, mail and tasks in a `boot_test` app

`boot_test` swaps the configured queue for an in-memory one and stubs the
mailer, so these work without Redis, Postgres queues or `mailer:` config:

```rust
let app = boot_test::<App>().await?;
app.request.post("/api/posts").json(&params).await.assert_status_ok();

app.assert_enqueued_jobs(1);
app.assert_enqueued_with::<IndexPost>(&IndexPostArgs { id: 1 });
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
`clear_enqueued_jobs()`; `enqueued_jobs_of::<J>()` and `performed_jobs()`
give the records themselves.

## Model tests

```rust
#[tokio::test]
#[serial]
async fn can_create_user() {
    let boot = boot_test::<App>().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();

    let user = User::register("new@example.com", "12341234").await;
    assert!(user.is_ok());
}
```

## Time travel

Expiry rules — a reset token older than 15 minutes, a trial that ends after 30
days — are tested by moving the app's clock, not by sleeping or back-dating
rows. Read the time through `ctx.clock.now()` (or `loco_rs::clock::now()` in a
model method that has no ctx) and the test controls it:

```rust
#[tokio::test]
#[serial]
async fn reset_tokens_expire() {
    request::<App, _, _>(|request, ctx| async move {
        // ... request a reset token ...

        ctx.clock.travel(chrono::Duration::minutes(16));

        // ... the reset now fails ...
    })
    .await;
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
`ctx.clock.scope(..)`. The mutators exist only under the `testing`
feature. The scope also covers routes and layers
added in `Hooks::after_routes` and `Initializer::after_routes`.

Not travelled — these read the wall clock:

- Redis TTLs (the cache and session store expire server-side);
- background jobs that run in a queue worker, including `BackgroundAsync`
  jobs enqueued from a request (they run on their own task, outside the
  request's scope);
- anything a handler starts with `tokio::spawn` (another reason not to);
- a streamed body (SSE, Turbo Streams) produced after the handler returned:
  the response stream is polled outside the request scope;
- the scheduler's cron timing.

Wrap such code in `ctx.clock.scope(..)` if a test needs it on the test clock.

## Test configuration

`config/test.yaml` is what makes tests deterministic:

```yaml
workers:
  mode: ForegroundBlocking     # jobs run inline — no race with assertions
mailer:
  stub: true                   # capture mail instead of sending it
database:
  dangerously_truncate: true   # clean slate per run
```

`ForegroundBlocking` is the important one. With a real queue, `perform_later`
returns before the job runs and your assertion races it.

## Fixtures and seeds

Put YAML fixtures under `src/fixtures/` and load them:

```rust
seed::<App>(&boot.app_context).await.unwrap();
```

## Snapshots

The repo convention is `insta`. Redact anything non-deterministic — ids,
timestamps, tokens — or the snapshot fails on every run:

```rust
use insta::{assert_debug_snapshot, with_settings};

with_settings!({filters => cleanup_user_model()}, {
    assert_debug_snapshot!(user);
});
```

`loco_rs::testing::prelude` ships redaction helpers (`cleanup_user_model`,
`cleanup_date`, `cleanup_email`) — use them rather than hand-writing regexes.

Review the `.snap` diff before accepting a regenerated snapshot, and delete any
stray `*.snap.new`.

## Running

```sh
cargo test                       # everything
cargo test --all-features
cargo test can_register          # one test by name
```

## Before calling work done

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

A change is not finished until all three are clean.

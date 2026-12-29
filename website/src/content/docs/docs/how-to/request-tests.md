---
title: Write request (controller) tests
description: Drive your app's routes in process with boot_test, sign a user in, and assert on jobs and mails.
sidebar:
  order: 50
---

Goal: call your app's endpoints from a test, without a bound port, and assert on what happened.

## 1. Enable the feature

```toml
[dev-dependencies]
loco-rs = { version = "*", features = ["testing"] }
```

## 2. Write a test

`boot_test::<App>()` boots the app in the `test` environment. `app.request` is an [axum-test](https://crates.io/crates/axum-test) `TestServer` over your routes, and everything the test writes is rolled back when it ends.

```rust
use myapp::app::App;
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn lists_posts() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app.request.get("/api/posts").await;

    assert_response(&res, Expected::Success);
    Ok(())
}
```

`assert_response` takes `Expected::Success` (any `2xx`), `Redirect` (`3xx`), `Missing` (`404`) or `Error` (`5xx`), as in Rails, or one status: `assert_response(&res, 422)`. When it fails it shows the response body, or where the response redirects to. The assertions of axum-test (`res.assert_status_ok()`, `res.assert_json(..)`) work too.

On PostgreSQL the tests share one database, so a test that updates or destroys a row, or inserts a unique value, uses one no other test touches (see [model tests](/docs/how-to/model-tests#4-options)).

## 3. Sign in

`sign_in` (Devise's `sign_in user`) puts a session cookie on the test server without going through the sign-in form. A helper in `tests/requests/prepare_data.rs` keeps it in one place:

```rust
use loco_rs::testing::prelude::*;
use myapp::models::user::User;

pub async fn sign_in_ann(app: &mut TestApp) -> Result<User> {
    let user = app.fixture::<User>("ann").await?;
    sign_in(&mut app.request, &app.ctx, user.id.to_string()).await?;
    Ok(user)
}
```

The third argument is what your `SessionUser::find_by_session_id` receives: here the user's id. `generate authentication` writes this function for you. There it passes the token of a new session, `Session::start(&user, RemoteIP::None, None)`. A JSON app sends a bearer token instead, and its `sign_in_ann` sets the `Authorization` header with `app.request.add_header(..)`. Either way the next requests are signed in:

```rust
use super::prepare_data::sign_in_ann;

#[tokio::test]
async fn creates_a_post() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    sign_in_ann(&mut app).await?;

    let res = app
        .request
        .post("/api/posts")
        .json(&serde_json::json!({ "title": "Hello", "content": "World" }))
        .await;

    res.assert_status(axum::http::StatusCode::CREATED);
    Ok(())
}
```

## 4. Jobs, mails and tasks

Jobs and mails land in memory, as with Rails' test adapters.

```rust
app.assert_enqueued_jobs(1);                 // queued by the request
app.perform_enqueued_jobs().await?;          // run what is waiting
app.assert_performed_jobs(1);
app.assert_emails(1);                        // app.deliveries() has the messages
app.run_task("user:create", &[("email", "new@example.com"), ("password", "securepassword")]).await?;
```

These are methods of `app` itself. `app.assert_enqueued_with::<ReportJob>(&args)` also checks the job and its arguments, and `run_task` takes the name of the task, not its type.

Under `workers.mode: ForegroundBlocking`, the generated test config, a job also runs before `perform_later` returns.

A job queued inside a `transaction(..)` block shows up in these assertions once the block has committed, and never when it rolls back. The transaction a test itself runs in does not count: jobs queued directly in it are there at once.

## 5. Assert on the response

```rust
let res = app.request.get("/api/posts/1").await;

res.assert_status_ok();
res.assert_json(&serde_json::json!({ "title": "Hello" }));
let body: serde_json::Value = res.json();
```

For HTML, use the [selector assertions](/docs/how-to/fixtures-snapshots#html-assertions-with-select) on `res.text()`.

## 6. Test server settings

```rust
let app = boot_test::<App>()
    .request_config(RequestConfigBuilder::new().save_cookies(true).build())
    .await?;
```

Use `save_cookies` when a flow sets the cookie itself, such as posting the sign-in form.

## 7. Move the clock instead of sleeping

```rust
app.ctx.clock.travel(chrono::Duration::minutes(16)); // the reset link has now expired
```

`freeze()`, `travel_to(..)` and `travel_back()` work too. App code must read the time through `ctx.clock.now()` or `loco_rs::clock::now()`. Redis TTLs and the scheduler run on wall time.

## Verify it

```sh
cargo test
```

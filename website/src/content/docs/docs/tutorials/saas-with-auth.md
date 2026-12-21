---
title: Build a Small Authenticated App
description: Generate an app from the SaaS starter path, register and log in a user, call a JWT-protected endpoint, then protect one of your own.
sidebar:
  order: 3
---

Every Loco app generated with a database ships with a complete authentication suite: registration, login, email verification, password reset, magic links, and a JWT-protected "current user" endpoint — no extra generator, no starter template to hunt for. This lesson generates one, exercises the built-in auth flow end to end, then protects a resource of your own with the same JWT extractor the built-in endpoints use.

You should already be comfortable with the basics from [Your First App](/docs/tutorials/your-first-app).

## 1. Generate the app

```sh
loco new --name saas_app --db sqlite --bg async --assets serverside
cd saas_app
```

This is the same combination of flags Loco's own `examples/demo` app in the loco-rs repository is generated with — server-rendered assets, SQLite, and in-process async workers. Choosing a database is what turns on authentication: `auth` and `mailer` scaffolding are both included automatically whenever `--db` is `sqlite` or `postgres`, regardless of which starter you picked interactively — there's no separate "SaaS" flag to remember.

Confirm the auth routes are already there, with nothing else generated yet:

`routes` prints one line per route: its name if it has one, the method, the path, and the controller and action that answer it:

```sh
$ cargo loco routes
        Prefix Verb URI Pattern                        Controller#Action
loco_readiness GET  /_readiness                        monitoring#readiness
     loco_ping GET  /_ping                             monitoring#ping
   loco_health GET  /_health                           monitoring#health
               POST /api/auth/register                 auth#register
               GET  /api/auth/verify/{token}           auth#verify
               POST /api/auth/login                    auth#login
               POST /api/auth/forgot                   auth#forgot
               POST /api/auth/reset                    auth#reset
               GET  /api/auth/current                  auth#current
               POST /api/auth/magic-link               auth#magic_link
               GET  /api/auth/magic-link/{token}       auth#magic_link_verify
               POST /api/auth/resend-verification-mail auth#resend_verification_email
```

The three `_`-prefixed routes are Loco's built-in monitoring endpoints, added to every app; everything under `/api/auth` came with the database and is drawn in `src/routes.rs`.

## 2. Skip the SMTP dependency

Registering a user sends a welcome email through the configured mailer. `config/development.yaml` enables SMTP against `localhost:1025` by default, which means registration will fail with a 500 unless you either run a local SMTP catcher there, or tell the mailer to stub outgoing mail instead of sending it. For this lesson, stub it — open `config/development.yaml` and add `stub: true` under `mailer`:

```yaml
mailer:
  stub: true
  smtp:
    enable: true
    host: localhost
    # ...
```

<div class="infobox">
The generated <code>config/test.yaml</code> already sets <code>mailer.stub: true</code> — that's why your app's tests never need a live mailbox. You're applying the same setting to <code>development.yaml</code> so <code>cargo loco start</code> behaves the same way.
</div>

## 3. Start the app

```sh
cargo loco start
```

## 4. Register a user

```sh
$ curl --location 'localhost:5150/api/auth/register' \
     --header 'Content-Type: application/json' \
     --data-raw '{
         "name": "Loco user",
         "email": "user@loco.rs",
         "password": "12341234"
     }'
{}
```

An empty `{}` on success is intentional: the endpoint always answers the same way whether or not the email was already registered, so no request can be used to probe your user list.

## 5. Log in

```sh
$ curl --location 'localhost:5150/api/auth/login' \
     --header 'Content-Type: application/json' \
     --data-raw '{
         "email": "user@loco.rs",
         "password": "12341234"
     }'
```

```json
{
  "token": "eyJhbGciOiJIUzUxMiJ9...",
  "pid": "2b20f998-b11e-4aeb-96d7-beca7671abda",
  "name": "Loco user",
  "is_verified": false
}
```

`is_verified` is `false` because you haven't clicked the (stubbed, unsent) verification email — that's fine, **login doesn't require a verified email**, only a matching password. Save the `token`; every authenticated request below uses it as a bearer token.

## 6. Call the built-in protected endpoint

```sh
$ curl --location 'localhost:5150/api/auth/current' \
     --header 'Authorization: Bearer TOKEN'
```

```json
{
  "pid": "2b20f998-b11e-4aeb-96d7-beca7671abda",
  "name": "Loco user",
  "email": "user@loco.rs"
}
```

Under the hood, `current` is nothing special — it's a normal handler that takes `auth::JWT` as its first argument:

```rust
async fn current(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let user = User::find_by_pid(&auth.claims.pid, &ctx.db).await?;
    format::json(CurrentResponse::new(&user))
}
```

If the `Authorization` header is missing, malformed, or carries an expired/invalid token, axum never reaches your handler body — the `auth::JWT` extractor itself rejects the request with `401 Unauthorized`. Try it without the header to see that happen.

## 7. Protect a resource of your own

The pattern above works for any handler, not just the built-in ones. Generate a `notes` scaffold and apply its migration:

```sh
$ cargo loco generate scaffold notes title:string content:text
$ cargo loco db migrate
```

Scaffolds are secure by default: every handler in `src/controllers/notes.rs` already takes the JWT extractor (as `_auth`, because it only gates the request). To also know *who* is calling, rename it and look the user up in the `create` handler:

```rust
async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<CreateNote>,
) -> Result<Response> {
    // we only need to know the request carries a valid, known user
    let _current_user = User::find_by_pid(&auth.claims.pid, &ctx.db).await?;

    let item = Note::new()
        .set(Note::title, params.title)
        .set(Note::content, params.content)
        .create()
        .await?;

    Ok((StatusCode::CREATED, Json(NoteDto::from(item))).into_response())
}
```

`auth::JWT` is already in scope through `loco_rs::prelude::*`, which every generated controller imports; add `models::users::User` to the controller's `use crate::{..}` block. Restart the app and confirm the two behaviors:

```sh
# no token: rejected before your handler even runs
$ curl -X POST -H "Content-Type: application/json" \
    -d '{"title":"secret","content":"shh"}' localhost:5150/api/notes
# 401 Unauthorized

# with token: goes through (201 Created)
$ curl -X POST -H "Content-Type: application/json" \
    -H "Authorization: Bearer TOKEN" \
    -d '{"title":"secret","content":"shh"}' localhost:5150/api/notes
{"id":1,"title":"secret","content":"shh","created_at":"...","updated_at":"..."}
```

`list`, `get_one`, `update`, and `remove` on `notes` are protected the same way. For a public resource, generate it with `--no-auth`, or drop the `_auth: auth::JWT` argument from the handlers you want open.

## What's actually enforced, and what isn't

- The JWT secret and expiration live in `config/development.yaml` under `auth.jwt`. Every environment (`development`, `test`, `production`) gets its own generated secret — never share one across environments. See the [Configuration reference](/docs/reference/configuration) for every key under `auth:`.
- Tokens are signed HS512 by default, and the configured secret must be valid base64 — this is handled for you in the generated config, but matters if you ever hand-roll one.
- `auth::JWT` only checks that the token is valid and unexpired; it does not check `is_verified`. If your app needs "must have verified their email" as a business rule, check `user.email_verified_at.is_some()` yourself inside the handler, the same way you looked up the user by `pid` above.

## Next

- [Protect a Route with JWT](/docs/how-to/jwt-auth) — the full endpoint-by-endpoint reference: forgot/reset password, email verification, magic links, and API-key auth as an alternative to JWTs.
- [Configuration reference](/docs/reference/configuration) — every `auth:` and `mailer:` YAML key.
- [The Tour](/docs/tutorials/the-tour) — if you haven't yet, see models, workers, and tasks covered end to end.
- [Add a model](/docs/how-to/add-model) — keep building out `notes` (or your own resource) with relations and validation.

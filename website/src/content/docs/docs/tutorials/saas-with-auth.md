---
title: Build a Small Authenticated App
description: Generate an app, create a user, sign in, call a protected endpoint, then protect a resource of your own.
sidebar:
  order: 3
---

Every Loco app generated with a database can sign users in: by email and password, with a password reset. It is the output of `cargo loco generate authentication`, already run for you. This lesson generates an app, signs in, then protects a resource of your own.

You should already be comfortable with the basics from [Your First App](/docs/tutorials/your-first-app).

## 1. Generate the app

```sh
loco new saas_app --db sqlite --bg async --assets none
cd saas_app
```

Choosing a database is what turns on authentication. `--assets none` gives a JSON API, which is easy to follow with `curl`. With `--assets serverside` the same app signs in through HTML forms and a cookie instead.

`cargo loco routes` shows what is already there:

| Method | Path | Does |
|---|---|---|
| `POST` | `/api/session` | sign in |
| `GET` | `/api/session` | who is signed in |
| `DELETE` | `/api/session` | sign out |
| `POST` | `/api/passwords` | mail a reset link |
| `PATCH`, `PUT` | `/api/passwords/{token}` | set the new password |

It also lists `/`, a small JSON answer in `src/controllers/home.rs`, and the routes Loco adds: the monitoring endpoints `/up`, `/_ping`, `/_health` and `/_readiness`, and the jobs page at `/_loco/jobs`.

## 2. Create a user and start the app

There is no registration endpoint. Create a user with the task:

```sh
cargo loco db migrate
cargo loco task user:create email:user@loco.rs password:12341234
cargo loco start
```

## 3. Sign in

```sh
$ curl --location 'localhost:5150/api/session' \
     --header 'Content-Type: application/json' \
     --data-raw '{"email": "user@loco.rs", "password": "12341234"}'
```

```json
{
  "token": "eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzUxMiJ9...",
  "user": { "id": 1, "email": "user@loco.rs" }
}
```

A wrong password is `401`, and after 10 sign-ins in 3 minutes, right or wrong, the answer is `429`. The token is a JWT that names a row in the `sessions` table.

## 4. Call a protected endpoint

Put the token from the answer above in place of `TOKEN`:

```sh
$ curl --location 'localhost:5150/api/session' \
     --header 'Authorization: Bearer TOKEN'
```

The handler takes the user as an argument:

```rust
pub async fn show(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::json(UserView::new(&user))
}
```

`UserView`, in the same file, names the fields that go out: `id` and `email`.

Without a valid token the request is answered `401` before the handler runs. `curl -X DELETE` on the same URL signs out, and the token stops working.

## 5. Protect a resource of your own

Generate a `notes` scaffold and apply its migration:

```sh
$ cargo loco generate scaffold note title:string content:text
$ cargo loco db migrate
```

It is protected already: `src/routes.rs` has `routes.layer(RequireAuthentication)`, which closes every route that is not in `routes.allow_unauthenticated(..)`. The handlers in `src/controllers/notes.rs` need no auth code.

Restart the app and try both cases. If you signed out in step 4, sign in again for a new token:

```sh
# no token: rejected before the handler runs
$ curl -X POST -H "Content-Type: application/json" \
    -d '{"title":"secret","content":"shh"}' localhost:5150/api/notes
# 401 Unauthorized

# with a token: 201 Created
$ curl -X POST -H "Content-Type: application/json" \
    -H "Authorization: Bearer TOKEN" \
    -d '{"title":"secret","content":"shh"}' localhost:5150/api/notes
```

To know who is calling, add `CurrentUser(user): CurrentUser<User>` to a handler. For a public resource, generate it with `--no-auth`.

The generated tests in `tests/requests/notes.rs` sign a user in with `sign_in_ann` from `tests/requests/prepare_data.rs`, and run with `cargo test`.

## What to know

- The settings are under `auth:` in `config/*.yaml`. Production reads `JWT_SECRET` and `SESSION_SECRET` from the environment, and does not start with a missing or short one, or with the ones generated for development.
- The reset link is mailed by `PasswordsMailer`, from `PasswordResetJob`. The queue holds the address; the token is made when the job runs, so it is never stored. In development it is sent to SMTP on `localhost:1025`; run a local mail catcher there, or set `mailer.stub: true`.
- There is no registration or email verification. Add the ones your app needs on `User`.

## Next

- [Protect a Route](/docs/how-to/jwt-auth) — strategies, `RequireAuthentication`, and the `CurrentUser` extractor.
- [Configuration reference](/docs/reference/configuration#auth) — every `auth:` key.
- [The Tour](/docs/tutorials/the-tour) — models, workers, and tasks end to end.
- [Add a model](/docs/how-to/add-model) — keep building out `notes`.

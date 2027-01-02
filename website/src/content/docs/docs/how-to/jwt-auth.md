---
title: Protect a Route
description: Require a signed-in user with generate authentication, CurrentUser and RequireAuthentication, using sessions, JWTs or API keys.
sidebar:
  order: 40
---

Goal: require a signed-in user on a route, and give clients a way to sign in.

## 1. Generate authentication

```sh
cargo loco generate authentication
cargo loco db migrate
```

A new app with a database already has this. It is Rails 8's generator: sign-in with an email address and a password, and a password reset. It writes the `User` and `Session` models, their migration, the `sessions` and `passwords` controllers, `PasswordsMailer` (sent by `PasswordResetJob`) and request tests, and wires `app.rs` and `config/`.

| The app | Sign-in | `auth.strategies` |
|---|---|---|
| has `src/initializers/view_engine.rs`, or Inertia pages | forms at `/session/new` and `/passwords/new`, and a cookie | `[session]` |
| any other | JSON at `/api/session` and `/api/passwords`, answering a JWT | `[jwt]` |

There is no registration page. Create a user with `User::register(email, password)`, or, in an app from `loco new`, with the task. `password:-` reads the password from standard input, so it stays out of the shell's history:

```sh
cargo loco task user:create email:ann@example.com password:-
```

In a JSON app:

```sh
$ curl -X POST localhost:5150/api/session -H 'Content-Type: application/json' \
    -d '{"email":"ann@example.com","password":"securepassword"}'
{"token":"eyJ...","user":{"id":1,"email":"ann@example.com"}}

$ curl localhost:5150/api/session -H 'Authorization: Bearer eyJ...'
{"id":1,"email":"ann@example.com"}

$ curl -X DELETE localhost:5150/api/session -H 'Authorization: Bearer eyJ...'
```

The token names a row in `sessions`, so signing out revokes it. The `token` column holds the session's token as it is, not a hash of it, as `has_secure_token` does in Rails. The client gets it signed, in the cookie or the JWT, so who reads the table can sign in as those users only with the app's secret as well. As in Rails, a row nobody signs out of stays: call `Session::purge_older_than(30)` from a [scheduled task](/docs/how-to/schedule-jobs) to delete the ones started more than 30 days ago.

The reset request queues a `PasswordResetJob` for every address, known or not, and the job starts a second later, so the time the answer takes does not tell who has an account.

Sign-in and the reset mail are each limited to 10 requests in 3 minutes per IP address. The next one gets `429`.

## 2. Protect routes

The generator adds `routes.layer(RequireAuthentication)` to `src/routes.rs`. It closes every route drawn there, before or after it, except those in `allow_unauthenticated`. Loco's own health checks stay open, and in development so does the page of jobs at `/_loco/jobs`:

```rust
// src/routes.rs
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.layer(RequireAuthentication);
    routes.allow_unauthenticated(|routes| {
        routes.get("/posts/{id}", controllers::posts::show);
    });
}
```

`Hooks::authentication` in `src/app.rs` names the user model:

```rust no-syntax-check="fragment of Hooks"
fn authentication() -> loco_rs::auth::Authentication {
    loco_rs::auth::Authentication::by::<crate::models::user::User>()
}
```

So a generated `scaffold` or `controller` is closed without any code in its handlers; `--no-auth` adds their routes to `allow_unauthenticated`. To protect one group only, put the layer in its scope: `routes.scope("/admin", |admin| { admin.layer(RequireAuthentication); .. })`; `allow_unauthenticated` works inside it too.

A signed-out request never reaches the handler. A browser is redirected to `auth.session.sign_in_path` when that is set; anything else gets `401`.

### Close a prefix to everyone but some users

`RequireUser::that(..)` takes a test on the user. A user who is signed in and fails it gets `403`; a signed-out request is answered as above:

```rust
// src/routes.rs
use loco_rs::prelude::*;

use crate::{controllers, models::user::User};

pub fn draw(routes: &mut RouteSet) {
    routes.scope("/admin", |admin| {
        admin.layer(RequireUser::that(|user: &User| user.admin));
        admin.get("/reports", controllers::reports::index);
    });
}
```

`User` has no `admin` column until you add one: `cargo loco generate migration AddAdminToUsers admin:bool!`, `.default(false)` on that column in the migration, and `pub admin: bool` in `src/models/user.rs`. For a test that needs the database or the record (may *this* user edit *this* post?), check in the handler and [return a 403](/docs/how-to/handle-errors#3-return-an-arbitrary-status-errorcustomerror).

## 3. Read who is signed in

```rust
use loco_rs::prelude::*;

use crate::models::user::User;

async fn profile(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::text(&user.email)
}
```

`CurrentUser<User>` also protects the handler by itself. `MaybeCurrentUser<User>` never rejects. Both work the same with every strategy.

## Strategies

`auth.strategies` lists how a request may say who it is, tried in order. `CurrentUser` and `RequireAuthentication` read the same list.

```yaml
auth:
  strategies: [session, jwt, api_key]
```

- `session` (the default): the signed session cookie, loaded with `SessionUser::find_by_session_id`.
- `jwt`: a token at `auth.jwt.location`, loaded with `find_by_claims`, which by default takes the token's `pid` as the session id.
- `api_key`: an `Authorization: Bearer` key, loaded with `find_by_api_key`. See [the API-key guide](/docs/how-to/api-key-auth).

The names above are in `loco_rs::prelude::*` with the `auth` feature. `auth` is a default feature; with `default-features = false` add it:

```toml
loco-rs = { version = "...", default-features = false, features = ["auth", "sqlite"] }
```

## Configure the JWT secret and expiration

Add an `auth.jwt` block to `config/development.yaml` (and every other environment file):

```yaml
auth:
  jwt:
    secret: "<%= get_env(name='JWT_SECRET') %>" # required, must be valid base64
    expiration: 604800 # required, seconds (7 days)
```

Production does not start with a secret that is shorter than 32 characters, a common placeholder such as `changeme` (also in base64), or the one in `development.yaml` or `test.yaml`. It needs [`auth.session.secret`](/docs/reference/configuration#authsession-and-authoauth) as well.

Two facts that will save you a confusing error message:

- **The secret must be valid base64.** The signing key is the decoded secret (standard base64, with its padding). With any other string no token can be signed, so production does not start; in development and test the error comes with the first token. Generate one with `openssl rand -hex 64` (hex digits are valid base64) and inject it via `get_env` as above rather than hardcoding it.
- **The default signing algorithm is HS512**, not HS256. It isn't a YAML key. `JWT::algorithm(..)` changes it for a signer you construct in Rust. The `jwt` strategy accepts HS512 only.

For the full `auth.jwt` key reference, including `location`, see the [configuration reference](/docs/reference/configuration#auth). Token location (`Bearer` / `Query` / `Cookie`) is covered in its own guide: [Configure where Loco looks for the JWT](/docs/how-to/jwt-locations).

## Generate a token

Use `loco_rs::auth::jwt::JWT` (the signer) to mint a token, as the generated `sessions` controller does, using the secret and expiration already loaded on `AppContext`:

```rust no-syntax-check="handler body fragment"
// `session` is the row `Session::start(..)` just created
let jwt = ctx.config.get_jwt_config()?;
let token = loco_rs::auth::jwt::JWT::new(&jwt.secret)
    .generate_token(jwt.expiration, session.token, serde_json::Map::new())
    .map_err(Error::msg)?;
```

`generate_token` takes the expiration (seconds), the `pid` that becomes `claims.pid`, and an optional `serde_json::Map` of custom claims that get flattened alongside `pid` in the token. It returns a `JWTResult` (errors are `auth::jwt::JWTError`), not Loco's `Result`, so map the error as shown.

## Tokens another service signs

`find_by_claims` decides which user a token stands for. The default takes `claims.pid` as a session id, which is what makes sign-out count. Override it when somebody else issues the tokens, for example to find the user by an email claim:

```rust no-syntax-check="one method of `impl SessionUser for User`"
async fn find_by_claims(
    _ctx: &AppContext,
    claims: &loco_rs::auth::jwt::UserClaims,
) -> Result<Option<Self>> {
    let Some(email) = claims.claims.get("email").and_then(|email| email.as_str()) else {
        return Ok(None);
    };
    Ok(Self::find_by(Self::email.eq(email)).await?)
}
```

The other service must sign with the bytes of `auth.jwt.secret` decoded from base64, and with HS512. The token needs a `pid` claim that is a string and an `exp` claim, and must have no `aud` claim. Any other token gets `401`.

Such a token is accepted until its `exp`: there is no session to end. The service that signs it sets that time, not `auth.jwt.expiration`, so have it set a short one.

## Verify it works

```sh
curl --location '127.0.0.1:5150/api/some/protected/route' \
     --header 'Authorization: Bearer <TOKEN>'
```

A missing, malformed, or expired token returns `401 Unauthorized`. So does a valid token whose session was signed out. Otherwise `CurrentUser` holds the user.

## Related

- [Configure where Loco looks for the JWT](/docs/how-to/jwt-locations) — Bearer / Query / Cookie, single or multiple.
- [Protect a route with an API key](/docs/how-to/api-key-auth)
- [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in)
- [Hash and verify passwords](/docs/how-to/hash-passwords) — `#[has_secure_password]`.
- [Rate limit a route](/docs/how-to/add-controller#8-rate-limit-a-route)
- [Configuration reference](/docs/reference/configuration#auth) — every `auth` key.
- [Feature flags reference](/docs/reference/feature-flags) — `auth` and database feature defaults and interactions.

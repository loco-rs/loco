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
| has `src/initializers/view_engine.rs` | HTML forms at `/session/new` and `/passwords/new`, and a cookie | `[session]` |
| any other | JSON at `/api/session` and `/api/passwords`, answering a JWT | `[jwt]` |

There is no registration page. Create a user with `User::register(email, password)`, or, in an app from `loco new`, with the task:

```sh
cargo loco task user:create email:ann@example.com password:securepassword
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

The token names a row in `sessions`, so signing out revokes it. As in Rails, a row nobody signs out of stays: call `Session::purge_older_than(30)` from a [scheduled task](/docs/how-to/schedule-jobs) to delete the ones started more than 30 days ago.

The reset request queues a `PasswordResetJob` for every address, known or not, and the job starts a second later, so the time the answer takes does not tell who has an account.

 Sign-in and the reset mail are limited to 10 requests in 3 minutes per address.

## 2. Protect routes

The generator adds `routes.layer(RequireAuthentication)` to `src/routes.rs`. It closes every route drawn there, before or after it, except those in `allow_unauthenticated`. Loco's own health checks stay open:

```rust
// src/routes.rs
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.layer(RequireAuthentication);
    routes.resources(resources!(controllers::posts));
    routes.allow_unauthenticated(|routes| {
        routes.get("/about", controllers::pages::about);
    });
}
```

`Hooks::authentication` in `src/app.rs` names the user model:

```rust no-syntax-check="fragment of Hooks"
fn authentication() -> loco_rs::auth::Authentication {
    loco_rs::auth::Authentication::by::<crate::models::user::User>()
}
```

So a generated `scaffold` or `controller` is closed without any code in its handlers; `scaffold --no-auth` adds its routes to `allow_unauthenticated`. To protect one group only, put the layer in its scope: `routes.scope("/admin", |admin| { admin.layer(RequireAuthentication); .. })`; `allow_unauthenticated` works inside it too.

A signed-out request never reaches the handler. A browser is redirected to `auth.session.sign_in_path` when that is set; anything else gets `401`.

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

## The `auth::JWT` extractors

`auth::JWT` (claims only) and `auth::JWTWithUser<T>` (claims and the loaded user) check a token without the strategies above, for apps with their own users or none. In such an app scaffolded controllers use `auth::JWT`.

`auth::JWT` checks the signature and expiry only. It does not look at `sessions`, so a signed-out token still passes it. Where sign-out must count, use `CurrentUser<User>` or `RequireAuthentication`.

Both live in `loco_rs::controller::extractor::auth`, re-exported by `loco_rs::prelude::*` with the `auth` feature. `auth` is a default feature; with `default-features = false` add it:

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

Production does not start with a secret that is shorter than 32 characters, a placeholder, or the one in `development.yaml` or `test.yaml`. It needs [`auth.session.secret`](/docs/reference/configuration#authsession-and-authoauth) as well.

Two facts that will save you a confusing error message:

- **The secret must be valid base64.** Loco encodes/decodes tokens with `EncodingKey::from_base64_secret` / `DecodingKey::from_base64_secret`. With any other string no token can be signed, so production does not start; in development and test the error comes with the first token. Generate one with `openssl rand -hex 64` (hex digits are valid base64) and inject it via `get_env` as above rather than hardcoding it.
- **The default signing algorithm is HS512**, not HS256. It's set in code (`Algorithm::HS512`) and isn't a YAML key — override it only from Rust, via `JWT::algorithm(..)` when constructing the signer.

For the full `auth.jwt` key reference, including `location`, see the [configuration reference](/docs/reference/configuration#auth). Token location (`Bearer` / `Query` / `Cookie`) is covered in its own guide: [Configure where Loco looks for the JWT](/docs/how-to/jwt-locations).

## Generate a token

Use `loco_rs::auth::jwt::JWT` (the signer/validator — not to be confused with the extractor of the same name below) to mint a token, as the generated `sessions` controller does, using the secret and expiration already loaded on `AppContext`:

```rust no-syntax-check="handler body fragment"
// `session` is the row `Session::start(..)` just created
let jwt = ctx.config.get_jwt_config()?;
let token = loco_rs::auth::jwt::JWT::new(&jwt.secret)
    .generate_token(jwt.expiration, session.token, serde_json::Map::new())?;
```

`generate_token` takes the expiration (seconds), the `pid` that becomes `claims.pid`, and an optional `serde_json::Map` of custom claims that get flattened alongside `pid` in the token. It returns a `JWTResult` (errors are `auth::jwt::JWTError`), not Loco's `Result`, so map the error explicitly as shown.

## Claims only

Add `auth::JWT` as a handler parameter. Axum runs it as an extractor before your handler body executes; if the token is missing, unparsable, in the wrong location, or expired, the request never reaches your code — Loco returns `401 Unauthorized` for you.

```rust
use loco_rs::prelude::*;
use loco_rs::controller::extractor::auth;

async fn current(
    auth: auth::JWT,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    format::json(serde_json::json!({ "pid": auth.claims.pid }))
}
```

`auth.claims` is `UserClaims { pid, claims, .. }` — use `auth.claims.pid` for the subject, and `auth.claims.claims` for any custom claims you flattened in at generation time. This extractor needs no database, so it works even in DB-less apps.

## Claims and a loaded user

When the handler needs the actual user row (not just the `pid`), use `auth::JWTWithUser<T>` where `T` is your user model. This requires a database feature (`sqlite` or `postgres`) and requires `T` to implement `Authenticable`, which the generated `User` does not.

```rust
use loco_rs::prelude::*;
use loco_rs::controller::extractor::auth;

use crate::models::user::User;

async fn current(
    auth: auth::JWTWithUser<User>,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    format::text(&auth.user.email)
}
```

Internally, `JWTWithUser` validates the token exactly like `auth::JWT`, then calls `T::find_by_claims_key(&claims.pid, &ctx.db)` to load the user. A database miss becomes `401 Unauthorized`; a database error becomes `500 Internal Server Error`.

## The `Authenticable` contract

Both `JWTWithUser<T>` and `ApiToken<T>` (see the [API-key guide](/docs/how-to/api-key-auth)) require your user model to implement `loco_rs::model::Authenticable`:

```rust
#[async_trait]
pub trait Authenticable: Clone {
    async fn find_by_api_key(api_key: &str, db: &Db) -> ModelResult<Self>;
    async fn find_by_claims_key(claims_key: &str, db: &Db) -> ModelResult<Self>;
}
```

A typical implementation looks the row up and turns a miss into NotFound with `.required()`; `?` maps that to `ModelError::EntityNotFound`. The trait is `#[async_trait]`, so your `impl` needs the same attribute (`async_trait` is re-exported from `loco_rs::prelude`):

```rust
use crate::models::{session::Session, user::User};

#[async_trait]
impl Authenticable for User {
    async fn find_by_api_key(api_key: &str, db: &Db) -> ModelResult<Self> {
        Ok(Self::find_by(Self::api_key.eq(api_key))
            .on(db)
            .await
            .required()?)
    }

    async fn find_by_claims_key(claims_key: &str, db: &Db) -> ModelResult<Self> {
        let owner = Self::query().joins(Self::sessions).filter(Session::token.eq(claims_key));
        Ok(owner.first().on(db).await.required()?)
    }
}
```

(`api_key` is a column you add; see the [API-key guide](/docs/how-to/api-key-auth).)

## Verify it works

```sh
curl --location '127.0.0.1:5150/api/some/protected/route' \
     --header 'Authorization: Bearer <TOKEN>'
```

A missing, malformed, or expired token returns `401 Unauthorized`. A valid token reaches your handler with `auth.claims` (and, for `JWTWithUser`, `auth.user`) populated.

## Related

- [Configure where Loco looks for the JWT](/docs/how-to/jwt-locations) — Bearer / Query / Cookie, single or multiple.
- [Protect a route with an API key](/docs/how-to/api-key-auth)
- [Sign in with GitHub, Google or OAuth2](/docs/how-to/oauth-sign-in)
- [Hash and verify passwords](/docs/how-to/hash-passwords) — `#[has_secure_password]`.
- [Rate limit a route](/docs/how-to/add-controller#8-rate-limit-a-route)
- [Configuration reference](/docs/reference/configuration#auth) — every `auth` key.
- [Feature flags reference](/docs/reference/feature-flags) — `auth` and database feature defaults and interactions.

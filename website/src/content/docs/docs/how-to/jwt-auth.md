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

A new app with a database already has this. It is Rails 8's generator: sign-in with an email address and a password, and a password reset. It writes the `User` and `Session` models, their migration, the `sessions` and `passwords` controllers, `PasswordsMailer` and request tests, and wires `app.rs` and `config/`.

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

The token names a row in `sessions`, so signing out revokes it. Sign-in and the reset mail are limited to 10 requests in 3 minutes per address.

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

So a generated `scaffold` or `controller` is closed without any code in its handlers; `--no-auth` adds their routes to `allow_unauthenticated`. To protect one group only, put the layer in its scope: `routes.scope("/admin", |admin| { admin.layer(RequireAuthentication); .. })`; `allow_unauthenticated` works inside it too.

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

Two facts that will save you a confusing error message:

- **The secret must be valid base64.** Loco encodes/decodes tokens with `EncodingKey::from_base64_secret` / `DecodingKey::from_base64_secret`. A plain, non-base64 string doesn't fail at config-load time — it fails later, when a token is generated or validated, with an error that doesn't obviously point at the config. Generate a base64 secret, e.g. `openssl rand -base64 64`, and inject it via `get_env` as above rather than hardcoding it.
- **The default signing algorithm is HS512**, not HS256. It's set in code (`Algorithm::HS512`) and isn't a YAML key — override it only from Rust, via `JWT::algorithm(..)` when constructing the signer.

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

Such a token is accepted until it expires: there is no session to end. Keep `auth.jwt.expiration` short.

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

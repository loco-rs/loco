---
title: Protect a Route with an API Key
description: "Authenticate requests with a per-user API key: the api_key strategy and SessionUser::find_by_api_key, or the ApiToken<T> extractor."
sidebar:
  order: 41
---

Goal: authenticate a request with a long-lived, per-user API key instead of signing in — useful for machine-to-machine or CLI clients.

This page builds on the [generated authentication](/docs/how-to/jwt-auth), which a new app with a database already has.

## 1. Add the column

```sh
cargo loco generate migration AddApiKeyToUsers api_key:string
cargo loco db migrate
```

Then add the field to `User` in `src/models/user.rs`:

```rust no-syntax-check="one field of the model"
pub api_key: Option<String>,
```

Give a user a key with `loco_rs::hash::random_string`:

```rust no-syntax-check="fragment of a task or handler"
let user = user
    .change()
    .set(User::api_key, Some(loco_rs::hash::random_string(40)))
    .update()
    .await?;
```

## 2. Find the user of a key

Add `find_by_api_key` to the generated `impl SessionUser for User`:

```rust no-syntax-check="one method of the impl"
async fn find_by_api_key(_ctx: &AppContext, key: &str) -> Result<Option<Self>> {
    Ok(Self::find_by(Self::api_key.eq(key)).await?)
}
```

## 3. Allow the strategy

Add `api_key` to `auth.strategies` in every `config/*.yaml`, beside what is there:

```yaml
auth:
  strategies: [jwt, api_key]
```

`CurrentUser<User>` and `RequireAuthentication` now accept a key, with no change to any handler:

```sh
curl --location '127.0.0.1:5150/api/session' \
     --header 'Authorization: Bearer <API_KEY>'
```

An unknown key is `401`.

## The `ApiToken<T>` extractor

`auth::ApiToken<T>` takes only an API key, whatever `auth.strategies` says, for a route that must not accept a session or a JWT. It needs a database feature (`sqlite` or `postgres`) and `T: Authenticable`, in particular `find_by_api_key` (see [the `Authenticable` contract](/docs/how-to/jwt-auth#the-authenticable-contract)), and no `auth.jwt` configuration.

```rust
use loco_rs::prelude::*;
use loco_rs::controller::extractor::auth;

use crate::models::user::User;

pub async fn current_by_api_key(
    auth: auth::ApiToken<User>,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    format::text(&auth.user.email)
}
```

Draw its route in `src/routes.rs`:

```rust
pub fn draw(routes: &mut RouteSet) {
    routes.get("/api/user/current-api", controllers::user::current_by_api_key);
}
```

**The key is always read from the `Authorization: Bearer <key>` header**, independent of `auth.jwt.location`, which applies to JWTs only. An unknown key is `401`; a database error is `500` and is logged.

## Related

- [Protect a route](/docs/how-to/jwt-auth) — sign-in, strategies and the `Authenticable` contract.
- [Hash and verify passwords](/docs/how-to/hash-passwords) — generate random key values.
- [Feature flags reference](/docs/reference/feature-flags) — the `auth` and database features and what they gate.

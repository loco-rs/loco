---
title: Protect Routes with HTTP Basic Auth
description: "Put one username and password in front of an admin page, staging site or internal endpoint with the BasicAuth layer."
sidebar:
  order: 46
---

Goal: protect a few routes with a single shared username and password — an admin page, a staging site, an internal endpoint — without a users table, tokens or custom middleware.

Loco provides `auth::basic::BasicAuth`, a Tower layer for [`Routes::layer`](/docs/how-to/add-controller#7-apply-a-tower-layer-to-just-one-controller-or-route) that implements HTTP Basic authentication ([RFC 7617](https://www.rfc-editor.org/rfc/rfc7617)).

## Prerequisites

- The `auth` feature (on by default).
- **HTTPS.** Basic credentials are base64-encoded, not encrypted, and are sent with every request. Never serve these routes over plain HTTP outside local development.

## 1. Put the password in config

Keep the secret out of source code: reference an environment variable from `settings` in `config/<env>.yaml`.

```yaml
# config/production.yaml
settings:
  admin_password: <%= get_env(name="ADMIN_PASSWORD") %>
```

## 2. Add the layer

```rust
// src/controllers/admin.rs
use loco_rs::{auth::basic::BasicAuth, prelude::*};

async fn dashboard() -> Result<Response> {
    format::text("admin dashboard")
}

pub fn routes(password: &str) -> Routes {
    Routes::new()
        .prefix("admin")
        .add("/", get(dashboard))
        .layer(BasicAuth::new("admin", password))
}
```

Pass the password in from `Hooks::routes`, which receives the app context:

```rust
// src/app.rs
fn routes(ctx: &AppContext) -> AppRoutes {
    let password = ctx
        .config
        .settings
        .as_ref()
        .and_then(|settings| settings["admin_password"].as_str())
        .expect("settings.admin_password is not set");

    AppRoutes::with_default_routes().add_route(controllers::admin::routes(password))
}
```

`BasicAuth::new` panics if the username contains `:`, which Basic credentials cannot carry. The password may contain anything.

## 3. Order matters

`.layer(...)` wraps only the routes added **before** it. Routes added afterwards stay open:

```rust
Routes::new()
    .prefix("admin")
    .add("/", get(dashboard))        // protected
    .layer(BasicAuth::new("admin", password))
    .add("/health", get(health))     // NOT protected
```

## 4. Change the realm (optional)

The realm is the label browsers show in their sign-in prompt. It defaults to `Restricted`:

```rust
BasicAuth::new("admin", password).realm("Staging")
```

`realm` panics if the value contains `"`, `\` or a character not allowed in a header.

## What clients see

| Request | Response |
|---|---|
| No `Authorization` header, a scheme other than `Basic`, bad base64, no `:` | `401 Unauthorized` |
| Wrong username or password | `401 Unauthorized` |
| Correct credentials | the handler's response |

Every `401` carries `WWW-Authenticate: Basic realm="Restricted"` (or your realm), so browsers show a sign-in prompt, and the same JSON body as Loco's other auth failures. The `Basic` scheme is matched case-insensitively.

Credentials are compared as SHA-256 digests in constant time, so response timing reveals neither the password nor its length.

## Verify

```sh
curl -i http://localhost:5150/admin                          # 401 + WWW-Authenticate
curl -i -u admin:"$ADMIN_PASSWORD" http://localhost:5150/admin  # 200
```

## Limits

One username and password per layer. For per-user accounts use [JWT auth](/docs/how-to/jwt-auth) or [API keys](/docs/how-to/api-key-auth).

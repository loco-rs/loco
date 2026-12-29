---
title: Add middleware
description: Enable a built-in middleware through YAML config, and write a custom MiddlewareLayer when the built-ins don't cover what you need.
sidebar:
  order: 15
---

**Goal:** turn on one of Loco's built-in middlewares, or write your own when none of them fit, and confirm it's actually running.

This assumes a working app. For the full config-key/knob table for every built-in middleware, see the [Middleware catalog reference](/docs/reference/middleware).

## 1. Enable a built-in middleware via config

Every middleware lives under `server.middlewares.<key>` in your environment YAML (`config/development.yaml`, `config/production.yaml`, ...). Some are disabled by default. `catch_panic`, `etag`, `logger`, `request_id`, and `fallback` outside `Production`, are enabled as long as you do not write their key. `secure_headers` and `method_override` are enabled unless you set `enable: false`, and `limit_payload` always applies.

Enable `remote_ip` (useful behind a proxy/load balancer) and `compression`:

```yaml
server:
  middlewares:
    remote_ip:
      enable: true
    compression:
      enable: true
```

> **Watch out:** for `catch_panic`, `etag`, `logger`, `request_id` and `fallback`, writing the key at all — even as `{}` — replaces the framework's own default with the struct's own `#[serde(default)]`, which resolves `enable` to `false` unless you set `enable: true` explicitly. Don't add one of these keys to config unless you also intend to set `enable`. Writing `secure_headers` leaves it on but changes the default preset from `rails` to `github`; set `preset: rails` to keep the headers you had.

## 2. Verify it's registered

```sh
cargo loco middleware --config
```

```
 1. powered_by             {"ident":"loco.rs"}
 2. method_override        {"enable":true}
 3. secure_headers         {"enable":true,"preset":"rails","overrides":null}
 4. fallback               {"enable":true,"code":404,"file":null,"not_found":null}
 5. error_pages            {"pages":true}
 6. request_id             {"enable":true}
 7. logger                 {"config":{"enable":true},"environment":"development"}
 8. compression            {"enable":true}
 9. remote_ip              {"enable":true,"source":"RightmostXForwardedFor"}
10. etag                   {"enable":true}
11. catch_panic            {"enable":true}
12. limit_payload          {"body_limit":"2000000"}
    host_authorization     (disabled)
    respond_to             (disabled)
    forgery_protection     (disabled)
    content_security_policy (disabled)
    spa                    (disabled)
    static                 (disabled)
    timeout_request        (disabled)
    cors                   (disabled)
    flash                  (disabled)
    auth_session           (disabled)
```

This is an app without `auth.session`; with it, `forgery_protection` and `flash` are on too. The enabled ones come first, in the order a request meets them. `cargo loco middleware` (without `--config`) leaves out the configuration.

## 3. Common examples

Two are set on `server` itself, not under `middlewares`: the allowed hosts (on in production for the host in `server.host`, and in development for local names and addresses) and the Content Security Policy:

```yaml
server:
  hosts: [example.com, .example.org]
  csp:
    default_src: [self, https]
    script_src: [self, https]
```

See [`host_authorization` and `content_security_policy`](/docs/reference/middleware#host_authorization).

Set a request body size limit:

```yaml
server:
  middlewares:
    limit_payload:
      body_limit: 5mb   # or "disable" to remove the limit entirely
```

Turn on CORS (disabled by default; it needs `allow_origins`, and `["*"]` allows any site — note the field is `expose_headers`, **plural**):

```yaml
server:
  middlewares:
    cors:
      enable: true
      allow_origins:
        - https://example.com
      allow_headers:
        - Content-Type
      allow_methods:
        - GET
        - POST
      expose_headers:
        - X-Custom-Header
      max_age: 3600
```

Serve static assets or an SPA — see [Serve static & SPA assets](/docs/how-to/serve-assets) for the full walkthrough:

```yaml
server:
  middlewares:
    static:
      enable: true
      folder:
        uri: "/static"
        path: "assets/static"
```

Then use the extractor for a middleware that exposes one, e.g. `RemoteIP`:

```rust
use loco_rs::prelude::*;

use crate::{models::post::Post, views::posts::PostView};

#[debug_handler]
pub async fn list(ip: RemoteIP) -> Result<Response> {
    tracing::info!(%ip, "handling request");
    let posts = Post::query().all().await?;
    format::json(posts.into_iter().map(|post| PostView::new(&post)).collect::<Vec<_>>())
}
```

## 4. Apply a middleware to a single route instead of globally

Config-driven middleware always applies to every route in the app. To scope a `tower::Layer` to one controller or route, call `layer(..)` on the route, or in a `scope` — see [Add a controller § 6](/docs/how-to/add-controller#6-apply-a-towerlayer-to-some-routes).

## 5. Write a custom middleware

Implement the `MiddlewareLayer` trait:

```rust
use axum::Router as AXRouter;
use loco_rs::prelude::*;

pub trait MiddlewareLayer {
    fn name(&self) -> &'static str;
    fn is_enabled(&self) -> bool { true } // default
    fn config(&self) -> serde_json::Result<serde_json::Value>;
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>>;
}
```

A minimal example that stamps the responses of the app's routes with a custom header. `enable` turns it on and off, as in the built-ins:

```rust
// src/middlewares/hello.rs
use axum::{http::HeaderValue, response::Response, Router as AXRouter};
use loco_rs::{app::AppContext, controller::middleware::MiddlewareLayer, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HelloHeader {
    #[serde(default)]
    pub enable: bool,
}

impl MiddlewareLayer for HelloHeader {
    fn name(&self) -> &'static str {
        "hello_header"
    }

    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        Ok(app.layer(axum::middleware::map_response(add_header)))
    }
}

async fn add_header(mut res: Response) -> Response {
    res.headers_mut()
        .insert("X-Hello", HeaderValue::from_static("loco"));
    res
}
```

Add it to the stack in the `middleware` hook of `src/app.rs`:

```rust
use loco_rs::controller::middleware::MiddlewareStack;

use crate::middlewares::hello::HelloHeader;

// in `impl Hooks for App`
fn middleware(stack: &mut MiddlewareStack) {
    stack.push(HelloHeader { enable: true });
}
```

The stack is ordered outermost first: the first layer sees a request first. `push` adds at the inner end, next to the routes, and `unshift` at the outer end. A pushed layer does not see what a layer outside it answers, such as the page of `fallback` for a path no route takes. To place a layer next to a built-in one, name that one by type: `stack.insert_after::<RequestId>(..)`, `insert_before`, `swap` and `remove`. See the [Middleware catalog](/docs/reference/middleware#editing-the-stack-hooksmiddleware).

## Verify

```sh
cargo loco middleware --config   # confirm your custom entry and its config appear
curl -i localhost:5150/          # confirm the custom header/behavior shows up
```

## Next

- [Middleware catalog reference](/docs/reference/middleware) — every built-in middleware's config key and knobs
- [Serve static & SPA assets](/docs/how-to/serve-assets)
- [Handle errors](/docs/how-to/handle-errors)

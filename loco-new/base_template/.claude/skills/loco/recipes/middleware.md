# Recipe: middleware

Rails puts cross-cutting behaviour in `ApplicationController` via
`before_action`. Rust has no class inheritance, so Loco splits that in two:

- **Per-request infrastructure** (CORS, compression, timeouts, limits, logging)
  is **middleware**, configured in `config/<env>.yaml` — not code.
- **Route requirements** ("must be logged in") are `RequireAuthentication`
  and **extractors** in the handler signature. See `auth.md`.

Loco ships its built-in middlewares as `MiddlewareLayer`s, most configured
under `server.middlewares.<key>`.

## Two traps that account for most middleware bugs

### 1. The stack is ordered outermost first

`cargo loco middleware` prints the stack as a request meets it: the first layer
(`powered_by`) sees the request first and the response last, and the last one
(`limit_payload`) sits next to the routes. Edit it by type in `src/app.rs`:

```rust
fn middleware(stack: &mut MiddlewareStack) {
    stack.remove::<PoweredBy>();
    // one of your own, `Tenant`, that sees requests after RequestId:
    // stack.insert_after::<RequestId>(Tenant);
}
```

`push` adds next to the routes, `unshift` at the outside, `swap` replaces. A
type that is not in the stack fails boot. For some routes only, call
`layer(..)` on the route or in a `scope`.

### 2. Writing the key at all flips the default

Every middleware is `Option<T>`. When the key is **absent**, the framework's own
default applies — and `catch_panic`, `etag`, `logger`, `request_id`, and (outside
production) `fallback` default to **enabled**.

The moment you write the key of one of these — even as an empty mapping `etag: {}` — the
struct's `#[serde(default)]` takes over, and that resolves `enable` to `false`.

```yaml
# Silently DISABLES etag:
etag: {}

# Correct:
etag:
  enable: true
```

**Do not write a middleware's key unless you also set `enable` explicitly.**

## Configuring

```yaml
server:
  middlewares:
    limit_payload:             # always on
      body_limit: 5mb          # or "disable"
    cors:
      enable: true
      allow_origins: ["https://example.com"]
      allow_headers: ["*"]
      allow_methods: ["GET", "POST"]
      allow_credentials: false
      max_age: 3600
    timeout_request:
      enable: true
      timeout: 5000            # milliseconds
    compression:
      enable: true
    secure_headers:
      enable: true
      preset: github           # rails (without this block) | github | owasp | empty
    # HSTS is `overrides: { Strict-Transport-Security: .. }`, written by `loco new`
    # in production.yaml. Your own headers go there too; a name that looks like a
    # known header but is not (`Strict-Transport-Policy`) does not load. A CSP is `server.csp`, off until you write it.
    static:
      enable: true
      must_exist: true
      folder:
        uri: "/static"
        path: "assets/static"
      fallback: "assets/static/404.html"
    spa:                       # a frontend build, next to `static`
      enable: true
      uri: "/app"              # "/" = whatever no route matched
      path: "frontend/dist"    # index.html for client routes, 404 for missing files
    remote_ip:
      enable: true
      source: RightmostXForwardedFor
```

## Forms and CSRF: `forgery_protection`

Rails' `protect_from_forgery`. On by default when `auth.session` is configured;
`enable: false` turns it off, with a warning at each production start. It refuses a cross-site `POST`/`PUT`/`PATCH`/`DELETE` with `403`. Do not
hand-write a CSRF layer or add a crate for it.

```yaml
forgery_protection:
  enable: true
  mode: header             # header (default) | token
  exempt: ["/api/webhooks/"]   # path prefixes never checked
  trusted_origins: []      # e.g. "https://admin.example.com"
```

- `header` mode checks `Sec-Fetch-Site`, then `Origin` against `Host`. Forms
  need no changes. A request with neither header (curl, server-to-server) passes.
- `token` mode is Rails' authenticity token. It needs the `auth` feature.
  Templates call `{{ csrf_field() }}` inside each `<form>`, or put
  `{{ csrf_meta_tags() }}` in the layout and send `X-CSRF-Token` from JS.
  `{{ csrf_token() }}` is the bare value. Handlers take the `CsrfToken`
  extractor (prelude) and call `.masked()`. In production, boot fails unless
  `auth.session.secret` is set. Token mode runs the `header` check too.
- Form bodies are read up to the app-wide `limit_payload`, before any per-route
  limit. A bigger upload sends the token in `X-CSRF-Token` or is `exempt`.
- A webhook or bearer-token API that gets `403 cross_site_request` belongs in
  `exempt`, not behind `enable: false`.

The full catalog — every key, its type, and its real default — is in the docs
under **Reference → Middleware catalog**. An unknown key stops the app
with an error that names it and the closest valid one. `cors` needs
`allow_origins`; `["*"]` allows any site.

## Set on `server`, not under `middlewares`

```yaml
server:
  hosts: [example.com, .example.org]   # other hosts get 403
  csp:
    default_src: [self, https]
    script_src: [self, https]
    object_src: [none]
```

- `server.hosts` is Rails' `config.hosts`. In production it is on without the
  key, for the host in `server.host`; in development, for that one, `localhost`,
  `.localhost`, `.test` and IP addresses. A list replaces both; `hosts: ["*"]`
  turns it off. Production does not start with an empty list. The health checks (`/up`, `/_ping`,
  `/_health`, `/_readiness`) always answer.
- `server.csp` sends `Content-Security-Policy` with a nonce per request.
  Templates use `<script nonce="{{ csp_nonce() }}">` (or `csp_meta_tag()`);
  handlers take `CspNonce` from
  `loco_rs::controller::middleware::content_security_policy`.
- HTML forms reach `PATCH`, `PUT` and `DELETE` routes with a hidden
  `_method` field. On by default (`method_override`).

- `server.timeouts` limits how long the server waits for a client;
  `timeout_request` limits how long the app may take (`config.md`).

For request limits see "Rate limit" in `auth.md`: it is a route method, not
config.

## Scoping a layer to one route group

A scope or namespace in `src/routes.rs` takes a tower layer, which applies to
its routes only, including those drawn above the `layer` line:

```rust
pub fn draw(routes: &mut RouteSet) {
    routes.scope("/api/admin", |admin| {
        admin.layer(axum::extract::DefaultBodyLimit::max(1024 * 1024));
        admin.get("/posts/{id}", crate::controllers::posts::show);
    });
}
```

## Writing your own

Implement `loco_rs::controller::middleware::MiddlewareLayer`:

```rust
use axum::Router;

pub trait MiddlewareLayer {
    fn name(&self) -> &'static str;
    fn is_enabled(&self) -> bool { true }
    fn config(&self) -> serde_json::Result<serde_json::Value>;
    fn apply(&self, app: Router<AppContext>) -> Result<Router<AppContext>>;
}
```

Before you do: check the catalog. Nine times out of ten the behaviour you want
is a built-in you have not found yet, and a custom layer that duplicates one is
a P1 violation.

## Verifying

```sh
cargo loco middleware  # the stack, outermost first, and what is disabled
cargo loco routes      # shows registered routes
cargo loco doctor      # config sanity
```

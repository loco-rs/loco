---
title: Middleware catalog
description: "Every built-in middleware: config key, struct, default state, and knobs."
sidebar:
  order: 5
---

Loco's built-in middlewares all implement the `MiddlewareLayer`
trait. Most are configured under
`server.middlewares.<key>` in your environment YAML,
and each is optional (`Option<T>`) — omit the key entirely to get the framework's
own default; supply the key (even as `{}`) to take over its `serde` defaults
instead (see the callout below). `host_authorization` and `content_security_policy`
are set on `server` (`server.hosts`, `server.csp`).

## The `MiddlewareLayer` trait

```rust
use axum::Router as AXRouter;

pub trait MiddlewareLayer {
    fn name(&self) -> &'static str;
    fn is_enabled(&self) -> bool { true } // default
    fn config(&self) -> serde_json::Result<serde_json::Value>;
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>>;
}
```

> **Config-key-present flips the default.** For `catch_panic`, `etag`,
> `logger`, `request_id` and — outside Production — `fallback`, "enabled by
> default" comes from `default_stack`'s own fallback value, used only when the key is
> **absent** from config (`Option` is `None`). If you write the key at all —
> even as an empty mapping (`etag: {}`) — the struct's own `#[serde(default)]`
> takes over, which resolves `enable` to `false` unless you set
> `enable: true` explicitly. In short: don't write a middleware's key in
> config unless you intend to also set `enable`. (`secure_headers`,
> `forgery_protection` and `method_override` stay on when their block does not
> say `enable: false`.)

## Stack order: outermost first

The stack reads in the order a request meets it: the first layer is the
outermost, sees the request first and the response last. `cargo loco middleware`
prints it that way, and [`Hooks::middleware`](#editing-the-stack-hooksmiddleware)
edits it that way.

The sections below number the built-in middlewares from the inside out:
`limit_payload` sits next to the routes, `powered_by` is the outermost.

## Paths under a nested router

A middleware sees the request path as the router it wraps sees it. The
`server.middlewares` stack wraps the whole app, so it sees the full path. A
middleware applied to a router that is then mounted with axum's
`Router::nest("/admin", ..)` (in `Hooks::after_routes`, say) sees the path
with `/admin` already removed. Every path a middleware matches on, such as
`respond_to.prefix` and `.json`, and any list of exempt path prefixes, is
then matched **without** the nest prefix: write `/webhooks/`, not
`/admin/webhooks/`. The full path is still in the request's `OriginalUri`
extension.

## Full middleware set

Listed from the innermost to the outermost.

### 1. `limit_payload`

- **Config key:** `limit_payload` · **Struct:** `limit_payload::LimitPayload`
- **Default:** effectively always enabled — `is_enabled()` is hard-coded `true`; there is no `enable` field. To turn it off, set `body_limit: disable`; production then logs a warning at start.
- **Purpose:** caps the request body size via Axum's `DefaultBodyLimit`.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `body_limit` | `DefaultBodyLimitKind` (`"<size>"` e.g. `"5mb"` or `"1.5 GiB"`, case-insensitive, `KB` = 1000 and `KiB` = 1024 bytes, a bare number is bytes; or `"disable"`) | `2mb` (2,000,000 bytes) |

The answer to a body over the limit, `413`, is sent at once. The server then reads and throws away what the client still sends, for at most 30 seconds, or 5 without any data. If it closed the connection at once, the client's data would meet a closed connection, and a client that sends all of its body before it reads would get "connection reset" instead of the `413`.

### 2. `cors`

- **Config key:** `cors` · **Struct:** `cors::Cors`
- **Default:** **disabled**.
- **Purpose:** Cross-Origin Resource Sharing headers.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `allow_origins` | `Vec<String>` | none: required when enabled. `["*"]` allows any site |
| `allow_headers` | `Vec<String>` | `["*"]` |
| `allow_methods` | `Vec<String>` | `["*"]` |
| `expose_headers` | `Vec<String>` | `[]` (empty) |
| `allow_credentials` | `bool` | `false` |
| `max_age` | `Option<u64>` (seconds) | `None` |
| `vary` | `Vec<String>` | `["origin", "access-control-request-method", "access-control-request-headers"]` |

> With `allow_credentials: true`, `*` in any of the lists is an error: name the
> origins, headers and methods.

### 3. `catch_panic`

- **Config key:** `catch_panic` · **Struct:** `catch_panic::CatchPanic { enable }`
- **Default:** **enabled**.
- **Purpose:** catches panics in request handlers, logs them, and returns `500 Internal Server Error` instead of dropping the connection.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 4. `etag`

- **Config key:** `etag` · **Struct:** `etag::Etag { enable }`
- **Default:** **enabled**.
- **Purpose:** compares `If-None-Match` against the response `ETag` and returns `304 Not Modified` on a match.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 5. `remote_ip`

- **Config key:** `remote_ip` · **Struct:** `remote_ip::RemoteIpMiddleware { enable, source }` (`remote_ip.rs`)
- **Default:** **disabled**.
- **Purpose:** resolves the client IP from a single, trusted source (a proxy header, or the raw socket address). Implemented as a thin wrapper over the [`axum-client-ip`](https://docs.rs/axum-client-ip) crate.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `source` | `axum_client_ip::ClientIpSource` | `RightmostXForwardedFor` |

`source` selects exactly one trusted source — there is no proxy-chain walking and no CIDR trust list. Valid values (serialized as the bare variant name, e.g. `source: XRealIp`): `RightmostXForwardedFor` (last value of the last `X-Forwarded-For` header, taken verbatim), `RightmostForwarded` (RFC 7239 `Forwarded` header), `CfConnectingIp` (Cloudflare), `CloudFrontViewerAddress` (AWS CloudFront), `FlyClientIp` (Fly.io), `TrueClientIp` (Akamai/Cloudflare), `XEnvoyExternalAddress` (Envoy/Istio), `XRealIp` (nginx), or `ConnectInfo` (the raw socket peer address, no header involved).

> **BREAKING (was `trusted_proxies: Option<Vec<String>>`):** the old middleware hand-rolled `X-Forwarded-For` parsing, walking the header right-to-left and skipping any IP in a configurable trusted-proxy CIDR list (or a built-in RFC-1918 + loopback list) — i.e. it could see through a chain of one or more trusted proxies. The new `source` field trusts exactly **one** hop and applies no CIDR filtering at all. If you run multiple hops (CDN → load balancer → ingress), configure your innermost hop to compute and set the correct client IP itself, and point `source` at whatever header it writes (or pick a provider-specific source like `CfConnectingIp`).

### 6. `compression`

- **Config key:** `compression` · **Struct:** `compression::Compression { enable }`
- **Default:** **disabled**.
- **Purpose:** compresses response bodies (`tower_http::compression::CompressionLayer`).
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |

### 7. `timeout_request`

- **Config key:** `timeout_request` · **Struct:** `timeout::TimeOut { enable, timeout }`
- **Default:** **disabled**.
- **Purpose:** aborts a request and returns `408 Request Timeout` if it runs longer than `timeout`.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `timeout` | `u64` (milliseconds) | `5000` |

This limits the app, not the client: how long the server waits for headers, a body or the next request is [`server.timeouts`](/docs/reference/configuration#server). It cannot stop a handler that [blocks its thread](/docs/how-to/add-controller#do-not-block-the-thread).

### 8. `static`

- **Config key:** `static` (Rust field `static_assets`, `#[serde(rename = "static")]`) · **Struct:** `static_assets::StaticAssets`
- **Default:** **disabled**.
- **Purpose:** serves a static-file folder, with an optional fallback file for unmatched paths. For a frontend build, `spa` (below) adds client-route fallback and per-type cache headers.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `must_exist` | `bool` | `true` |
| `folder.uri` | `String` | `"/static"` |
| `folder.path` | `PathBuf` | `"assets/static"` |
| `fallback` | `PathBuf` | `"assets/static/404.html"`: the page for a missing file, sent with `404`. An `index.html` read from disk answers a path without a file extension with `200` |
| `precompressed` | `bool` | `false` (serves `.gz` variants when `true`) |
| `cache_control` | `Option<String>`, not sent with an error or the `fallback` file | `None` (e.g. `"max-age=31536000"`) |

> Under the `embedded-assets` feature, this swaps at compile time for `static_assets_embedded::StaticAssets` — same config key (`"static"`), assets baked into the binary instead of read from disk. `must_exist` and `precompressed` have no effect, and `fallback` is always sent with `404`.

### 9. `spa`

- **Config key:** `spa` · **Struct:** `spa::Spa` (`spa.rs`)
- **Default:** **disabled**.
- **Purpose:** serves a single-page app build folder under `uri`. Existing files are served as is; a missing path without a file extension gets `index` (client-side routes); a missing path with an extension (any dot in the last segment) is a `404`; a folder is treated as a missing path, never listed or redirected; methods other than `GET`/`HEAD` are a `404`. Successful and `304` responses get `cache_control.html` for HTML (decided from the request path as well as the `Content-Type`), `cache_control.assets` for files under `cache_control.assets_prefix`, and `cache_control.other` for the rest. Works next to `static`; mounted at `/`, it answers whatever no route matched, so disable `fallback`. Boot fails when `uri` does not start with `/` or a `cache_control` value is not a valid header; a route at exactly `uri` conflicts with the mount and panics.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `uri` | `String` | `"/"` (must start with `/`; `""` means `/`) |
| `path` | `PathBuf` | `"frontend/dist"` |
| `index` | `PathBuf` | `"index.html"` (relative to `path`) |
| `must_exist` | `bool` | `true` (boot fails if `path` or `index` is missing) |
| `precompressed` | `bool` | `false` (serves `.gz` variants when `true`) |
| `cache_control.assets` | `Option<String>` | `"public, max-age=31536000, immutable"` (`~` sends none) |
| `cache_control.assets_prefix` | `String` | `"assets/"` (relative to `path`; `""` = every non-HTML file) |
| `cache_control.html` | `Option<String>` | `"no-cache"` (`~` sends none) |
| `cache_control.other` | `Option<String>` | `"no-cache"` (`~` sends none) |

> `spa` always reads from disk, also under the `embedded-assets` feature.

### 10. `forgery_protection`

- **Config key:** `forgery_protection` · **Struct:** `forgery_protection::ForgeryProtection { enable, mode, exempt, trusted_origins, field, header, cookie }` → `forgery_protection::Middleware` (`forgery_protection.rs`)
- **Default:** **enabled** when `auth.session` is configured, because only a cookie is sent along by another site; otherwise disabled. A written block is on unless it says `enable: false`. In production that line logs a warning at start, and `doctor` names it, when the app signs in with a session cookie.
- **Purpose:** refuses cross-site `POST`/`PUT`/`PATCH`/`DELETE` with `403`. Rails' `protect_from_forgery`. `GET`, `HEAD`, `OPTIONS` and `TRACE` are never checked.
- **Modes:**
  - `header` (default): a request is cross-site when `Sec-Fetch-Site` is anything but `same-origin` or `none`; without that header, when `Origin` does not match `Host` (host case and default ports ignored; a proxy must pass `Host` through). A request with neither header (curl, a script, a server) passes. Error body: `cross_site_request`.
  - `token`: runs the `header` check, then every unsafe request must send the authenticity token in the `X-CSRF-Token` header (or `X-XSRF-TOKEN`, which the client of an Inertia page sends) or the `authenticity_token` form field (urlencoded or multipart). The raw token lives in a signed cookie keyed off the session secret, named `__Host-loco_csrf` when cookies are `Secure`; each render of it is masked, so it differs on every page. The form field is read from a body up to the app-wide `limit_payload` (over it: `413`); larger uploads send the header or are exempt. Error body: `invalid_authenticity_token`. Needs the `auth` feature.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` |
| `mode` | `header` \| `token` | `header` |
| `exempt` | `Vec<String>` | `[]` — path prefixes never checked (webhooks, a bearer-token API). An entry that is empty, is only `/`, or does not start with `/` is refused at boot |
| `trusted_origins` | `Vec<String>` | `[]` — extra origins allowed to post, e.g. `https://admin.example.com` (both modes) |
| `field` | `String` | `"authenticity_token"` (token mode) |
| `header` | `String` | `"x-csrf-token"` (token mode) |
| `cookie` | `String` | `"loco_csrf"` (token mode; `__Host-` prefixed when `Secure`) |

In token mode, templates get the token from three Tera functions:
`{{ csrf_field() }}` (a hidden input), `{{ csrf_meta_tags() }}` (the
`csrf-param` / `csrf-token` meta tags, for `fetch` and htmx) and
`{{ csrf_token() }}` (the bare value). Handlers take the `CsrfToken`
extractor (in the prelude) and call `.masked()`. The cookie is only set on a
response that rendered the token. See
[Protect forms from forgery](/docs/how-to/forgery-protection/).

### 11. `logger`

- **Config key:** `logger` · **Struct:** `logger::Config { enable }` → `logger::Middleware` via `logger::new(config, &env)`
- **Default:** **enabled**.
- **Purpose:** `TraceLayer`-based request logging (method, URI, version, user agent, request ID, environment).
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 12. `request_id`

- **Config key:** `request_id` · **Struct:** `request_id::RequestId { enable }`
- **Default:** **enabled**.
- **Purpose:** gives every request an ID (sanitizes an incoming `x-request-id` header or generates a UUID v4), sends it in the response's `x-request-id` header, and exposes it to handlers as the `LocoRequestId` request extension, read with `.get()`.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 13. `fallback`

- **Config key:** `fallback` · **Struct:** `fallback::Fallback { enable, code, file, not_found }`
- **Default:** enabled **only when `environment != Production`**.
- **Purpose:** serves a response for unmatched routes — a file, a plain message, or the bundled `fallback.html` — instead of Axum's bare 404.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` outside Production, `false` in Production (framework default when key absent) |
| `code` | `StatusCode` (as `u16`) | `404`. Set it only for the unusual case where an unmatched route should answer with something else |
| `file` | `Option<String>` | `None` — path to a file served as the fallback body, with the status in `code`. Loco reads it on each request, so edits show without a restart |
| `not_found` | `Option<String>` | `None` — a plain-text message served as the fallback body |

If neither `file` nor `not_found` is set, the bundled `fallback.html` is served.

### 14. `secure_headers`

- **Config key:** `secure_headers` · **Struct:** `secure_headers::SecureHeader { enable, preset, overrides }`
- **Default:** **enabled** in every environment, with the `rails` preset: the default headers of a Rails app. A block that does not name a `preset` uses `github`. Set `enable: false` to send none; production then logs a warning at start.
- **Purpose:** injects a preset bundle of security headers, individually overridable. A header the handler set itself is kept. `rails` sends `X-Frame-Options: SAMEORIGIN`, `X-Content-Type-Options: nosniff`, `X-Permitted-Cross-Domain-Policies: none`, `Referrer-Policy: strict-origin-when-cross-origin` and `X-XSS-Protection: 0`; `github` adds a Content-Security-Policy, HSTS and `X-Download-Options`. The `config/production.yaml` of a new app adds HSTS to `rails`; see [Deploy](/docs/how-to/deploy#security-headers).
- **Place in the stack:** between `fallback` and `respond_to`, so the page for an unknown route and a refused form post have the headers too.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` |
| `preset` | `String` | `"github"` — other presets: `rails`, `owasp`, `empty` (`secure_headers.json`) |
| `overrides` | `Option<BTreeMap<String, String>>` | `None`. Names in any case, your own headers included; see below for names that do not load |

A name that looks like a known security header but is not one does not load, in any environment: the browser would
ignore it, and the real header would be missing. That is a misspelling (`X-Frame-Option`), a name made of the same
words (`Strict-Transport-Policy`), or a short name for one (`HSTS`, `CSP`). The error names the header to write. Any
other name, such as `X-My-Header`, is sent as it is. If a header of your own looks like a known one (`X-Frame-Id`),
set the known one next to it (`X-Frame-Options`), and both are sent.

One header written twice, in different case, does not load either, nor does a `Strict-Transport-Security` without
`max-age=<seconds>`. With `max-age=0`, which tells browsers to forget https, production logs a warning at start.

### 15. `respond_to`

- **Config key:** `respond_to` · **Struct:** `respond_to::Config { enable, prefix, extension, sign_in_path }` (`respond_to.rs`)
- **Default:** **disabled**.
- **Purpose:** answers any route as JSON when the path ends in `.json` or starts with `prefix`. It strips that part, routes the request to the same handler with `Accept: application/json` (so `Format`/`RespondTo` read `Json`), and turns browser responses into JSON: redirects become `200 {"ok":true,"redirect":to}`, a redirect to `sign_in_path` becomes `401`, an HTML-only success becomes `406`. See [Respond in multiple formats](/docs/how-to/respond-formats).
- **Ordering:** it wraps the finished router, so it must stay outside `fallback` and `static` in the stack.
- **Security note:** middleware placed outside it sees the path as sent (`/admin.json`, `/api/v1/admin`), not the route that runs. Do not guard routes by path in such a middleware; use `layer(..)` on the route or its `scope`, or the handler.
- **Prefix:** pick one no route uses. With `prefix: /api`, the starter's `/api/...` routes are no longer reachable.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `extension` | `bool` | `false` — set `true` and `/posts/1.json` answers as JSON. Off by default because a path parameter could then no longer end in `.json` |
| `prefix` | `Option<String>` | `None` — e.g. `/api/v1` serves every route as JSON under it; a missing leading `/` is added |
| `sign_in_path` | `Option<String>` | `None` — same-host redirects to this path (or below it, e.g. `/session/new?next=..`) answer `401 {"error":"signed_out","redirect":to}` |

### 16. `powered_by`

- **Config key:** none — **not** part of `middleware::Config`; controlled by `server.ident: Option<String>`. Struct: `powered_by::Middleware` via `powered_by::new(ctx.config.server.ident.as_deref())`
- **Default:** **enabled**, sends `X-Powered-By: loco.rs`.
- **Purpose:** sets an `X-Powered-By` response header.
- **Knobs (via `server.ident`, not `enable`):**

| `server.ident` value | Effect |
|---|---|
| absent / `None` | `X-Powered-By: loco.rs` (default) |
| `""` (empty string) | middleware disabled — no header |
| any other string | `X-Powered-By: <string>` |

## Middlewares not listed above

### `host_authorization`

- **Config key:** `server.hosts` (not under `middlewares`)
- **Place in the stack:** just inside `powered_by`.
- **Default:** on in production, for the host in `server.host`; on in development, for `localhost`, names under `.localhost` and `.test`, every IP address and the host in `server.host`; elsewhere off until `server.hosts` is set. A list replaces these defaults.
- **Purpose:** Rails' `config.hosts`. A request for a host that is not allowed gets `403`; `X-Forwarded-Host`, when sent, is checked too. The health checks (`/up`, `/_ping`, `/_health` and `/_readiness`) always answer. Outside production the answer names the refused host and the line to write in `config/<env>.yaml`.
- **Values:** `example.com`, `example.com:8443`, `.example.com` (and subdomains), an address or a range (`10.0.0.0/8`), `*`. `["*"]` turns it off, and production logs a warning about it at start, which `doctor` repeats. Production does not start with an empty list, nor without a list when `server.host` names no public host (`localhost`, say).

### `content_security_policy`

- **Config key:** `server.csp` (not under `middlewares`)
- **Place in the stack:** between `spa` and `forgery_protection`.
- **Default:** off.
- **Purpose:** sends `Content-Security-Policy` with a fresh nonce per request. It runs inside `secure_headers`, whose preset policy yields to it; a response that sets the header itself keeps its own.
- **Knobs:** `default_src`, `script_src`, `style_src`, `img_src`, `font_src`, `connect_src`, `media_src`, `object_src`, `frame_src`, `child_src`, `worker_src`, `manifest_src`, `base_uri`, `form_action`, `frame_ancestors` (lists of sources; `self`, `none`, `https`, `data` and the other keywords are written without quotes or colons; a source one letter away from such a word stops the app), `upgrade_insecure_requests`, `report_uri`, `report_only`, and `nonce_directives` (default `[script_src]`; only directives the policy sets get the nonce).
- **Nonce:** templates use `<script nonce="{{ csp_nonce() }}">` or `{{ csp_meta_tag() }}`. Handlers take `loco_rs::controller::middleware::content_security_policy::CspNonce`, which is a `500` when no policy is configured.

```yaml
server:
  csp:
    default_src: [self, https]
    script_src: [self, https]
    object_src: [none]
```

### `method_override`

- **Config key:** `method_override` · `{ enable }`
- **Place in the stack:** between `respond_to` and `host_authorization`.
- **Default:** **enabled**.
- **Purpose:** Rails' `Rack::MethodOverride`. A `POST` of a URL-encoded form (up to 1 MB) whose `_method` field is `patch`, `put` or `delete` is routed as that method, since an HTML form can only `POST`.

```html
<form action="/session" method="post">
  <input type="hidden" name="_method" value="delete">
  <button>Sign out</button>
</form>
```

### `error_pages`

- **Config key:** `errors.pages` (not under `middlewares`)
- **Place in the stack:** between `request_id` and `fallback`.
- **Default:** **enabled**; does nothing without a template in `assets/views/errors/`.
- **Purpose:** answers a browser's failed request with `assets/views/errors/<status>.html`. JSON clients get the JSON body.

### `auth_session` and `flash`

- **Config key:** none; both follow `auth.session` and need the `auth` feature.
- **Place in the stack:** between `limit_payload` and `cors`, `flash` outside `auth_session`.
- **Default:** `flash` is on when `auth.session` is configured, `auth_session` when its `store` is `database` or `redis`.
- **Purpose:** `auth_session` writes session changes to the store before the response is sent. `flash` hands flash messages to the `Flash` extractor and the templates, and removes them once a page could have shown them. Do not take either out of the stack while you use what it does.

## Introspecting the stack

```
cargo loco middleware           # list every middleware and its enabled state
cargo loco middleware --config  # also print each middleware's JSON config
```

## Editing the stack: `Hooks::middleware`

`Hooks::middleware` is Rails' `config.middleware`: the stack arrives holding
the built-in layers, **outermost first**, and you edit it by type. Per-built-in
settings stay in `config/<env>.yaml`.

```rust
use axum::{Extension, Router as AXRouter};
use loco_rs::{
    controller::middleware::{
        fallback::Fallback, powered_by::PoweredBy, request_id::RequestId, MiddlewareLayer,
        MiddlewareStack,
    },
    prelude::*,
};

/// One of your own: gives every handler an `Extension<Tenant>`.
#[derive(Clone)]
pub struct Tenant(pub String);

impl MiddlewareLayer for Tenant {
    fn name(&self) -> &'static str {
        "tenant"
    }
    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(&self.0)
    }
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        Ok(app.layer(Extension(self.clone())))
    }
}

// in `impl Hooks for App`
fn middleware(stack: &mut MiddlewareStack) {
    stack.insert_after::<RequestId>(Tenant("acme".into())); // sees requests after RequestId
    stack.remove::<PoweredBy>();
    stack.remove::<Fallback>();
}
```

`insert_before::<M>(..)` adds a layer just outside `M`, and `swap::<M>(..)` puts one
in its place. `push` adds at the inner end (next to the routes, Rails' `use`), `unshift` at
the outer end. A type that is not in the stack fails boot with every missing
name in one error, before the database is touched.

`cargo loco middleware` prints the layers the app serves, outermost first and
numbered, then the disabled ones; `--json` gives `{"ok":true,"middleware":[{"position":1,"name":..,..}]}`
(layer config only with `--config`).

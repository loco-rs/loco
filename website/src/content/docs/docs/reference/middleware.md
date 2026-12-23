---
title: Middleware catalog
description: "Every built-in middleware: config key, struct, default state, and knobs."
sidebar:
  order: 5
---

Loco's built-in middlewares all implement the `MiddlewareLayer`
trait (`src/controller/middleware/mod.rs:46-72`). Most are configured under
`server.middlewares.<key>` in your environment YAML (`src/config/server.rs:44`)
and is optional (`Option<T>`) — omit the key entirely to get the framework's
own default; supply the key (even as `{}`) to take over its `serde` defaults
instead (see the callout below). `host_authorization` and `content_security_policy`
are set on `server` (`server.hosts`, `server.csp`).

## The `MiddlewareLayer` trait

```rust
pub trait MiddlewareLayer {
    fn name(&self) -> &'static str;
    fn is_enabled(&self) -> bool { true } // default
    fn config(&self) -> serde_json::Result<serde_json::Value>;
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>>;
}
```

`src/controller/middleware/mod.rs:46-72`.

> **Config-key-present flips the default.** For every middleware below whose
> "default enabled" is `true` (`catch_panic`, `etag`, `logger`, `request_id`,
> and — outside Production — `fallback`), that default comes from
> `default_middleware_stack`'s own fallback value, used only when the key is
> **absent** from config (`Option` is `None`,
> `src/controller/middleware/mod.rs:76-171`). If you write the key at all —
> even as an empty mapping (`etag: {}`) — the struct's own `#[serde(default)]`
> takes over, which resolves `enable` to `false` unless you set
> `enable: true` explicitly. In short: don't write a middleware's key in
> config unless you intend to also set `enable`.

## Stack ordering: build order vs. request order (LIFO)

`default_middleware_stack(ctx)` (`mod.rs:76-171`) returns middlewares as a
`Vec` in the coding order below (limit_payload → … → powered_by).
Boot applies them in that same order, one `app.layer(...)`
call at a time. Axum's
`Router::layer` wraps the *existing* router with each new layer as the
**outer** layer, so the last middleware is the first to meet an incoming
request ("LIFO" order).

So an inbound request actually passes through the stack in the **reverse**
of the table order — `powered_by` first, `limit_payload` last (right before
the route handler) — and the response flows back out the opposite way.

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

Table order = coding/config order (`default_middleware_stack`, `mod.rs:80-169`).

### 1. `limit_payload`

- **Config key:** `limit_payload` · **Struct:** `limit_payload::LimitPayload` (`limit_payload.rs:26`)
- **Default:** effectively always enabled — `is_enabled()` is hard-coded `true` (`limit_payload.rs:70-72`); there is no `enable` field. To turn it off, set `body_limit: disable`.
- **Purpose:** caps the request body size via Axum's `DefaultBodyLimit`.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `body_limit` | `DefaultBodyLimitKind` (`"<size>"` e.g. `"5mb"` or `"1.5 GiB"`, case-insensitive, `KB` = 1000 and `KiB` = 1024 bytes, a bare number is bytes; or `"disable"`) | `2mb` (2,000,000 bytes) — `limit_payload.rs:43-45` |

### 2. `cors`

- **Config key:** `cors` · **Struct:** `cors::Cors` (`cors.rs:19-42`)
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

> The field is `expose_headers` (plural) — `cors.rs:32`.

### 3. `catch_panic`

- **Config key:** `catch_panic` · **Struct:** `catch_panic::CatchPanic { enable }` (`catch_panic.rs:18-22`)
- **Default:** **enabled**.
- **Purpose:** catches panics in request handlers, logs them, and returns `500 Internal Server Error` instead of dropping the connection.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 4. `etag`

- **Config key:** `etag` · **Struct:** `etag::Etag { enable }` (`etag.rs:27-31`)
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

- **Config key:** `compression` · **Struct:** `compression::Compression { enable }` (`compression.rs:14-18`)
- **Default:** **disabled**.
- **Purpose:** compresses response bodies (`tower_http::compression::CompressionLayer`).
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |

### 7. `timeout_request`

- **Config key:** `timeout_request` · **Struct:** `timeout::TimeOut { enable, timeout }` (`timeout.rs:23-30`)
- **Default:** **disabled**.
- **Purpose:** aborts a request and returns `408 Request Timeout` if it runs longer than `timeout`.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `timeout` | `u64` (milliseconds) | `5000` (`timeout.rs:38-40`) |

This limits the app, not the client: how long the server waits for headers, a body or the next request is [`server.timeouts`](/docs/reference/configuration#server). It cannot stop a handler that [blocks its thread](/docs/how-to/add-controller#do-not-block-the-thread).

### 8. `static`

- **Config key:** `static` (Rust field `static_assets`, `#[serde(rename = "static")]`, `mod.rs:197-199`) · **Struct:** `static_assets::StaticAssets` (`static_assets.rs:24-43`)
- **Default:** **disabled**.
- **Purpose:** serves a static-file folder, with an optional fallback file for unmatched paths. For a frontend build, `spa` (below) adds client-route fallback and per-type cache headers.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `must_exist` | `bool` | `true` |
| `folder.uri` | `String` | `"/static"` |
| `folder.path` | `PathBuf` | `"assets/static"` |
| `fallback` | `PathBuf` | `"assets/static/404.html"` |
| `precompressed` | `bool` | `false` (serves `.gz` variants when `true`) |
| `cache_control` | `Option<String>` | `None` (e.g. `"max-age=31536000"`) |

> Under the `embedded-assets` feature, this swaps at compile time for `static_assets_embedded::StaticAssets` (`mod.rs:21-27`) — same config key (`"static"`) and knob surface, assets baked into the binary instead of read from disk.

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

### 10. `secure_headers`

- **Config key:** `secure_headers` · **Struct:** `secure_headers::SecureHeader { enable, preset, overrides }` (`secure_headers.rs:78-86`)
- **Default:** **disabled**.
- **Purpose:** injects a preset bundle of security headers (CSP, X-Frame-Options, etc.), individually overridable.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `preset` | `String` | `"github"` (`secure_headers.rs:94-96`) — other presets: `owasp`, `empty` (`secure_headers.json`) |
| `overrides` | `Option<BTreeMap<String, String>>` | `None` |

### 11. `forgery_protection`

- **Config key:** `forgery_protection` · **Struct:** `forgery_protection::ForgeryProtection { enable, mode, exempt, trusted_origins, field, header, cookie }` → `forgery_protection::Middleware` (`forgery_protection.rs`)
- **Default:** **disabled**. The server-rendered starter turns it on.
- **Purpose:** refuses cross-site `POST`/`PUT`/`PATCH`/`DELETE` with `403`. Rails' `protect_from_forgery`. `GET`, `HEAD`, `OPTIONS` and `TRACE` are never checked.
- **Modes:**
  - `header` (default): a request is cross-site when `Sec-Fetch-Site` is anything but `same-origin` or `none`; without that header, when `Origin` does not match `Host` (host case and default ports ignored; a proxy must pass `Host` through). A request with neither header (curl, a script, a server) passes. Error body: `cross_site_request`.
  - `token`: runs the `header` check, then every unsafe request must send the authenticity token in the `X-CSRF-Token` header or the `authenticity_token` form field (urlencoded or multipart). The raw token lives in a signed cookie keyed off the session secret, named `__Host-loco_csrf` when cookies are `Secure`; each render of it is masked, so it differs on every page. The form field is read from a body up to the app-wide `limit_payload` (over it: `413`); larger uploads send the header or are exempt. Error body: `invalid_authenticity_token`. Needs the `auth` feature.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `mode` | `header` \| `token` | `header` |
| `exempt` | `Vec<String>` | `[]` — path prefixes never checked (webhooks, a bearer-token API) |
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

### 12. `logger`

- **Config key:** `logger` · **Struct:** `logger::Config { enable }` → `logger::Middleware` via `logger::new(config, &env)` (`logger.rs:21-25, 36-42`)
- **Default:** **enabled**.
- **Purpose:** `TraceLayer`-based request logging (method, URI, version, user agent, request ID, environment).
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 13. `request_id`

- **Config key:** `request_id` · **Struct:** `request_id::RequestId { enable }` (`request_id.rs:28-32`)
- **Default:** **enabled**.
- **Purpose:** ensures every request has an `x-request-id` header (sanitizes an incoming one or generates a UUID v4), and exposes it to handlers as `LocoRequestId(String)` via `.get()` (`request_id.rs:63-72`).
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` (framework default when key absent) |

### 14. `fallback`

- **Config key:** `fallback` · **Struct:** `fallback::Fallback { enable, code, file, not_found }` (`fallback.rs:17-37`); `StatusCodeWrapper(pub StatusCode)` (`fallback.rs:15`)
- **Default:** enabled **only when `environment != Production`** (`mod.rs:158-167`).
- **Purpose:** serves a response for unmatched routes — a file, a plain message, or the bundled `fallback.html` — instead of Axum's bare 404.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `true` outside Production, `false` in Production (framework default when key absent) |
| `code` | `StatusCode` (as `u16`) | `404` (`NOT_FOUND`) — `default_status_code`, `fallback.rs:39-41`. Set it only for the unusual case where an unmatched route should answer with something else |
| `file` | `Option<String>` | `None` — path to a file served as the fallback body, with the status in `code`. Loco reads it on each request, so edits show without a restart |
| `not_found` | `Option<String>` | `None` — a plain-text message served as the fallback body |

If neither `file` nor `not_found` is set, the bundled `fallback.html` is served.

### 15. `respond_to`

- **Config key:** `respond_to` · **Struct:** `respond_to::Config { enable, prefix, extension, sign_in_path }` (`respond_to.rs`)
- **Default:** **disabled**.
- **Purpose:** answers any route as JSON when the path ends in `.json` or starts with `prefix`. It strips that part, routes the request to the same handler with `Accept: application/json` (so `Format`/`RespondTo` read `Json`), and turns browser responses into JSON: redirects become `{"ok":true,"redirect":to}`, a redirect to `sign_in_path` becomes `401`, an HTML-only success becomes `406`. See [Respond in multiple formats](/docs/how-to/respond-formats).
- **Ordering:** it wraps the finished router, so it must stay after `fallback` and `static` in the stack.
- **Security note:** middleware layered after it sees the path as sent (`/admin.json`, `/api/v1/admin`), not the route that runs. Do not guard routes by path in such a middleware; use `Routes::layer` or the handler.
- **Prefix:** pick one no route uses. With `prefix: /api`, the starter's `/api/...` routes are no longer reachable.
- **Knobs:**

| Name | Type | Default |
|---|---|---|
| `enable` | `bool` | `false` |
| `extension` | `bool` | `false` — set `true` and `/posts/1.json` answers as JSON. Off by default because a path parameter could then no longer end in `.json` |
| `prefix` | `Option<String>` | `None` — e.g. `/api/v1` serves every route as JSON under it; a missing leading `/` is added |
| `sign_in_path` | `Option<String>` | `None` — same-host redirects to this path (or below it, e.g. `/session/new?next=..`) answer `401 {"error":"signed_out"}` |

### 16. `powered_by`

- **Config key:** none — **not** part of `middleware::Config`; controlled by `server.ident: Option<String>` (`src/config/server.rs:40`). Struct: `powered_by::Middleware` via `powered_by::new(ctx.config.server.ident.as_deref())` (`powered_by.rs:27-58`)
- **Default:** **enabled**, sets `Server`-identifying header `X-Powered-By: loco.rs`.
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
- **Default:** on in production, for the host in `server.host`; off elsewhere.
- **Purpose:** Rails' `config.hosts`. A request for a host that is not allowed gets `403`; `X-Forwarded-Host`, when sent, is checked too. `/_ping`, `/_health` and `/_readiness` always answer. Outside production the answer names the refused host.
- **Values:** `example.com`, `example.com:8443`, `.example.com` (and subdomains), an address or a range (`10.0.0.0/8`), `*`. `["*"]` turns it off, and production logs a warning about it at start. Production does not start with an empty list, nor without a list when `server.host` names no public host (`localhost`, say).

### `content_security_policy`

- **Config key:** `server.csp` (not under `middlewares`)
- **Default:** off.
- **Purpose:** sends `Content-Security-Policy` with a fresh nonce per request. It runs inside `secure_headers`, whose preset policy yields to it; a response that sets the header itself keeps its own.
- **Knobs:** `default_src`, `script_src`, `style_src`, `img_src`, `font_src`, `connect_src`, `media_src`, `object_src`, `frame_src`, `child_src`, `worker_src`, `manifest_src`, `base_uri`, `form_action`, `frame_ancestors` (lists of sources; `self`, `none`, `https`, `data` and the other keywords are written without quotes or colons), `upgrade_insecure_requests`, `report_uri`, `report_only`, and `nonce_directives` (default `[script_src]`; only directives the policy sets get the nonce).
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
- **Default:** **enabled**.
- **Purpose:** Rails' `Rack::MethodOverride`. A `POST` of a URL-encoded form (up to 1 MB) whose `_method` field is `patch`, `put` or `delete` is routed as that method, since an HTML form can only `POST`.

```html
<form action="/session" method="post">
  <input type="hidden" name="_method" value="delete">
  <button>Sign out</button>
</form>
```

## Editing the stack: `MiddlewareStackExt`

`Hooks::middlewares` hands you the `Vec<Box<dyn MiddlewareLayer>>` that
`default_middleware_stack` produced. To tweak it rather than rebuild it from
scratch, the `MiddlewareStackExt` trait
(`src/controller/middleware/mod.rs:187-198`) adds four Rails-style edits,
implemented for that `Vec` and re-exported from `loco_rs::prelude`
(`src/prelude.rs:39`), so it is already in scope in generated apps:

| Method | Effect |
|---|---|
| `insert_before(name, middleware)` | Insert immediately before the first middleware whose `name()` matches |
| `insert_after(name, middleware)` | Insert immediately after it |
| `replace(name, middleware)` | Swap it out in place |
| `delete(name)` | Remove it |

Each returns `&mut Self`, so calls chain. Middlewares are matched by
`MiddlewareLayer::name()`, and positions are positions in the `Vec` — which,
per the LIFO note above, means "before" in `Vec` order is *later* in request
order.

If nothing matches `name`, the operation logs a warning rather than failing:
`insert_before` / `insert_after` still append the new middleware (so it isn't
silently dropped), while `replace` / `delete` leave the stack untouched.

```rust
fn middlewares(ctx: &AppContext) -> Vec<Box<dyn MiddlewareLayer>> {
    let mut stack = loco_rs::controller::middleware::default_middleware_stack(ctx);
    stack.delete("powered_by").insert_after("etag", Box::new(MyMiddleware));
    stack
}
```

## Introspecting the stack

```
cargo loco middleware           # list every middleware and its enabled state
cargo loco middleware --config  # also print each middleware's JSON config
```

`src/cli.rs:100-104`, backed by `list_middlewares` (`src/boot.rs:588-597`), which calls each middleware's `name()`, `is_enabled()`, and `config()`.

## Editing the stack by type: `Hooks::middleware`

`Hooks::middleware` is Rails' `config.middleware`: the stack arrives holding
the built-in layers, **outermost first**, and you edit it by type. Per-built-in
settings stay in `config/<env>.yaml`.

```rust
fn middleware(stack: &mut MiddlewareStack) {
    stack.insert_after::<RequestId>(Tenant::layer()); // sees requests after RequestId
    stack.insert_before::<PoweredBy>(Audit::layer());
    stack.swap::<Fallback>(MyFallback);
    stack.remove::<PoweredBy>();
}
```

`push` adds at the inner end (next to the routes, Rails' `use`), `unshift` at
the outer end. A type that is not in the stack fails boot with every missing
name in one error, before the database is touched. An app that overrides
`Hooks::middlewares` builds its own list; `Hooks::middleware` is not called.

`cargo loco middleware` prints the layers the app serves, outermost first and
numbered; `--json` gives `{"ok":true,"middleware":[{"position":1,"name":..,..}]}`
(layer config only with `--config`).

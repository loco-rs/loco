---
title: Respond with different formats
description: "Use the format:: response helpers (json, text, html, yaml, redirect, empty) and negotiate content type with RespondTo/Format."
sidebar:
  order: 13
---

**Goal:** return the right response shape (JSON, HTML, plain text, YAML, a redirect, an empty body) from a handler, and — when a single endpoint must serve more than one format — pick the shape based on the request's `Content-Type`/`Accept` header.

This assumes a working controller — see [Add a controller](/docs/how-to/add-controller). All helpers live in the `format` module (`loco_rs::controller::format`, re-exported as `format` from the prelude). Keep handlers returning `Result<impl IntoResponse>` (or `Result<Response>`) so you can freely swap which `format::*` call you return.

## 1. Simple responses

```rust
use loco_rs::prelude::*;

async fn as_json() -> Result<Response> {
    format::json(serde_json::json!({ "hello": "world" }))
}

async fn as_text() -> Result<Response> {
    format::text("hello, world")
}

async fn as_html() -> Result<Response> {
    format::html("<h1>hello</h1>")
}

async fn as_yaml() -> Result<Response> {
    format::yaml("openapi: 3.1.0\ninfo:\n  title: my api\n")
    // sets Content-Type: application/yaml
}

async fn nothing() -> Result<Response> {
    format::empty() // 200, empty body
}

async fn empty_object() -> Result<Response> {
    format::empty_json() // 200, body: {}
}

async fn go_elsewhere() -> Result<Response> {
    format::redirect("/dashboard") // 303 See Other
}
```

`format::view`/`format::template` render HTML from a Tera view or an inline template string — see [Render server-side views](/docs/how-to/render-views).

## 2. When you need more than a one-liner: `format::render()`

`format::render()` returns a `RenderBuilder` you chain, terminating with one of `.json(..)`, `.html(..)`, `.text(..)`, `.empty()`, `.view(..)`, `.template(..)`, `.redirect(..)`, or `.redirect_with_header_key(..)`:

```rust
use crate::{models::post::Post, views::posts::PostView};

async fn get_one(Path(id): Path<Id<Post>>) -> Result<Response> {
    let post = Post::find(id).await?;
    format::render()
        .etag("some-etag-value")?
        .header("X-Custom", "1")
        .json(PostView::new(&post))
}
```

Available builder methods:

| Method | Purpose |
|---|---|
| `.status(code)` | set the response status (defaults to `200`) |
| `.header(key, value)` | add a single response header |
| `.etag(value)` | set the `ETag` header (errors on non-visible-ASCII input) |
| `.cookies(&[Cookie, ..])` | add one `Set-Cookie` header per cookie (errors on an illegal value) |
| `.session(session)` | send the session and its flash with the response (`auth` feature) |
| `.response()` | escape hatch: hand back the raw `axum::http::response::Builder` |
| `.redirect(to)` | `303 See Other` with `Location: <to>` |
| `.redirect_with_header_key(key, to)` | same, but with a custom header instead of `Location` — e.g. `HX-Redirect` for HTMX |

```rust
async fn htmx_redirect() -> Result<Response> {
    format::render().redirect_with_header_key("HX-Redirect", "/notes")
}
```

## 3. Content negotiation: respond differently per client

Use the `RespondTo` extractor (or its wrapper `Format(pub RespondTo)`) to detect the request's format from `Content-Type` (checked first) or, failing that, `Accept`. Of an `Accept` header with several types only the first one counts. A route drawn with `.defaults([("format", "json")])` has that format whatever the headers say:

```rust
use loco_rs::prelude::*;

use crate::{models::post::Post, views::posts::PostView};

pub async fn get_one(respond_to: RespondTo, Path(id): Path<Id<Post>>) -> Result<Response> {
    let post = Post::find(id).await?;
    match respond_to {
        RespondTo::Html => format::html(&format!("<html><body>post {}</body></html>", post.id)),
        _ => format::json(PostView::new(&post)),
    }
}
```

`format::html` sends the text as it is. What a user typed belongs in a [view](/docs/how-to/render-views), which escapes it.

`RespondTo` variants: `None` (neither header present/parseable), `Html`, `Json`, `Xml`, `Other(String)` (any other MIME type, preserved verbatim). Both `RespondTo` and `Format` implement `FromRequestParts`, so you can extract either one directly as a handler parameter — `Format(respond_to)` if you prefer the wrapped form.

## 4. Combine format negotiation with error handling

A common pattern: run your fallible logic first, then match on both the `Result` and the format in one place, so error rendering stays consistent per-format:

```rust
use loco_rs::prelude::*;

use crate::{models::post::Post, views::posts::PostView};

pub async fn get_one(respond_to: RespondTo, Path(id): Path<i64>) -> Result<Response> {
    match Post::find(id).await {
        Ok(post) => match respond_to {
            RespondTo::Html => format::html(&format!("<html><body>post {}</body></html>", post.id)),
            _ => format::json(PostView::new(&post)),
        },
        Err(orm::Error::NotFound { .. }) => match respond_to {
            RespondTo::Html => format::render()
                .status(StatusCode::NOT_FOUND)
                .html("<html><body>This post is gone.</body></html>"),
            _ => not_found(),
        },
        // unhandled error kinds: let the framework's default error rendering take over
        Err(err) => Err(err.into()),
    }
}
```

Because `Content-Type` is checked first, a form post is `Other`, whatever its `Accept` header says.

See [Handle errors](/docs/how-to/handle-errors) for what "the framework's default error rendering" produces for each `Error` variant.

## 5. One action, HTML or JSON: `format::respond_to`

`format::respond_to` is the Rails `respond_to do |format|` block. Give it a branch per format; only the chosen branch runs. A request with no `Accept`/`Content-Type` (or an unrecognised one) gets the first branch, and a request for a format with no branch gets a `406` with `"error": "not_acceptable"`:

```rust
use loco_rs::prelude::*;

use crate::{models::post::Post, views::posts::PostView};

pub async fn show(
    Format(respond_to): Format,
    ViewEngine(v): ViewEngine<TeraView>,
    Record(post): Record<Post>,
) -> Result<Response> {
    format::respond_to(&respond_to)
        .html(|| format::render().view(&v, "posts/show.html", data!({"post": PostView::new(&post)})))
        .json(|| format::json(PostView::new(&post)))
        .render()
}
```

`.xml(..)` and `.any(..)` are also available; `.any` answers every format no earlier branch took.

When the HTML view and the JSON body show the same data, `format::respond_with` is the one-liner — the view's variables are the fields of the data, JSON gets the data itself:

```rust
format::respond_with(&v, &respond_to, "posts/show.html", PostView::new(&post))
```

## 6. Serve every route as JSON: the `respond_to` middleware

Rails apps answer `/posts/1.json` without extra routes. Turn on the `respond_to` middleware for the same thing, plus an optional prefix that mounts every route again as JSON:

```yaml
server:
  middlewares:
    respond_to:
      enable: true
      extension: true          # /posts/1.json (default false)
      prefix: /api/v1          # /api/v1/posts/1 (optional)
      sign_in_path: /session/new  # redirects here become 401 (optional)
```

`.json` handling is off unless you set `extension: true`. With it on, every route also answers at `<path>.json`, so a path parameter can no longer end in `.json`: `/files/{name}` gets `report` for `/files/report.json`. Leave it off if your routes take file names.

The middleware strips `.json` or the prefix, routes the request to the same handler with `Accept: application/json`, and the `Format`/`RespondTo` extractor reports `Json`. Responses built for a browser are turned into JSON:

| The handler answers | The client gets |
|---|---|
| a redirect | `200 {"ok":true,"redirect":"/posts"}` |
| a redirect to `sign_in_path` | `401 {"error":"signed_out","redirect":"/session/new"}` |
| an HTML page (no JSON branch) | `406 {"error":"not_acceptable","description":"This action has no JSON response"}` |
| an HTML error page | `{"error":"not_found"}` (or `forbidden`, `unauthorized`, `bad_request`, `error`) with the same status |
| JSON | unchanged |

Cookies and other headers are kept, and `304 Not Modified` passes through with its `ETag`. A real static file ending in `.json` is still served: when no route answers the stripped path, a `GET` tries the original path, and that answer is used only if it found something. A JSON `404` from your own handler is returned as it is. Plain `Accept: application/json` requests to the normal path are left alone — only `.json` and the prefix opt into the conversion.

Pick a `prefix` none of your routes use. Requests under it are routed with the prefix removed, so with `prefix: /api` the starter app's own `/api/session` route would no longer be found. `/api/v1` does not clash with them.

:::caution
The middleware wraps the whole app. A middleware placed outside it in `Hooks::middleware` sees the path the client sent (`/admin.json`, `/api/v1/admin`), not the route that runs, so a guard there that matches on the path can be stepped around. Guard routes with `layer(..)` on the route or its `scope`, or in the handler instead.
:::

## Verify

```sh
curl -s localhost:5150/notes/1 -H 'accept: application/json'
curl -s localhost:5150/notes/1 -H 'accept: text/html'
# with the respond_to middleware enabled
curl -s localhost:5150/notes/1.json
curl -s localhost:5150/api/v1/notes/1
```

## Next

- [Render server-side views](/docs/how-to/render-views)
- [Live page updates](/docs/how-to/live-updates): answer Turbo form posts with `<turbo-stream>` fragments
- [Handle errors](/docs/how-to/handle-errors)
- [Validate requests](/docs/how-to/validate-requests)

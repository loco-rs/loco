---
title: Add a controller
description: Generate a controller, write its handlers, and draw its routes in src/routes.rs with resources, namespaces and scopes.
sidebar:
  order: 10
---

**Goal:** add a new group of HTTP endpoints to your Loco app, generated or written by hand, and see it in `cargo loco routes`.

This guide assumes a working Loco app (`cargo loco start` runs). For the exhaustive `Hooks` surface, see the [Hooks reference](/docs/reference/hooks).

A controller is a file of `pub` handlers in `src/controllers/`. Which path runs which handler is written in one place, `src/routes.rs`, like Rails' `config/routes.rb`.

## 1. Generate a controller

```sh
cargo loco generate controller <NAME> [ACTION ...]
```

Each action you name gets a handler and a route; without one the controller is empty. There is no kind flag: in an app that renders HTML the actions are [pages](#a-page-for-each-action), and in any other they answer JSON under `/api`. In an app with authentication the routes need a signed-in user; `--no-auth` opens them to anyone.

In an app with a JSON API:

```sh
cargo loco generate controller notes index archive
```

This:

- creates `src/controllers/notes.rs` with an `index` and an `archive` handler, each returning `format::empty()` as a starting point
- adds `pub mod notes;` to `src/controllers/mod.rs`
- draws the routes at the top of `draw` in `src/routes.rs`
- generates a matching test file under `tests/requests/`

```rust
// src/controllers/notes.rs
use loco_rs::prelude::*;

pub async fn index() -> Result<Response> {
    format::empty()
}

pub async fn archive() -> Result<Response> {
    format::empty()
}
```

The lines added to `src/routes.rs` look like this:

```rust
pub fn draw(routes: &mut RouteSet) {
    routes.scope("/api/notes", |api| {
        api.get("/", controllers::notes::index);
        api.get("/archive", controllers::notes::archive);
    });
}
```

Edit the handler bodies and the verbs to fit your endpoint.

### A page for each action

In an app from `loco new --assets serverside`, `cargo loco generate controller pages about` answers `GET /pages/about` with the template `assets/views/pages/about.html`, which it writes too. An [Inertia app](/docs/how-to/build-an-inertia-app) gets a component, `frontend/src/pages/pages/About.tsx`. The path has the name as you typed it, singular or plural. `create`, `update` and `destroy` get a handler and a route, and no page. See [Render server-side views](/docs/how-to/render-views).

### A controller in a namespace

`cargo loco generate controller admin/posts index` writes `src/controllers/admin/posts.rs` and draws it in a namespace, at `/admin/posts` (`/api/admin/posts` for JSON):

```rust
// src/controllers/admin/posts.rs
use loco_rs::prelude::*;

pub async fn index() -> Result<Response> {
    format::empty()
}
```

```rust
pub fn draw(routes: &mut RouteSet) {
    routes.namespace("admin", |admin| {
        admin.get("/posts", controllers::admin::posts::index);
    });
}
```

## 2. Confirm the routes are drawn

```sh
cargo loco routes -c notes
```

```
Prefix Verb URI Pattern        Controller#Action
       GET  /api/notes         notes#index
       GET  /api/notes/archive notes#archive
```

`-c` picks a controller and `-g` searches names, verbs, paths and actions. `--expanded` prints a block per route with the line that drew it, and `--format json` is for scripts.

## 3. Write a controller by hand

1. Create `src/controllers/example.rs`. The handlers must be `pub`, because `src/routes.rs` names them:

   ```rust
   use loco_rs::prelude::*;

   pub async fn hello() -> Result<Response> {
       format::text("hello")
   }

   pub async fn echo(Json(body): Json<serde_json::Value>) -> Result<Response> {
       format::json(body)
   }
   ```

2. Declare the module in `src/controllers/mod.rs`:

   ```rust no-syntax-check="declares the files of the steps before"
   pub mod example;
   ```

3. Draw its routes in `src/routes.rs`:

   ```rust
   pub fn draw(routes: &mut RouteSet) {
       routes.get("/hello", controllers::example::hello);
       routes.post("/echo", controllers::example::echo).name("echo");
   }
   ```

There is a method for every verb (`get`, `post`, `put`, `patch`, `delete`, `head`, `options`), `any` for all of them, and `root` for `/`. The built-in `/up`, `/_ping`, `/_health` and `/_readiness` endpoints are always there.

### Do not block the thread

The server runs on a few threads, one per CPU core, and all requests share them. A thread is free for others only while a handler waits at an `.await`. A handler that keeps its thread without one stops every request on that thread, the health check included; a few such requests at once stop the whole server.

Typical causes are `std::thread::sleep`, `std::fs`, a blocking HTTP client or database driver, resizing an image, and a long loop. Three ways out:

- **Use the async version**: `tokio::time::sleep`, `tokio::fs`, `reqwest`'s async client, the ORM.
- **Move the work to a thread that may block**, and wait for it:

  ```rust
  pub async fn checksum(body: axum::body::Bytes) -> Result<Response> {
      let sum: u64 = tokio::task::spawn_blocking(move || body.iter().map(|b| u64::from(*b)).sum())
          .await
          .map_err(Error::wrap)?;
      format::text(&sum.to_string())
  }
  ```

- **Use a [background job](/docs/how-to/add-worker)** when the client does not have to wait for the result.

In development Loco logs a warning when a request keeps its thread for more than 250 ms: `this request blocked a server thread`, with the method, the path and the time. Other environments do not measure it. A panic or a timeout does not help either: `timeout_request` can only end a handler at an `.await`.

## 4. Draw a whole resource

`resources!` draws Rails' standard actions from the controller's handler names. With these in the controller:

```rust
// src/controllers/notes.rs
use loco_rs::prelude::*;

pub async fn index() -> Result<Response> { format::empty() }
pub async fn new() -> Result<Response> { format::empty() }
pub async fn create() -> Result<Response> { format::empty() }
pub async fn show(Path(id): Path<i64>) -> Result<Response> { format::json(id) }
pub async fn edit(Path(id): Path<i64>) -> Result<Response> { format::json(id) }
pub async fn update(Path(id): Path<i64>) -> Result<Response> { format::json(id) }
pub async fn destroy(Path(id): Path<i64>) -> Result<Response> { format::json(id) }

// two of your own
pub async fn publish(Path(id): Path<i64>) -> Result<Response> { format::json(id) }
pub async fn search() -> Result<Response> { format::empty() }
```

one line draws the seven:

```rust
routes.resources(resources!(controllers::notes));
```

| Verb | Path | Handler |
|---|---|---|
| `GET` | `/notes` | `index` |
| `GET` | `/notes/new` | `new` |
| `POST` | `/notes` | `create` |
| `GET` | `/notes/{id}` | `show` |
| `GET` | `/notes/{id}/edit` | `edit` |
| `PUT`, `PATCH` | `/notes/{id}` | `update` |
| `DELETE` | `/notes/{id}` | `destroy` |

A missing handler is a compile error, so list the ones you have with `only:` or `except:`. Add your own actions with `member` (one record) and `collection` (the list), and nest a child resource with `nest`:

```rust
routes.resources(
    resources!(controllers::notes, except: [new, edit])
        .member(|note| {
            note.post("publish", controllers::notes::publish);
        })
        .collection(|notes| {
            notes.get("search", controllers::notes::search);
        })
        .nest(resources!(controllers::posts, only: [show])),
);
```

That gives `/notes/{id}/publish`, `/notes/search` and `/notes/{note_id}/posts/{id}`. For a resource there is only one of, such as the current user's profile, use `routes.resource(resource!(controllers::profile, only: [show, update]))`.

## 5. Group routes

`namespace` puts routes under a path and prefixes their names. `scope` only sets the path:

```rust
routes.namespace("api", |api| {
    // GET /api/notes, named `api_notes`
    api.resources(resources!(controllers::notes, only: [index, show]));

    api.namespace("v1", |v1| {
        v1.get("/hello", controllers::example::hello);
    });
});

routes.scope("/internal", |internal| {
    internal.get("/hello", controllers::example::hello);
});
```

## 6. Apply a `tower::Layer` to some routes

`layer` attaches a `tower::Layer` (custom auth, tracing, a timeout) to one route, one resource, or every route of a scope. For middleware that should run on *every* route, see [Add middleware](/docs/how-to/add-middleware).

```rust
routes.scope("/admin", |admin| {
    admin.layer(RequireAuthentication);
    admin.get("/hello", controllers::example::hello);
});

routes
    .post("/echo", controllers::example::echo)
    .layer(axum::extract::DefaultBodyLimit::max(1024));
```

## 7. Constrain a parameter

A constraint is a regex the whole value must match. A request that does not match goes on to the next route drawn at the same path, or gets a `404`. The next route needs the same parameter name: `/notes/{slug}` beside `/notes/{id}` stops the boot.

```rust
routes
    .get("/notes/{id}", controllers::notes::show)
    .constraint("id", r"\d+");
```

`\d`, `\w` and `\s` match ASCII only, as in Ruby. The value is percent-decoded first.

### Constrain the host

`.subdomain(name)` answers one subdomain only, on a route, a resource or a whole scope. The same path can be drawn once per subdomain:

```rust
routes.scope("/", |admin| {
    admin.subdomain("admin");
    admin.get("/", controllers::notes::archive);
});
routes.get("/", controllers::notes::index);
```

The subdomain is all of the host but its last two labels, as in Rails: `a.b` in `a.b.example.com`, and `""` in `example.com`. The host is the last entry of `X-Forwarded-Host`, or else `Host`. For a domain with another number of labels, and for any other condition on the request, use `.constraint_fn(..)`. Its number is Rails' `tld_length`: `2` for `example.co.uk`, `0` for `admin.localhost`.

```rust
use loco_rs::controller::routing::subdomain;

routes
    .get("/hello", controllers::example::hello)
    .constraint_fn(|parts| subdomain(parts, 2) == "admin");
```

### Checked at boot

The app does not start when a constraint names a parameter the path does not have, or when a handler takes a `Path<i64>`, `Path<(i64, String)>` or `Record<Note>` that the path cannot fill. Not checked, because Rust does not tell Loco what is in them: the fields of a `Path<Struct>`, and arguments of your own extractors. With a wrong field name in a `Path<Struct>`, every request to the route answers `400`.

The routes are checked before `auto_migrate` changes the database.

A route whose last segment is a parameter that its handler does not read, `routes.get("/notes/{id}", index)` say, also stops the boot. Rails allows it. Name the parameter `{_id}` if that is meant, for example when a middleware reads it.

### How a request finds its route

- `/notes` and `/notes/` are the same route, as in Rails. `/notes//` is not.
- The most specific route wins, whatever the order: at the first segment where two routes differ, text wins over a parameter, and a parameter over a glob. In Rails the first one drawn wins. So `/{locale}/posts` drawn before `/posts/{id}` gets `/posts/posts` in Rails, and `/posts/{id}` gets it here. The boot and `cargo loco routes` warn about every two routes where the order would matter.
- When the most specific path has no route for the verb, or none whose constraints pass, the next route that matches gets the request, as in Rails. With `routes.post("/notes/search", ..)` and `routes.get("/notes/{id}", ..)`, `GET /notes/search` shows the note `search`. A request that no route takes answers `404`, or `405` when only its verb is wrong. Behind a layer that requires sign-in, both a wrong verb and a right one answer `401` to a visitor who has not signed in.
- `/files/{*rest}` and `/files/{id}` cannot be drawn together: the boot refuses them. A glob keeps a slash at its end as part of its value.
- `Record<Note>` with an integer key reads the parameter as Ruby's `to_i` does, so `/notes/1-shopping` (a `to_param` link) is note 1. That is the number at the front, with a sign and with single underscores between its digits, up to the first other character: `1_0` is note 10, and `1e3` and `1.9` are note 1. A parameter that starts with no number, which is `0` in Ruby, answers `404`. A `Path<i64>` answers `400` for it. A text or UUID key is compared whole.
- A parameter that is not UTF-8 (`/notes/%FF`) answers `400`, or `404` when the route has a constraint on it, because no route takes the request. `Record` answers `404` for a parameter with a NUL character in it (`/notes/1%00`).
- An empty segment in the middle of a path (`/notes//edit`) fills a parameter with nothing; give the parameter a constraint, or read it as a number, to refuse it.
- The `X-HTTP-Method-Override` header is ignored. The `_method` form field works, see [middleware](/docs/reference/middleware).

## 8. Rate limit a route

`.rate_limit(to, within)` limits one route, per client address (Rails' `rate_limit to: 10, within: 3.minutes`):

```rust
use std::time::Duration;
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes
        .post("/notes", controllers::notes::create)
        .rate_limit(10, Duration::from_secs(180));
}
```

A request over the limit gets `429 Too Many Requests` with `Retry-After`. For another key, answer or name, pass a `RateLimit` to `.layer(..)` on the route, or on a scope for all its routes:

```rust
use std::time::Duration;
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.post("/notes", controllers::notes::create).layer(
        RateLimit::new(10, Duration::from_secs(180))
            .by(|parts| {
                parts
                    .headers
                    .get("x-api-key")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_string()
            })
            .with(|_| (StatusCode::TOO_MANY_REQUESTS, "Slow down").into_response())
            .name("by-key"),
    );
}
```

Requests are counted in `ctx.cache`, so a shared cache (`Redis`, `Database`) limits across processes. A `Null` cache limits nothing and logs an error. Behind a proxy, configure the `remote_ip` middleware, or every client shares the proxy's address.

An HTML form reaches a `patch`, `put` or `delete` route by posting a hidden `_method` field.

## Verify

```sh
cargo loco routes
cargo test
```

Mistakes in the routes, such as the same verb and path drawn twice, stop the boot with one error that lists all of them with their file and line. `cargo loco routes` prints the same report.

A `curl` against the new path returns your handler's response:

```sh
curl -s localhost:5150/api/notes
```

## Next

- [Validate requests](/docs/how-to/validate-requests)
- [Respond with different formats](/docs/how-to/respond-formats)
- [Handle errors](/docs/how-to/handle-errors)

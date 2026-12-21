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

Controllers are generated as JSON API controllers; there is no kind flag to pick. Additional positional arguments become extra actions (a handler and a route each) alongside the default `index`.

```sh
cargo loco generate controller notes archive
```

This:

- creates `src/controllers/notes.rs` with an `index` and an `archive` handler, each returning `format::empty()` as a starting point
- adds `pub mod notes;` to `src/controllers/mod.rs`
- draws the routes at the top of `draw` in `src/routes.rs`
- generates a matching test file under `tests/requests/`

The lines added to `src/routes.rs` look like this:

```rust
pub fn draw(routes: &mut RouteSet) {
    routes.scope("/api/notes", |api| {
        api.get("/", controllers::notes::index);
        api.get("/archive", controllers::notes::archive);
    });
}
```

Edit the handler bodies and the verbs to fit your endpoint. Controllers return JSON by default; to render server-side HTML, see [Render server-side views](/docs/how-to/render-views).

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

   ```rust
   pub mod example;
   ```

3. Draw its routes in `src/routes.rs`:

   ```rust
   pub fn draw(routes: &mut RouteSet) {
       routes.get("/hello", controllers::example::hello);
       routes.post("/echo", controllers::example::echo).name("echo");
   }
   ```

There is a method for every verb (`get`, `post`, `put`, `patch`, `delete`, `head`, `options`), `any` for all of them, and `root` for `/`. The built-in `/_ping`, `/_health` and `/_readiness` endpoints are always there.

## 4. Draw a whole resource

`resources!` draws Rails' standard actions from the controller's handler names:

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
        .nest(resources!(controllers::comments, only: [index, create])),
);
```

That gives `/notes/{id}/publish`, `/notes/search` and `/notes/{note_id}/comments`. For a resource there is only one of, such as the current user's profile, use `routes.resource(resource!(controllers::profile, only: [show, update]))`.

## 5. Group routes

`namespace` puts routes under a path and prefixes their names. `scope` only sets the path:

```rust
routes.namespace("api", |api| {
    // GET /api/notes, named `api_notes`
    api.resources(resources!(controllers::notes, only: [index, show]));

    api.namespace("v1", |v1| {
        v1.get("/status", controllers::status::show);
    });
});

routes.scope("/internal", |internal| {
    internal.get("/stats", controllers::stats::index);
});
```

## 6. Apply a `tower::Layer` to some routes

`layer` attaches a `tower::Layer` (custom auth, tracing, a timeout) to one route, one resource, or every route of a scope. For middleware that should run on *every* route, see [Add middleware](/docs/how-to/add-middleware).

```rust
routes.scope("/admin", |admin| {
    admin.layer(my_tower_layer());
    admin.get("/stats", controllers::admin::stats);
});

routes.get("/report", controllers::reports::show).layer(my_other_layer());
```

## 7. Constrain a parameter

A constraint is a regex the whole value must match. A request that does not match goes on to the next route, or gets a `404`:

```rust
routes
    .get("/notes/{id}", controllers::notes::show)
    .constraint("id", r"\d+");
```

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

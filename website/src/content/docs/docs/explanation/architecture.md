---
title: "Architecture: the request lifecycle"
description: How a Loco app boots, how AppContext gets built, and how a request travels through routes, middleware, and back out, outermost middleware first.
sidebar:
  order: 2
---

A Loco app has two distinct timelines that are worth keeping separate in your head: **boot** (runs once, assembles everything the app needs) and **request handling** (runs per HTTP request, through a fixed pipeline). This page walks both, and explains the order of the middleware stack: outermost first.

## Boot: from `StartMode` to a running app

Everything starts from `src/boot.rs`, driven by the `Hooks` trait your `App` implements (the exhaustive method-by-method reference is [Hooks trait](/docs/reference/hooks)). At a high level:

```text
cargo loco start
   │
   ▼
Hooks::load_config(env)            → Config            (default: env.load())
   │
   ▼
create_context::<App>(env, config) → AppContext          (db, mailer, queue, cache, storage wired up)
   │                                  Hooks::after_context(ctx) can rewrite ctx here
   ▼
db::converge + bgworker::converge  (migrations / queue setup, if applicable)
   │
   ▼
run_app::<App>(mode, ctx)          → BootResult
   │   ├─ Hooks::before_run(&ctx)
   │   ├─ Hooks::initializers(&ctx) → before_run() on each Initializer
   │   ├─ Hooks::before_routes(&ctx) gives the router to start from
   │   ├─ Hooks::routes(&mut routes) draws the app's routes into a RouteSet
   │   ├─ Hooks::middleware(&mut stack) edits the default middleware stack
   │   ├─ Hooks::after_routes(router, &ctx)
   │   └─ after_routes() on each Initializer
   ▼
start::<App>(boot, params, ..)     → spawns the scheduler if requested, prints the banner,
                                      calls Hooks::serve(...), which binds the socket
```

Each `Hooks` method in that chain has a sensible default (see the reference for the exact signatures and defaults) — a minimal `App` only needs to implement `app_name` and `routes`; one with tables of its own also lists its `migrations`. Everything else — logging setup, config loading, the middleware stack, initializer wiring — is a provided method you override only when you need to change it.

### `StartMode`: what actually runs in this process

`boot()` receives a `StartMode` that determines which of the app's subsystems are live in *this* process:

| Mode | Server | Worker | Scheduler |
|---|---|---|---|
| `ServerOnly` | yes | no | no |
| `ServerAndWorker` | yes | yes (same process) | no |
| `ServerAndScheduler` | yes | no | yes |
| `WorkerOnly { tags }` | no | yes, filtered by tag | no |
| `WorkerAndScheduler { tags }` | no | yes, filtered by tag | yes |
| `All` | yes | yes | yes, if a job is scheduled |

`StartMode` exists because "the web server" and "the thing that drains the job queue" don't have to be the same OS process — in fact for anything beyond a single-dyno deployment you usually *want* them separate, so you can scale workers and the HTTP tier independently. `cargo loco start --worker`, `--server-and-worker`, `--scheduler`, and `--all` map directly onto these variants (`cargo loco start` alone is `ServerOnly`). The worker only actually runs if `workers.mode` in config is `BackgroundQueue` — see [The background-processing model](/docs/explanation/background-processing-model) for why.

### `AppContext` is assembled once, here

`create_context` is the one place `AppContext`'s eleven fields (`environment`, `db`, `queue_provider`, `config`, `mailer`, `storage`, `cache`, `shared_store`, `clock`, `routes`, `errors`) get their real values, before `Hooks::after_context` gets a final chance to post-process the struct (e.g. to stash a custom service into `shared_store`). Everything downstream — routing, middleware, handlers, background workers, tasks, the scheduler — receives the *same* `AppContext` value (it's cheaply `Clone`), which is why it's the natural place to reach for shared state. See [AppContext and dependency injection](/docs/explanation/appcontext-and-di) for the full story on that struct and its `shared_store` extensibility slot.

## Request handling: the onion

Boot has put your routes and the middleware stack into one real `axum::Router`. The diagram shows some of its layers. A request's journey through it looks like this:

```text
   inbound request
        │
        ▼
┌───────────────────────────────────────────┐
│ powered_by            (outermost — first) │
│  ┌────────────────────────────────────┐   │
│  │ fallback (non-prod)                │   │
│  │  ┌──────────────────────────────┐  │   │
│  │  │ request_id                   │  │   │
│  │  │  ┌────────────────────────┐  │  │   │
│  │  │  │ logger                 │  │  │   │
│  │  │  │  ┌──────────────────┐  │  │  │   │
│  │  │  │  │ … cors, etag,    │  │  │  │   │
│  │  │  │  │   compression …  │  │  │  │   │
│  │  │  │  │  ┌────────────┐  │  │  │  │   │
│  │  │  │  │  │limit_payload│  │  │  │  │   │
│  │  │  │  │  │ (innermost)│  │  │  │  │   │
│  │  │  │  │  │  ┌──────┐  │  │  │  │  │   │
│  │  │  │  │  │  │handler│  │  │  │  │  │   │
│  │  │  │  │  │  └──────┘  │  │  │  │  │   │
│  │  │  │  │  └────────────┘  │  │  │  │   │
│  │  │  │  └──────────────────┘  │  │  │   │
│  │  │  └────────────────────────┘  │  │   │
│  │  └──────────────────────────────┘  │   │
│  └────────────────────────────────────┘   │
└───────────────────────────────────────────┘
        │
        ▼
    response, unwinding back out the same layers
```

### The order is outermost first

The middleware stack is a list, outermost first, as `cargo loco middleware` prints it: `powered_by` at the top meets a request first, `limit_payload` at the bottom sits next to the routes. `request_id` is near the top because every request needs its ID as early as possible. (Axum's `Router::layer` makes each new layer the outermost one, so boot applies the list from the bottom up; you don't need to think about that when editing the stack.)

This matters practically whenever you call `layer(...)` in a scope to attach a `tower::Layer` to one group of routes, or edit the default stack in `Hooks::middleware` — get the direction backwards and a middleware that's supposed to run before authentication ends up running after it. The full ordered list, with each middleware's config key and default-enabled state, is in the [middleware catalog reference](/docs/reference/middleware); [Add middleware § 5](/docs/how-to/add-middleware#5-write-a-custom-middleware) shows how to hand-write a `tower::Layer` middleware of your own that participates in the same onion.

## Where this leaves the handler

By the time your handler runs, it's just a normal Axum handler function taking normal Axum extractors (`State<AppContext>`, `Json<T>`, `Path<T>`, and so on — nothing Loco-specific is required). The response side of the onion is symmetric: your `impl IntoResponse` (or Loco's `format::` helpers) produces a `Response`, which then unwinds back out through the same middleware stack in reverse, each layer getting a chance to post-process it (compression, headers, logging the outcome) before it leaves the process.

For the mechanics of how routes get their axum `Router<AppContext>` shape (`RouteSet`, resources, namespaces, scopes) see [Add a controller](/docs/how-to/add-controller); for how this whole model maps onto plain Axum concepts you already know, see [Coming from Axum](/docs/explanation/coming-from-axum).

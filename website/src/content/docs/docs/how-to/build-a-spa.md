---
title: Build a typed React SPA
description: "Use Loco's clientside mode: a Vite + React + TanStack Query frontend whose TypeScript types are generated from your Rust views by ts-rs, so a schema change breaks the frontend build instead of production."
sidebar:
  order: 18
---

**Goal:** build a single-page app against your Loco backend where the TypeScript types come from your Rust types — not from a hand-maintained copy that silently drifts.

This is what `loco new` produces when you pick **clientside** assets. If you already have an app, the layout below is what you need to add.

## 1. What you get

A clientside app is one Cargo project with a `frontend/` directory inside it:

```
myapp/
├── src/
│   ├── controllers/         # your JSON API
│   └── views/               # the wire types — the source of truth
├── frontend/
│   ├── package.json         # react 19, react-router, @tanstack/react-query
│   ├── vite.config.ts
│   └── src/
│       ├── main.tsx         # QueryClientProvider + RouterProvider
│       ├── routes.tsx       # the route table
│       ├── api/client.ts    # fetch wrapper: bearer token, error mapping
│       ├── pager.ts         # `Pager<T>`, what a list endpoint answers
│       ├── bindings/        # GENERATED TypeScript — never edit by hand
│       ├── auth/            # token storage, Login, password reset, RequireAuth
│       └── pages/
└── config/
```

Two directories carry the whole idea: **`src/views/`** holds Rust types, and **`frontend/src/bindings/`** holds their TypeScript equivalents, generated.

## 2. The type pipeline

A view is a plain Rust struct that derives [`ts_rs::TS`](https://docs.rs/ts-rs):

```rust
use ts_rs::TS;

#[derive(serde::Serialize, serde::Deserialize, TS)]
#[ts(export, export_to = "../frontend/src/bindings/")]
pub struct PostView {
    #[ts(type = "number")]
    pub id: i64,
    pub title: String,
    pub status: PostStatus,
    #[ts(type = "string")]
    pub price: Decimal,
    #[ts(type = "string | null")]
    pub published_at: Option<Timestamp>,
}
```

`#[ts(type = "...")]` is how you pin the wire shape of a type `ts-rs` can't infer on its own — `i64` is a JavaScript `number`, and a `Decimal` crosses the wire as a `string` so it doesn't lose precision.

Keep views separate from your models and convert at the edge:

```rust
impl PostView {
    pub fn new(post: &Post) -> Self {
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
            status: PostStatus::from(post.status.clone()),
            price: post.price,
            published_at: post.published_at,
        }
    }
}
```

`PostView::new` is the seam. Your database schema can change without changing your API, and when you *do* want the API to change, the compiler walks you through it.

### Regenerating the bindings

**`#[ts(export)]` generates a test.** The `.ts` files are written when you run:

```sh
cargo test
```

That is the whole command — there is no separate export step and no build script. Bindings are refreshed as a side effect of the test suite, which means CI regenerates them on every run and a stale binding shows up as a diff.

After changing a view, run `cargo test`, then rebuild the frontend. A field you removed in Rust is now a TypeScript compile error in every page that read it.

## 3. Scaffold a resource

With a `frontend/` present, `scaffold` is adaptive — it generates the backend *and* the frontend:

```sh
cargo loco generate scaffold post title:string content:text status:enum:draft,published
```

You get the usual model, migration, and controller, plus:

| File | What it is |
| --- | --- |
| `src/views/posts.rs` | `PostView` and its enums, all `#[ts(export)]` |
| `frontend/src/api/posts.ts` | typed TanStack Query hooks: `useListPosts`, `usePost`, `useCreatePost`, `useUpdatePost`, `useRemovePost` |
| `frontend/src/pages/posts/` | `List`, `Show`, `New`, `Edit`, and the `Form` the last two share |
| `frontend/src/routes.tsx` | imports and routes, injected at the `// scaffold:imports` and `// scaffold:routes` anchors |

Those two anchor comments must stay in `routes.tsx`. They are how the generator finds its place; if you delete them, the next scaffold fails with an explicit error rather than silently generating pages nothing routes to.

The generated hooks own their cache invalidation, so a create or delete refreshes the list without any wiring on your part:

```tsx
export function List() {
  const { data, isLoading, isError, error } = useListPosts();
  const removePost = useRemovePost();
  // ...
}
```

## 4. The development loop

Run the two servers side by side:

```sh
cargo loco start                 # :5150 — the API
# in a second terminal
cd frontend && pnpm install && pnpm dev   # :5173 — Vite, with HMR
```

Develop against **`http://localhost:5173`**. Vite proxies `/api` to the backend, so the browser sees one origin and there is no CORS to configure. The generated config reads the backend's port from `PORT`, as the app does; with the default it comes down to:

```ts
// frontend/vite.config.ts
server: { port: 5173, proxy: { '/api': 'http://localhost:5150' } }
```

## 5. Ship it

Build the frontend, then start the app:

```sh
(cd frontend && pnpm build)      # writes frontend/dist/
cargo loco start                 # in the app's folder, where config/ is
```

Loco serves the bundle through the `spa` middleware, already configured for you:

```yaml
server:
  middlewares:
    fallback:
      enable: false
    spa:
      enable: true
      must_exist: true
      uri: "/"
      path: "frontend/dist"
```

A request for `/posts/42` matches no route and no file, so `index.html` is served and React Router takes over — client-side routing survives a hard refresh. A request for a file that is not there, such as an old `/assets/index-1a2b3c.js`, is a plain `404` instead of HTML.

Vite puts a content hash in the name of every file it builds into `assets/`, so `spa` sends `Cache-Control: public, max-age=31536000, immutable` for those and `no-cache` for `index.html` and the files copied from `public/`: browsers keep the bundle until a new build changes its name, and always pick up the new `index.html` that points at it. See [Serve a single-page app](/docs/how-to/serve-assets#4-serve-a-single-page-app-spa) for every key, including mounting the app under a path such as `/app`.

:::caution
`must_exist: true` means the app **refuses to start until `frontend/dist/index.html` exists**. `loco new` writes a placeholder page there, so a new app starts and shows a note to build the frontend. `dist/` is not in git: in a fresh clone `cargo loco start` fails before your code runs — that is not a broken app, it is the missing frontend build. Run `pnpm build` once first. The same applies in your Dockerfile: build the frontend before starting the binary. `config/test.yaml` sets `must_exist: false`, because `cargo test` comes before the build: it writes the types the frontend imports. Anywhere else, you can set `must_exist: false` and accept 404s until you do.
:::

`spa` reads `frontend/dist` from disk at runtime, also with the [`embedded-assets`](/docs/how-to/serve-assets#6-embed-assets-into-the-binary-with-embedded-assets) feature, so ship the folder next to the binary; the `Dockerfile` that `loco new` writes builds and copies it.

## 6. Authentication

`frontend/src/api/client.ts` attaches the JWT to every request and handles expiry centrally:

```ts
const token = getToken();
if (token) {
  headers["Authorization"] = `Bearer ${token}`;
}
// ...
if (res.status === 401 && !isSignIn) {
  clearToken();
  window.location.href = "/login";
}
```

Route protection is one component — `RequireAuth` renders an `<Outlet />` when a token is present and redirects otherwise:

```tsx
export function RequireAuth() {
  if (getToken() === null) {
    return <Navigate to="/login" replace />;
  }
  return <Outlet />;
}
```

Scaffolded routes are injected **inside** the `RequireAuth` branch of the route table, matching the backend: generated controllers require a signed-in user. See [JWT authentication](/docs/how-to/jwt-auth) for the server side.

The generated token store uses `localStorage`. That is the simplest thing that works for a getting-started app; if XSS-resistant storage matters for your threat model, move the token to an httpOnly cookie and switch the server to the cookie JWT location — see [JWT locations](/docs/how-to/jwt-locations).

## 7. A complete example

[`examples/reference_spa`](https://github.com/loco-rs/loco/tree/master/examples/reference_spa) in the Loco repository is a full working app built exactly this way — views with enums and decimals, generated bindings, typed hooks, and the four pages of a resource. CI builds it and runs its tests.

## Related

- [Build an Inertia app](/docs/how-to/build-an-inertia-app) — React pages without a JSON API
- [Serve static & SPA assets](/docs/how-to/serve-assets) — the static middleware in full
- [Add a controller](/docs/how-to/add-controller) — the API the SPA calls
- [Use the generators](/docs/how-to/use-generators) — every generator and flag
- [Deploy](/docs/how-to/deploy) — remember to build the frontend in your pipeline

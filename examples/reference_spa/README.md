# reference_spa — a React SPA typed against its Loco API

A React SPA whose types come from the Rust backend through `ts-rs`, without OpenAPI: typed
views in Rust, TypeScript bindings generated from them, and Query hooks and pages that use
the bindings.

It is what the generators write:

```bash
loco new -n reference_spa --db sqlite --bg async --assets clientside
cargo loco generate scaffold post title:string! content:text! \
  status:enum:draft,published,archived! price:decimal_len:16:4! published_at:tstz
```

Written by hand on top of that: the `status` filter of the list (`Post::listed`, `ListPosts`)
with the tests of the list, and the `postgres` driver. Left out are the copies of the agent
skill, the Dockerfile and `bin/`.

## Stack
- **Backend:** Loco/axum JSON API under `/api`; loco-orm (`loco_rs::orm`); JWT auth, where
  each token names a row in `sessions` and signing out deletes it.
- **Typed contract:** Rust view types (`src/views/`) `#[derive(ts_rs::TS)]` → committed TS bindings in
  `frontend/src/bindings/`. No OpenAPI; the view *is* the source of truth for both sides.
- **Frontend:** Vite + React 19 + react-router v8 + TanStack Query v5 (`frontend/`). A typed fetch
  client (`src/api/client.ts`) + Query hooks (`src/api/posts.ts`) consume the bindings.

## Run

### Dev (two processes)
```bash
# terminal 1 — backend on :5150
cargo run --bin reference_spa-cli -- start
# terminal 2 — Vite dev server on :5173 (proxies /api -> :5150)
cd frontend && pnpm install && pnpm dev
```
Open http://localhost:5173. Make a user with `cargo loco task user:create email:ann@example.com password:-`, then log in.

### Prod (single origin, one binary)
```bash
cd frontend && pnpm build      # -> frontend/dist
cd .. && cargo run --bin reference_spa-cli -- start
```
Loco serves the built SPA at `/` (with SPA fallback) and the API at `/api` on :5150.

### Regenerate TS bindings after changing a view
```bash
cargo test --lib export_bindings   # rewrites frontend/src/bindings/*.ts
```
Bindings are committed to VCS so the frontend typechecks without a Rust build; CI should assert
regeneration produces no diff.

## Type conventions
| Rust | TS | how |
|---|---|---|
| `i64` (ids/FKs) | `number` | `#[ts(type = "number")]` |
| `Decimal` | `string` | `#[ts(type = "string")]` |
| `Timestamp` | `string` | `#[ts(type = "string")]` |
| `Option<Timestamp>` | `string \| null` | `#[ts(type = "string \| null")]` (ts-rs replaces the type verbatim) |
| enum (serde snake_case) | string-literal union | derived |
| `Pager<T>` (the framework's list envelope) | real TS generic | written by hand in `frontend/src/pager.ts` |

## What the generator emits

**Emitted once per app (`loco new`):**
- `frontend/` scaffold (Vite config with `/api` proxy + `dist` outDir, router, `QueryClientProvider`).
- `frontend/src/api/client.ts` (typed fetch: Bearer, 204, 401→login, `ApiClientError`) and
  `frontend/src/pager.ts` (`Pager<T>`).
- `frontend/src/auth/` (`token.ts`, `Login.tsx`, `ForgotPassword.tsx`, `ResetPassword.tsx`, `RequireAuth.tsx`).
- `src/views/common.rs` (`ApiError`), the bindings export step, `pub mod views;`.

**Emitted per resource (`generate scaffold <Name> <fields>`):**
- `src/views/<name>.rs` — `<Name>View` with `#[derive(TS)]` + the convention attributes above +
  `<Name>View::new(&model)` (one column decision drives the migration column, the model field, the view field,
  the `ts(type=…)` override, and the form input).
- `src/controllers/<name>.rs` — JSON CRUD returning the view shapes. The routes are behind
  `RequireAuthentication`, and `Record<T>` answers 404 for a missing row.
- `frontend/src/api/<name>.ts` — TanStack Query hooks (list/detail/create/update/remove + keys).
- `frontend/src/pages/<name>/` — List/Show/New/Edit and their form, typed by the bindings.

**Generator watch-outs:** ts-rs `export_to` is relative to the `./bindings` default base
(pin `TS_RS_EXPORT_DIR`); `Option<T>` type overrides must include `| null` explicitly.

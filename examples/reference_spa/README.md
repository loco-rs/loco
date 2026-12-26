# reference_spa — reference stack (Loco 1.0 flagship frontend)

This app is the **reference** for Loco 1.0's flagship frontend: a **React SPA typed against
the Rust backend via `ts-rs`** (no OpenAPI). It is the shape the scaffold generator
reproduces: typed views in Rust, TypeScript bindings generated from them, and
Query hooks and pages that consume the bindings.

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
Open http://localhost:5173. Register a user (`POST /api/auth/register`), then log in.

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
| `DateTimeWithTimeZone` | `string` | `#[ts(type = "string")]` |
| `Option<DateTime…>` | `string \| null` | `#[ts(type = "string \| null")]` (ts-rs replaces the type verbatim) |
| enum (serde snake_case) | string-literal union | derived |
| `Pager<T>` (the framework's list envelope) | real TS generic | written by hand in `frontend/src/pager.ts` |

## What the generator emits

**Emitted once per app (`loco new`):**
- `frontend/` scaffold (Vite config with `/api` proxy + `dist` outDir, router, `QueryClientProvider`).
- `frontend/src/api/client.ts` (typed fetch: Bearer, 204, 401→login, `ApiClientError`) and
  `frontend/src/pager.ts` (`Pager<T>`).
- `frontend/src/auth/` (`token.ts`, `Login.tsx`, `RequireAuth.tsx`).
- `src/views/common.rs` (`ApiError`), the bindings export step, `pub mod views;`.

**Emitted per resource (`generate scaffold <Name> <fields>`):**
- `src/views/<name>.rs` — `<Name>View` with `#[derive(TS)]` + the convention attributes above +
  `<Name>View::new(&model)` (one column decision drives the migration column, the entity type, the view field,
  the `ts(type=…)` override, and the form input).
- `src/controllers/<name>.rs` — JSON CRUD returning the view shapes. `CurrentUser<User>`
  refuses a signed-out caller, `Record<T>` answers 404 for a missing row.
- `frontend/src/api/<name>.ts` — TanStack Query hooks (list/detail/create/update/remove + keys).
- `frontend/src/pages/<name>/` — List/Show/New/Edit typed by the bindings.

**Generator watch-outs:** ts-rs `export_to` is relative to the `./bindings` default base
(pin `TS_RS_EXPORT_DIR`); `Option<T>` type overrides must include `| null` explicitly.

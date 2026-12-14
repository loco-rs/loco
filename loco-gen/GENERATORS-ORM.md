# Generators on loco-orm

`cargo loco generate …` writes loco-orm code. The column DSL is unchanged
(`title:string!`, `author:references`, `kind:string^`, …). Generators only
write source files and wire them in; **nothing regenerates entities and no
subprocess is spawned** (no `sea-orm-cli`, no `cargo loco db entities`).

Anchors the generators inject at: `// inject-above (do not remove this comment)`
in `src/migrations/mod.rs`; the usual `mod`/route/worker/task registration
points in `src/models/mod.rs`, `src/controllers/mod.rs`, `src/app.rs`, …

## What each generator writes

| Generator | Files written / injected |
|---|---|
| `model <name> <cols…>` | `src/migrations/m<ts>_<name>.rs` (+ registers it in `src/migrations/mod.rs`); `src/models/<plural>.rs` with a `#[model]` struct — typed columns, `#[validate(...)]` where the DSL implies it (`!` ⇒ presence, `^` ⇒ unique), `#[belongs_to(...)]` per `references` column and the matching `#[has_many(...)]` injected into the target model; `src/models/mod.rs`; `tests/models/<plural>.rs` (+ `tests/models/mod.rs`) |
| `migration <Name> <cols…>` | `src/migrations/m<ts>_<name>.rs`, registered in `src/migrations/mod.rs`. The name picks the template: `Add…To…` (add columns), `Remove…From…`, `Rename…`, `Create…Join…` (join table), `…References…`; anything else is an empty `change`. |
| `scaffold <name> <cols…>` | everything `model` writes, plus `src/controllers/<plural>.rs` (JWT-protected unless `--no-auth`), `src/dtos/<plural>.rs` (request/response DTOs — entities never go on the wire), and registration in `src/controllers/mod.rs`, `src/dtos/mod.rs` and `src/app.rs`. With a client-side frontend it also writes the SPA pages and API client. |
| `controller <name> <actions…>` | `src/controllers/<name>.rs`, registered in `src/controllers/mod.rs` and `src/app.rs`; a request test. |
| `worker`, `task`, `mailer`, `scheduler`, `data`, `notifier`, `oauth`, `deployment` | unchanged — they never touched the ORM. |

Column mapping: `references` ⇒ an explicit `Id<Target>` field plus
`#[belongs_to]`; `enum` columns ⇒ `#[db_enum]` types namespaced
`<Model><Column>` (scaffold DTOs get their own enum with `From` impls).

## What it no longer does

- No `src/models/_entities/*` — the model file *is* the definition; nothing is
  regenerated after a migration.
- No `migration/` crate and no `Migrator`; migrations live in `src/migrations/`
  and are listed by `loco_rs::orm::migrations!`.
- No `sea-orm-cli`, no `cargo loco db entities`, no post-generate `db migrate`
  / `db entities` subprocess. Run `cargo loco db migrate` yourself.
- No `ActiveModelBehavior` / `validator` boilerplate; validations are
  attributes on the model.
- No SeaORM-era fixtures (`tests/db.rs`, snapshot DB dumps) in loco-gen's tests.

## Availability today

The `generate model|migration|scaffold` subcommands in `loco_rs`'s CLI are gated
on the `with-db` feature. Until that gate also covers the `orm` feature, drive
the generators with the example binary:

```sh
cargo run --manifest-path <loco>/loco-gen/Cargo.toml --features with-db \
  --example generate -- scaffold posts title:string! user:references --app-name <app>
```

`loco-new/e2e-orm.sh` does exactly this for every starter × database.

# Generators on loco-orm

`cargo loco generate …` writes loco-orm code. The column DSL is unchanged
(`title:string!`, `author:references`, `kind:string^`, …). Generators only
write source files and wire them in; **nothing regenerates entities and no
subprocess is spawned** (no `sea-orm-cli`, no `cargo loco db entities`).

The places generated code is added to (`fn draw` in `src/routes.rs`, `Hooks` in
`src/app.rs`, the `migrations!(..)` list) are found by parsing the file, so its
layout does not matter and no marker comment is needed. A `Hooks` method or a
module folder the app does not have yet is added. Everything is worked out
before the first write, and a changed file has to parse: a generator writes all
of its files or none.

## What each generator writes

| Generator | Files written / injected |
|---|---|
| `model <name> <cols…>` | `src/migrations/m<ts>_<name>.rs` (+ registers it in `src/migrations/mod.rs`); `src/models/<plural>.rs` with a `#[model]` struct — typed columns, `#[validate(...)]` where the DSL implies it (`!` ⇒ presence, `^` ⇒ unique), `#[belongs_to(...)]` per `references` column and the matching `#[has_many(...)]` injected into the target model; `src/models/mod.rs`; `tests/models/<plural>.rs` (+ `tests/models/mod.rs`) |
| `migration <Name> <cols…>` | `src/migrations/m<ts>_<name>.rs`, registered in `src/migrations/mod.rs`. The name picks the template: `Add…To…` (add columns), `Remove…From…`, `Rename…`, `Create…Join…` (join table), `…References…`; anything else is an empty `change`. |
| `scaffold <name> <cols…>` | everything `model` writes, plus `src/controllers/<plural>.rs` (JWT-protected unless `--no-auth`), `src/views/<plural>.rs` (the `<Model>View` response struct — entities never go on the wire), and registration in `src/controllers/mod.rs`, `src/views/mod.rs` and `src/app.rs`. With a client-side frontend it also writes the SPA pages and API client. |
| `controller <name> <actions…>` | `src/controllers/<name>.rs`, registered in `src/controllers/mod.rs` and `src/app.rs`; a request test. |
| `worker`, `task`, `mailer`, `scheduler`, `data`, `notifier`, `oauth`, `deployment` | unchanged — they never touched the ORM. |

Column mapping: `references` ⇒ an explicit `Id<Target>` field plus
`#[belongs_to]`; `enum` columns ⇒ `#[db_enum]` types namespaced
`<Model><Column>` (scaffold views get their own enum with `From` impls).

### Behaviour worth knowing

- **References point at a model that exists.** `post` + `author:references`
  looks for `src/models/author.rs`; if it is missing the generator stops with
  an error naming the fix instead of writing `use super::author::Author`.
  When the relation is not called like the target, name the table, Rails'
  `foreign_key: {to_table: ..}`: `author:references{to_table=users}` gives
  `#[belongs_to(author: User, foreign_key = author_id)]`, `author_id` in the
  migration pointing at `users`, and a `has_many(posts, foreign_key = author_id)`
  on `User`. It composes with the other spellings: `references?` (nullable),
  `references:admin_id{to_table=users}` (custom key).
- **Timestamps** are the model attribute, `#[model(crate = loco_rs::orm, timestamps)]`,
  not two spelled-out fields; the migration has `t.timestamps()`. (`--without-tz`
  drops both.)
- **Counters.** An integer column named `*_count` (`comments_count:int`) is
  `NOT NULL DEFAULT 0` (`.default(0)`) with `#[column(default)]` on the model, so
  creating a row need not set it. `int` is 64-bit (`i64`) in the column DSL.
  Point a `belongs_to` at it by hand: `#[belongs_to(post: Post, counter_cache = comments_count)]`.
- **Join tables.** `migration CreateJoinTablePostsAndTags` writes
  `create_join_table` with a unique `(post_id, tag_id)` index and no timestamps,
  like Rails. The table is named by loco-orm (`posts_tags`). The model side is
  one hand-written line each: `#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]`.
  `dependent = delete` on a `has_many` and `counter_cache` on a `belongs_to` are
  also one-line edits to the generated attribute.
- **Controllers** are REST by action name: `index` is always generated (naming
  it again is harmless); `show` ⇒ `GET /api/<plural>/{id}`, `create` ⇒ `POST /api/<plural>`,
  `update` ⇒ `PUT /api/<plural>/{id}`, `delete`/`destroy` ⇒ `DELETE /api/<plural>/{id}`.
  Any other name is a custom `GET /api/<plural>/<action>`. The generated request
  test hits the same routes.
- **Scaffold wiring.** The scaffold creates `src/views/mod.rs` and `pub mod views;`
  in `src/lib.rs` when the app has none, then registers the new view there.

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

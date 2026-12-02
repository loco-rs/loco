# When the compiler is angry

A map from symptom to cause. Loco's failure modes are narrow and repetitive —
almost every compile error you will hit in a Loco app is one of the entries
below. Look here before you start changing code, because the wrong guess costs
several turns and the error messages point away from the real cause.

---

## The stop rule

**If you have made three attempts at the same error and it has not moved, the
cause is not what you think it is.** Stop editing. Do one of these instead:

1. Re-read the exact error text, including the `help:` line — Rust frequently
   prints the fix and it gets skipped.
2. Check `api-index.md` / `sea-orm-index.md` for the symbol you are calling. If
   it is not there, it does not exist, and no amount of editing will help.
3. Read the working example in the starter app (`starter-app.md` has the map).

Repeatedly re-editing the same call is the single largest waste of turns in a
Loco session, and it is nearly always one of the two causes below: a missing
trait import, or a method that does not exist.

---

## 1. Sea-ORM: "no method named X found" — a trait is not in scope

**By far the most common Loco compile error.** Sea-ORM's query surface is
almost entirely trait methods, so the method you want lives on a trait, not on
the type it appears to belong to. If the trait is not imported, the method is
invisible and the error claims it does not exist.

```
error[E0599]: no method named `load_many` found for struct `Vec<posts::Model>`
help: trait `LoaderTrait` which provides `load_many` is implemented but not in scope
  1 + use sea_orm::LoaderTrait;
```

**The `help:` line is the fix. Read it.** Rust names the missing trait; add
that import rather than changing the call.

`loco_rs::prelude::*` re-exports every Sea-ORM trait needed to write a query,
so in practice you should not hit this while filtering, ordering, paginating,
or building conditions:

| In the prelude — no import needed | Import explicitly |
|---|---|
| `ColumnTrait`, `EntityTrait`, `ModelTrait` | `RelationTrait`, `JoinType` — joins |
| `ActiveModelTrait`, `ActiveModelBehavior`, `IntoActiveModel` | `LoaderTrait` — eager loading related rows |
| `QueryFilter` — `.filter()` | `FromQueryResult` — custom row structs |
| `QueryOrder`, `Order` — `.order_by*()` | `IntoCondition` |
| `QuerySelect` — `.limit()`, `.offset()`, `.column()` | `Iterable` — enumerating `Column` |
| `PaginatorTrait` — `.paginate()`, `.count()` | `ExprTrait` — see below |
| `Condition`, `Expr` | |
| `ConnectionTrait`, `TransactionTrait` | |
| `Set`, `ActiveValue`, `DbErr`, `DatabaseConnection` | |

If a query-building method is missing, check the spelling against
`sea-orm-index.md` before adding an import — the prelude almost certainly
already has the trait.

**Generated model files are the exception: they do not import the Loco
prelude.** `src/models/<name>.rs` (written by `cargo loco db entities`) starts
with `use sea_orm::entity::prelude::*;`, and Sea-ORM's entity prelude is much
narrower. Code you add to that file's `impl Model` / `impl ActiveModel` /
`impl Entity` blocks hits this:

```
error[E0599]: no method named `into_active_model` found for struct `_entities::repos::Model`
```

| Missing from `sea_orm::entity::prelude` | Add to the model file |
|---|---|
| `IntoActiveModel` — `.into_active_model()` | `use sea_orm::IntoActiveModel;` |
| `QueryOrder` / `QuerySelect` — `.order_by_*()`, `.limit()` | `use sea_orm::{QueryOrder, QuerySelect};` |
| `TransactionTrait` — `.begin()` | `use sea_orm::TransactionTrait;` |
| `Set` (bare) | `use sea_orm::ActiveValue::Set;` |

Import only what the file uses (an unused import is a warning, and generated
apps are kept warning-free). The same applies to a test file that does not glob
`loco_rs::prelude::*`: `Entity::find()` without `EntityTrait` in scope fails as
"`Entity` is not an iterator" (E0599), because `find` then resolves to
`Iterator::find`. Add `use loco_rs::prelude::*;` or `use sea_orm::EntityTrait;`.

**`ExprTrait` is the one exception, and do not glob it into a module.** It is
`impl<T> ExprTrait for T`, so `use sea_orm::ExprTrait;` at the top of a file
reaches every value in it: `n.max(1)` stops compiling, and `n.eq(&3)` quietly
returns an `Expr` instead of a `bool` because its receiver is `self` where
`PartialEq::eq` takes `&self`. If you genuinely need it, import it inside the
one function that does. Usually you do not — see the next section.

## 2. You are building an expression when you want a query

Reaching for `Expr::` usually means you have gone one layer too low. Loco ships
a condition builder and Sea-ORM puts the comparisons on the column:

```rust no-syntax-check="expression fragments, shown side by side to contrast layers"
// wrong layer — sea-query expression building
Expr::expr(Func::lower(Expr::col(users::Column::Name))).like(&pattern)

// right — the column's own comparison methods
users::Column::Name.contains(&pattern)      // case-insensitive LIKE %..%
users::Column::Email.eq(&email)
users::Column::Name.starts_with(&prefix)

// or Loco's condition builder, which is what the framework's own models use
model::query::condition().eq(users::Column::Email, email).build()
```

`ColumnTrait` (in the prelude) carries `eq`, `ne`, `gt`, `lt`, `gte`, `lte`,
`like`, `contains`, `starts_with`, `ends_with`, `is_in`, `is_null`, `between`.
Check `sea-orm-index.md` before using anything else.

## 3. "the trait bound ... is not satisfied" on a handler — add `#[debug_handler]`

Axum reports handler signature problems as an unreadable trait-bound wall that
names none of the offending types.

```rust no-syntax-check="a handler signature, deliberately without its body"
#[debug_handler]                    // <- this, always, on every handler
async fn show(State(ctx): State<AppContext>, Path(id): Path<i32>) -> Result<Response> {
```

`debug_handler` is in `loco_rs::prelude`. With it, the error names the actual
problem. Without it you are guessing. The usual underlying causes:

- an extractor that is not last when it consumes the body (`Json<T>`,
  `Form<T>`, `Multipart` must come **last** in the argument list)
- a return type that is not `Result<Response>`
- a parameter type that is not an extractor at all

## 4. "the router state is not inferred" / state type mismatch

Every handler in a `Routes` must take `State(ctx): State<AppContext>` — even
handlers that do not use `ctx`. Axum infers the router's state type from the
handlers; one handler without it and the whole router fails to type-check, with
an error that points at the router rather than the handler.

## 5. "only traits defined in the current crate can be implemented for types defined outside of the crate" (E0117)

You wrote `impl From<SomeLocoType<T>> for YourType` where `YourType` is a type
alias for a foreign type. An alias is not a new type; it is the foreign type.

Define a real struct in `src/views/`, or write a free function that constructs
the response instead of a `From` impl.

## 6. `?` cannot convert `loco_rs::Error` into `ModelError`

```
error[E0277]: `?` couldn't convert the error to `ModelError`
    the trait `From<loco_rs::Error>` is not implemented for `ModelError`
```

Model methods conventionally return `ModelResult<T>`, and the conversion only
goes one way: `Error: From<ModelError>`, never the reverse. So the moment a
model method calls a *framework* helper that returns `loco_rs::Result` — the
pagination helpers are the usual case — `?` stops working.

```rust no-syntax-check="two signatures contrasted; `..` stands in for the argument list"
// does not compile: query::paginate returns Result, the method promises ModelResult
pub async fn search(..) -> ModelResult<query::PageResponse<Self>> {
    Ok(query::paginate(db, Entity::find(), Some(cond), pagination).await?)
}

// right: return the same Result the helper does
pub async fn search(..) -> Result<query::PageResponse<Self>> {
```

`ModelResult` is for methods whose failures are model failures — not found,
already exists, validation. A method that is mostly a call into the framework
should return `Result` and let the caller's `?` do the rest.

**Do not over-apply that.** It is a narrow escape hatch for the framework
helpers, not a new convention:

- A method that only calls **Sea-ORM** — `count`, `find`, `insert` — keeps
  `ModelResult`. `DbErr` converts into `ModelError` cleanly, so `?` works and
  nothing forced your hand.
- A model method takes **`&DatabaseConnection`, never `&AppContext`**. Every
  finder in the starter app does. Reaching for `&ctx` to dodge a signature
  problem drags the queue, mailer, storage, and cache into the model layer to
  run one query.

The only thing that justifies widening a model method's return type is a call
into a framework helper that returns `Result` and has no `ModelError` form.

## 7. Your model does not have the field you just added

You ran `cargo loco generate model` or `generate migration` and the field is
missing from the entity.

```sh
cargo loco db migrate      # apply the migration to the database
cargo loco db entities     # regenerate _entities/ FROM the database
```

`src/models/_entities/` is derived from the live schema, not from the migration
file. Until both commands run, the field does not exist in Rust. Editing
`_entities/` by hand to add it will appear to work and be destroyed on the next
regeneration.

## 8. A private module path that looks public

`api-index.md` is generated from rustdoc and lists real symbols, but a path that
appears in documentation is not necessarily importable. If an import fails with
"module is private", the type is re-exported somewhere else — usually the
prelude or the parent module. Import it from `loco_rs::prelude::*` or from the
parent, not from the definition path.

## 9. The endpoint compiles, and 404s

It is not wired. `cargo loco routes` lists what is actually served; if your path
is not there, the controller's `routes()` was never registered in `src/app.rs`.

This is what generating instead of hand-writing prevents. The fix is not to add
the registration by hand — it is to check why the generator did not run.

The same failure shape applies to workers (never registered in `connect_workers`,
so `perform_later` goes nowhere) and tasks (absent from `cargo loco task --list`).

`cargo loco doctor --wiring` finds all of these at once: a file under
`src/controllers`, `src/workers` or `src/tasks` that is not declared in its
`mod.rs`, or a worker, task or controller that is declared but never registered
in `src/app.rs`. Each finding prints the line to add. Run it from the project
root.

## 10. Raw SQL: "expected `&_`, found `Statement`" (E0308), then "`Statement: StatementBuilder` is not satisfied" (E0277)

```
error[E0308]: mismatched types
    expected `&_`, found `Statement`
error[E0277]: the trait bound `Statement: StatementBuilder` is not satisfied
```

In Sea-ORM 2, `ConnectionTrait::execute`, `query_all` and `query_one` take
`&impl StatementBuilder`: a query builder (`Query::select()`, an entity
`Select`), not a raw `Statement`. Adding `&` fixes the first error and produces
the second. Raw SQL has its own methods, which take the `Statement` by value:

```rust no-syntax-check="call fragments side by side; db is any ConnectionTrait"
let stmt = Statement::from_sql_and_values(
    db.get_database_backend(),
    "UPDATE jobs SET status = $1 WHERE id = $2",
    [status.into(), id.into()],
);
db.execute_raw(stmt).await?;                 // not execute(stmt)
let rows = db.query_all_raw(stmt).await?;    // not query_all(stmt)
let row = db.query_one_raw(stmt).await?;     // not query_one(stmt)
```

`sea-orm-index.md` lists all of them under `ConnectionTrait`; read it before
guessing a second time.

---

## 11. "`X` does not implement `Trait`" with a Loco message

Loco annotates the traits an app type is expected to implement, so the
compiler's message already names the fix. The message and the fix agree with
this table:

| Compiler says | Fix |
|---|---|
| `X` does not implement `Hooks` | one `impl Hooks for App` in `src/app.rs`; pass that type to `create_app` |
| `X` does not implement `Initializer` | implement it, return it from `Hooks::initializers` |
| `X` is not a `BackgroundWorker<Args>` | `cargo loco generate worker <name>`; args are `Serialize + DeserializeOwned + Send + Sync + 'static` |
| the trait bound `Args: Serialize` is not satisfied (on a `BackgroundWorker<Args>` impl) | `#[derive(Serialize, Deserialize)]` on the args type |
| `X` does not implement `Task` | `cargo loco generate task <name>`, register in `Hooks::register_tasks` |
| `X` does not implement `Authenticable` | implement `find_by_api_key` / `find_by_claims_key` on the user model |
| `X` does not implement `SessionUser` | implement `find_by_session_id` on the user model |
| the trait bound `X: Validate` is not satisfied (inside `Valid<..>`) | `#[derive(Validate)]` on the type inside `Valid<Json<T>>` / `Valid<Form<T>>` / `Valid<Query<T>>` |
| `X` has no database-backed rules: it does not implement `ValidateWith` | no database rules: use `Valid<..>` instead of `ValidWith<..>`. Otherwise `impl ValidateWith for X` (`recipes/endpoint.md`, "Rules that need the database") |
| `X` cannot be wrapped in `Valid` / `ValidWith` (`ValidPayload`) | `Valid` wraps `Json<T>`, `Form<T>` or `Query<T>`, not the bare type |
| use of deprecated `JsonValidate` / `FormValidate` / `QueryValidate` (a warning) | `Valid<Json<T>>` / `Valid<Form<T>>` / `Valid<Query<T>>` |
| `X` does not implement `Validatable` | implement `validator()` returning a boxed `Validate` value |
| `X` does not implement `Mailer` / `Notifier` / `ViewRenderer` / `TenantEntity` / `WebhookSource` / `OAuthHandler` | implement the trait; the `note:` line says where it plugs in |

The axum "handler does not implement `Handler`" family cannot be annotated by
Loco (the trait is foreign): put `#[debug_handler]` on the handler, see section 3.

## 12. Boot fails: "config/<env>.yaml references environment variables that are not set"

`Error::MissingEnvVars`. Every `get_env(name="X")` without a `default=` whose
variable is unset is listed, all at once. Do not chase them one by one and do
not add `std::env::var` fallbacks: export them, add them to `.env` /
`.env.<env>.local` (not read in production unless `LOCO_DOTENV=1`), or give the
`get_env` a `default=`. `cargo loco doctor` shows which `.env` files were loaded.

## 13. "conflicting implementations of trait `From<MyError>` for type `loco_rs::Error`" (E0119)

`MyError` implements `HttpError` **and** you also wrote
`impl From<MyError> for loco_rs::Error`. `HttpError` already provides that
conversion (it is what makes `?` work). Delete the hand-written `From` impl
and put the status in `HttpError::status` (and the word in `code`) instead.
If the error is not yours to change, wrap it in a local enum.

## 14. `path(..)` / `url_for(..)` returns an error, or the boot fails with "route conflicts"

All of these are runtime `Err`s (or one boot error) with the cause in the text:

| Message | Cause and fix |
|---|---|
| `no route for handler ...` | The handler is routed with `.add(uri, get(handler))`, which erases it, or it is not routed at all. Register it with a verb method: `.get(uri, handler)`. `cargo loco routes` shows `-` for routes it cannot name. |
| `handler ... is routed at N paths` | The same handler answers several paths. Use `ctx.routes.path_at("<pattern>", params)`. |
| `no route handler named ...` / `names N handlers` (Tera) | `to=` matched nothing, or more than one handler. Write more of the path: `to='admin::posts::show'`. |
| `route ... has N parameters` / `has no ... parameter` / `needs a value for ...` / `the value for ... is empty` | The params do not match the `{..}` of the route. With several params pass `[(name, value), ..]`. An empty value (an unset `Option` unwrapped to `""`) is refused rather than linked. |
| `the route table is empty: it is filled at boot` | The context was not booted: it was made with `AppContext::builder` (set `.routes(..)`), or the call is inside `Hooks::routes` / `Hooks::after_context`, which run before the table is filled. Every booted process (server, worker, task, seed, scheduler) has a filled table. |
| `path() reads the route table of the request being served` | The free `path()` ran outside a request (a worker, a task, a mailer): use `ctx.path` / `ctx.url_for`. |
| `` has an empty, `.` or `..` path segment `` | A param value of `.` or `..` (or such a segment inside a `{*rest}` value) would be resolved away by the browser and link to another route. Validate the value before linking to it. |
| boot: `route conflicts (N): ...` | Every conflict is listed. Two controllers route the same method and path, two patterns overlap (`/{id}` vs `/{slug}`), or a segment uses the axum 0.7 syntax (`/:id`, `/*rest`; write `/{id}`, `/{*rest}`). Fix them all in one pass; `cargo loco routes` prints the same list without booting. |

A *compile* error at a `path(posts::show, ..)` call is the feature working:
the handler was renamed, removed, or is private to its module (make it
`pub`). "the trait `PathParams` is not implemented" means the params value is
not one of the accepted shapes (see `recipes/endpoint.md`, "Building URLs").

## Failures that are not your code

Rule these out before debugging a generated app — all of them produce errors
that look like defects in what you wrote:

| Symptom | Cause |
|---|---|
| A fresh app fails to compile with type errors | The installed `loco` CLI is older than the `loco-rs` version being depended on |
| DB tests fail with a socket/connection error | No database reachable. `cargo loco doctor` says so directly. |
| Build dies with `killed` / `stopped` and no error | Out of memory. Rebuild with fewer jobs. |
| `couldn't read .../out/bindgen.rs: No such file` | A previous build was killed mid-compile, leaving a partial target directory |

`cargo loco doctor` checks the environment ones in a single command. Run it
before assuming the code is wrong.

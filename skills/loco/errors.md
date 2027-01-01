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
2. Check `api-index.md` / `orm-index.md` for the symbol you are calling. If
   it is not there, it does not exist, and no amount of editing will help.
3. Read the working example in the starter app (`starter-app.md` has the map).

Repeatedly re-editing the same call is the single largest waste of turns in a
Loco session, and it is nearly always the first cause below: a method that
exists under another name.

---

## 1. "no method named X found" — the Rails or SQL name, not loco-orm's

**By far the most common Loco compile error.** loco-orm follows Rails, but a
handful of names differ from what Rails, SQL, or another Rust ORM would suggest,
and a guessed name fails as "no method named X". Check this table, then
`orm-index.md`, before rewriting the call:

| You wrote | loco-orm spells it |
|---|---|
| `.gte(x)` / `.lte(x)` | `.ge(x)` / `.le(x)` |
| `.is_in(list)` | `.in_list(list)` |
| `Cond::or(a, b)`, `a.or(b)` | `a \| b` or `Cond::any_of([..])`; AND is `a & b` / `Cond::all_of`, NOT is `!a` |
| `.order_by_desc(Post::id)` | `.order(Post::id.desc())` |
| `Post::find_by_id(id)` | `Post::find(id)` — errors `NotFound` on a miss |
| `post.destroy!()`, `post.save!` | `post.destroy()`: a write under its Rails name is the bang form and returns `Result` |
| `post.destroy()` expecting `false` back | `post.try_destroy()` → `Ok(false)` when a `restrict_with_error` relation refuses |
| `Post::first!()`, `.take!()` | `.first_or_fail()`, `.take_or_fail()`; `first()` answers `Option` |
| `post.comments()`, `comment.post()` | `post.related(Post::comments)`, `comment.related(Comment::post)`: a relation is a constant, not a method, unless it was loaded with `.includes(..)` |
| `TestApp<App>` in a test helper | `TestApp`; only `boot_test::<App>()` names the app |
| `post.increment!(..)`, `toggle!` | `post.increment_now(Post::views, 1)`, `toggle_now(..)` |
| `post.is_new()`, `post.is_persisted()` | nothing to ask: a `Post` was read from the database, and a new row is a `Post::new()..` that `create()` turns into one. `find_or_initialize_by` answers either, and that value has `new_record()` and `persisted()` |
| `change.is_changed()` | `post.change().set(..).has_changes_to_save()`: a predicate drops `?`, not adds `is_` |
| `post.delete()` expecting callbacks | `post.destroy()`; `delete` is one `DELETE` with no callbacks or `dependent`, as in Rails |

Two Rails names are answered by the compiler itself: the message is not
"no method named", it says what to write.

| Compiler says | Write |
|---|---|
| a record has no `save`: it is a value, and a change is a statement | `post.change().set(Post::title, "x").update().await?`; `Post::new().set(Post::title, "x").create()` for a new row |
| a query has no `update_all(db)`: say what to set | `Post::filter(..).change().set(Post::votes, 0).update_all()` |

The column operators (`eq`, `like`, `in_list`, `asc`, ...) are trait methods,
and `loco_rs::prelude::*` imports those traits. Every file the generators write
starts with it. A file you write yourself without it (a helper module, a test)
loses every operator at once: add `use loco_rs::prelude::*;` rather than
hunting for trait names.

## 2. A search that misses rows, or matches too many

Not a compile error, but the most common wrong query:

```rust
Post::title.contains(&term);         // literal, no wildcards, CASE-SENSITIVE on both databases
Post::title.like("%rust%");          // database LIKE: case-sensitive on PostgreSQL, not on SQLite
Post::title.ilike("%rust%");         // case-insensitive on both

// user input in a pattern: escape it, or `%` and `_` in it are wildcards
let pattern = format!("%{}%", orm::sanitize_like(&term, '\\'));
Post::title.ilike(orm::LikePattern::new(pattern).escape('\\'));
```

A test that passes on SQLite and fails on PostgreSQL is usually `like` where
`ilike` was meant. And a condition is a value: `a | b` is OR, `a & b` is AND,
and `.filter(None::<Cond<Post>>)` adds no condition at all — an optional filter
is `.filter(params.tag.as_deref().map(|t| Post::slug.eq(t)))`.

## 3. "the trait bound ... is not satisfied" on a handler — add `#[debug_handler]`

A function that cannot be a route's handler is refused where the route is
drawn, and the notes list the rules it may have broken:

```
`fn(Json<PostParams>, State<AppContext>) -> ... {create}` is not a route handler
```

`#[debug_handler]` goes further: it names the argument or the return type that
is wrong.

```rust
#[debug_handler]                    // <- this, always, on every handler
async fn show(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    format::json(ctx.cache.get::<String>(&format!("post:{id}")).await?)
}
```

`debug_handler` is in `loco_rs::prelude`. With it, the error names the actual
problem. Without it you are guessing. The usual underlying causes:

- an extractor that is not last when it consumes the body (`Json<T>`,
  `Form<T>`, `Multipart` must come **last** in the argument list)
- a return type that is not a response (handlers return `Result<Response>`). A
  model is not one, and neither is it a JSON body:

  ```
  `fn(Path<i64>) -> ... {show}` is not a route handler
  `Post` cannot be sent as JSON: it does not implement `serde::Serialize`
  ```

  Do **not** derive `Serialize` on the model: every column would go on the wire.
  Write a struct in `src/views/`, and send `format::json(PostView::new(&post))`.
- a parameter type that is not an extractor at all

The same error comes with "implementation of `Send` is not general enough" when
`transaction_with(opts, async |_tx| ..)` borrows a local of the handler. Write
`transaction(async |_tx| ..)`, `ctx.db.transaction_with(opts, async |_tx| ..)`, or
move the local in with `async move |_tx| ..`.

## 4. "`AppContext: FromRef<()>` is not satisfied" / state type mismatch

`#[debug_handler]` reads the state type from a `State<..>` argument and assumes
`()` when there is none. A handler with an extractor that needs the context
(`CurrentUser`, `Settings`, `Service`, `Db`, `Inertia`) and no `State<AppContext>` fails this
way: add `State(ctx): State<AppContext>`, or write
`#[debug_handler(state = AppContext)]`.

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

A model method returns `orm::Result<T>`. `ModelResult<T>` is for one that has an
error the ORM does not: a text of your own (`ModelError::msg(..)`) or that of a
framework helper. `orm::Error` converts into both `ModelError` and
`loco_rs::Error`, so `?` on any ORM call works in either. `loco_rs::Error`
converts one way only: `Error: From<ModelError>`, never the reverse. So the
moment a model method calls a *framework* helper that returns `loco_rs::Result`
— `hash::hash_password` is the usual case — `?` stops working. The starter maps
it:

```rust
let hash = loco_rs::hash::hash_password(&api_secret).map_err(|e| ModelError::Any(e.into()))?;
```

**Do not over-apply that.** A method that only calls the ORM — `find`,
`filter(..).count`, `create` — keeps `orm::Result`; nothing forced your hand. And a model method takes **no database argument, and
never `&AppContext`**: its queries run on the database in scope. Reaching for
`&ctx` to dodge a signature problem drags the queue, mailer, storage, and cache
into the model layer to run one query.

A caller that needs another database names it on the query with `.on(&db)`.
Inside `transaction(async |_tx| ..)` the model method's queries join the
transaction. See
[how a query finds its database](https://loco.rs/docs/explanation/finding-the-database).

The same `?` family, at runtime rather than compile time:

| Error | Cause |
|---|---|
| `delete_all on a query with no filter would write every row; call .all_rows() to mean it` | `Post::query().delete_all()` (or `update_all`), or a `.filter(None)` that added nothing. Add `.all_rows()` if every row is meant. |
| `NotFound` from `find` / `.required()` | `find` errors on a miss; `find_by` and `first` answer `Option`. In a handler `.or_404()?` (or `?` on the `NotFound`) is a 404. |

**"type annotations needed" (E0282, E0283)** at the end of an `async` block or
closure that uses `?`, such as `Ok(())` in `db.transaction(..)`: nothing names
the error type. Write it there: `Ok::<_, loco_rs::Error>(())`.

## 7. Your model does not have the field you just added

You ran `cargo loco generate migration AddSlugToPosts slug:string` and
`post.slug` does not exist. Nothing is generated from the database: the
`#[model]` struct in `src/models/post.rs` *is* the model, and only
`generate model` writes it. Add the field to the struct by hand, typed to match
the column (`Option<String>` for a nullable column), and run
`cargo loco db migrate`.

The mirror failure is at runtime: a struct field with no column (the migration
was never run, or names the column differently) fails at the first query that
reads the table. `cargo loco doctor`, `cargo loco db migrate` and a boot in
development compare every model of `Hooks::models` with its table and say it
before that:

| Said at boot | Then, at the first query |
|---|---|
| `` `SluggedPost.slug`: the table `posts` has no such column. Write the migration that adds it, or run `cargo loco db migrate` `` | `database error: no such column: posts.slug` on SQLite, `database error: column posts.slug does not exist` on PostgreSQL |
| `` `Comment`: the table `comments` does not exist. Run `cargo loco db prepare`, or write the migration that creates it `` | `database error: no such table: comments` on SQLite, `database error: relation "comments" does not exist` on PostgreSQL |
| `` `Post.subtitle`: the column accepts NULL, and reading one fails. Declare the field as an `Option`, or make the column NOT NULL in a migration `` | `cannot decode Post.subtitle: NULL in a column declared NOT NULL`, at the first row that has a `NULL` |

Related compile errors, all from the `#[model]` struct:

| Compiler says | Cause |
|---|---|
| `` `X` is not a column type `` | the field's type cannot map to SQL; use the integers, `String`, `bool`, `Uuid`, `Decimal`, `Timestamp`, `Json`, a `#[db_enum]`, or `Option<..>` of those |
| ``column `X` is `T`; it cannot be compared with `U` `` | a non-null column compares with the value itself (`.eq(id)`), not `Some(id)`; `None` is `.is_null()` |
| `` `From<i32>` is not implemented for `Id<Post>` `` | ids are `i64`. Take `Path(id): Path<i64>` (or `Path<Id<Post>>`) |
| `` `X` is not part of this query `` | a condition reads a model the query does not join; use a relation condition (`Post::tags.any(Tag::slug.eq(..))`) or join it |
| `` missing field `x` in initializer of `NewPost` `` (E0063) | a required column was left out of `Post::create(..)`; set it. A `None` in a nullable field of `NewPost` is left out of the INSERT |
| ``no method named `title` found`` on `Post::new()` / `.change()` | per-field setters are gone: `.set(Post::title, v)`, and `.set(Comment::post, &post)` for a relation |
| ``cannot write column `x` of `M`: it has no setter`` (E0277) | the column is `readonly` or the `lock_version` column; the ORM writes it, you do not |
| ``associated constant `x` is private`` (E0624) | `Post::x` is as visible as the field `x`. Make the field `pub(crate)` or `pub`, or put the query on the model's `impl`. On `#[model]` with an association, `x` is the other model's key or counter column |
| ``x is marked as readonly`` (at run time, `Error::ReadonlyAttribute`) | an association writer, nested attributes, a touch or a counter would change a `readonly` column of a stored record; build a new record, or drop `readonly` from the column |

## 8. A private module path that looks public

Every path in `api-index.md` can be imported as it is written there. A path from
elsewhere, such as a compiler message or a file of the framework, may be private.
If an import fails with "module is private", look the name up in the index: it is
re-exported, usually in `loco_rs::prelude::*` or the parent module.

## 9. The endpoint compiles, and 404s

It is not wired. `cargo loco routes` lists what is actually served; if your path
is not there, the handler was never drawn in `src/routes.rs`.

This is what generating instead of hand-writing prevents. The fix is not to add
the line by hand — it is to check why the generator did not run.

The same happens to a job, a task, a model or a migration that exists and that
no list names. `cargo loco doctor --wiring`, run from the project root, finds
them all and prints the line to add; a boot in development logs the same:

| Not listed | `doctor --wiring` says | Without it |
|---|---|---|
| a job | `` Wiring: job `jobs::notify_author_job::NotifyAuthorJob` is not registered in Hooks::jobs ``, and `add: jobs.register::<crate::jobs::notify_author_job::NotifyAuthorJob>();` | `perform_later` fails, in every `workers.mode`: `` the job `NotifyAuthorJob` is not listed in `Hooks::jobs`, so no worker would run it: add `jobs.register::<crate::jobs::NotifyAuthorJob>();` to `fn jobs` in src/app.rs `` |
| a model | `` Wiring: model `models::post::Post` is not registered in Hooks::models ``, and `add: models.register::<crate::models::post::Post>();` | `describe` and the console do not know it, and its table is not checked. Queries work. |
| a migration | `` Wiring: migration `m20260102_101500_create_comments` is not listed in Hooks::migrations, so it never runs ``, and `` add: m20260102_101500_create_comments, to the `migrations!` list in src/migrations/mod.rs `` | the app does not compile: `` the migration `m20260102_101500_create_comments` is not listed, so it would never run: add `m20260102_101500_create_comments,` to this list, or name it in a comment here to leave it out ``. If Cargo saw no change and did not rebuild, `db migrate` and `db status` say it. |

A migration you want to keep out of the list for now is named in a comment
there: `// m20260102_101500_create_comments`.

## 10. Raw SQL: the escape hatch

When the typed query API cannot say it, `orm::raw` can. The text is sent as
written, with the dialect's own placeholders (`?` on SQLite, `$1` on
PostgreSQL), and every value is a bind:

```rust
orm::raw::execute("UPDATE jobs SET status = ? WHERE id = ?")
    .bind(status).bind(id).run().on(db).await?;       // -> rows affected
let rows: Vec<(String, i64)> = orm::raw::query("SELECT title, votes FROM posts")
    .all().on(db).await?;                             // also .first(), .sole()
```

An app that runs on both dialects writes `?` and adds `.portable()`, which
rewrites the placeholders for PostgreSQL:

```rust
orm::raw::execute("UPDATE jobs SET status = ? WHERE id = ?")
    .portable().bind(status).bind(id).run().on(db).await?;
```

`format!` a value into the text and it is an injection hole; `.bind` it.
Schema statements do not belong here — they go in a migration. `orm-index.md`
lists the rest under `raw`; read it before guessing a second time.

---

## 11. "`X` does not implement `Trait`" with a Loco message

Loco annotates the traits an app type is expected to implement, so the
compiler's message already names the fix. The message and the fix agree with
this table:

| Compiler says | Fix |
|---|---|
| `X` does not implement `Hooks` | one `impl Hooks for App` in `src/app.rs`; pass that type to `create_app` |
| `X` does not implement `Initializer` | implement it, return it from `Hooks::initializers` |
| `X` cannot be a job's argument | job args are a model or `Json<T>`; wrap a plain value: `type Args = Json<MyArgs>`, `perform_later(&ctx, &Json(args))` |
| `X` is not a `Job` | `cargo loco generate job <name>`; `type Args` is a model or `Json<T>` |
| cannot find `BackgroundWorker`, or `connect_workers` is not a member of trait `Hooks` | 1.x names: `impl Job for X`, registered in `Hooks::jobs` (`recipes/background-job.md`) |
| `X` does not implement `Task` | `cargo loco generate task <name>`, register in `Hooks::tasks` |
| `X` does not implement `SessionUser` | implement `find_by_session_id` on the user model |
| cannot find `JWT`, `JWTWithUser` or `ApiToken` in `auth` | `CurrentUser<User>`, with `auth.strategies: [jwt]` or `[api_key]` (`recipes/auth.md`) |
| the trait bound `X: Validate` is not satisfied (inside `Valid<..>`) | `#[derive(Validate)]` on the type inside `Valid<Json<T>>` / `Valid<Form<T>>` / `Valid<Query<T>>` |
| `X` has no database-backed rules: it does not implement `ValidateWith` | no database rules: use `Valid<..>` instead of `ValidWith<..>`. Otherwise `impl ValidateWith for X` (`recipes/endpoint.md`, "Rules that need the database") |
| `X` cannot be wrapped in `Valid` / `ValidWith` (`ValidPayload`) | `Valid` wraps `Json<T>`, `Form<T>` or `Query<T>`, not the bare type |
| cannot find `JsonValidate` / `FormValidate` / `QueryValidate` | 1.x names: `Valid<Json<T>>` / `Valid<Form<T>>` / `Valid<Query<T>>` |
| `X` does not implement `Validatable` | on a model, put `#[validate(..)]` on the fields instead; otherwise implement `validator()` returning a boxed `Validate` value |
| `X` does not implement `Mailer` / `Notifier` / `ViewRenderer` / `TenantModel` / `WebhookSource` / `OAuthHandler` | implement the trait; the `note:` line says where it plugs in |
| `X` is not a route handler / `X` cannot be sent as JSON | section 3 |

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

## 14. `path(..)` / `url_for(..)` returns an error, or the boot fails with "route errors"

All of these are runtime `Err`s (or one boot error) with the cause in the text:

| Message | Cause and fix |
|---|---|
| `no route runs the handler ...` | The handler is not drawn, or it is drawn as a closure. Draw it by name in `src/routes.rs`: `routes.get("/posts/{id}", controllers::posts::show)`. |
| `the handler ... is routed at N paths` | The same handler answers several paths. Give one a `.name(..)` and use `ctx.routes.path_named("<name>", params)`. |
| `no route runs a handler named ...` / `names N handlers` (Tera) | `to=` matched nothing, or more than one handler. Write more of the path: `to='admin::posts::show'`. |
| `route ... has N parameters` / `has no ... parameter` / `needs a value for ...` / `the value for ... is empty` | The params do not match the `{..}` of the route. With several params pass `[(name, value), ..]`. An empty value (an unset `Option` unwrapped to `""`) is refused rather than linked. |
| `the route table is empty: it is filled when the app boots` | The context was not booted: it was made with `AppContext::builder` (set `.routes(..)`), or the call is inside `Hooks::routes` / `Hooks::after_context`, which run before the table is filled. Every booted process (server, worker, task, seed, scheduler) has a filled table. |
| `path() reads the route table of the request, job or task that is running, and there is none here` | The free `path()` ran in none of them, such as in a `tokio::spawn`ed task: use `ctx.path` / `ctx.url_for`. |
| `` has an empty, `.` or `..` path segment `` | A param value of `.` or `..` (or such a segment inside a `{*rest}` value) would be resolved away by the browser and link to another route. Validate the value before linking to it. |
| boot: `route errors (N): ...` | Every error is listed. Two controllers route the same method and path, two patterns overlap (`/{id}` vs `/{slug}`), or a segment uses the axum 0.7 syntax (`/:id`, `/*rest`; write `/{id}`, `/{*rest}`). Fix them all in one pass; `cargo loco routes` prints the same list without booting. |

A *compile* error at a `path(posts::show, ..)` call is the feature working:
the handler was renamed, removed, or is private to its module (make it
`pub`). "the trait `PathParams` is not implemented" means the params value is
not one of the accepted shapes (see `recipes/endpoint.md`, "Building URLs").

**"type annotations needed: cannot satisfy `impl Future<..>: Send`" (E0283)** at
a `path(..)` call means a handler builds its *own* URL: the compiler cannot
check the handler while it is still reading it. Move the call into a plain
(not `async`) function and call that:

```rust
fn page_path(id: i64) -> Result<String> {
    path(show, id)
}
```

## 15. An app upgraded from Loco 1.x

Work through [the upgrade guide](https://loco.rs/docs/extras/upgrades#upgrade-from-1x-to-20) in
order; most of these disappear a step at a time.

| Error | Fix |
|---|---|
| `unresolved import migration` / `loco_rs::schema` (E0432) | The `migration` crate is gone. Port each file to `src/migrations/` with the same name, as `impl Change for Migration`. |
| `unresolved import sea_orm`; `cannot find trait ActiveModelBehavior` / `ConnectionTrait`; `cannot find type DbErr` / `DatabaseConnection`; `undeclared type ActiveValue` / `Condition` | SeaORM is gone. One `#[model]` struct per table, no `db` argument on finders: `User::find_by(User::email.eq(email)).await.required()?`. |
| ``unknown `#[validate]` rule`` with a `message` | The message goes inside the rule: `email(message = "..")`, `length(minimum = 2, message = "..")`. An E0599 on `!` beside it goes with it. |
| `cannot find trait Authenticable` (E0405) | `impl SessionUser for User`: `find_by_claims` and `find_by_api_key` take the context, and `CurrentUser<User>` replaces the extractors (`recipes/auth.md`). |
| `async closure does not implement FnMut because it captures state` or `captured variable cannot escape FnMut closure body` at `find_in_batches(..)`, `find_each(..)` | The closure changes a variable outside it. Do that before the `async` part: `\|rows\| { out.extend(rows); async { Ok(()) } }`. |
| `cannot find Model in users` (E0433), `users::ActiveModel`, `users::Entity` | They are all `User`. |
| `` `#[model]` needs exactly one key `` on a join table | Name both columns: `#[model(crate = loco_rs::orm, primary_key = (tag_id, post_id))]`. `#[primary_key]` on two fields gives the same error. |
| ``field `key` collides with a model verb`` | `key`, `count`, `first`, `last`, `all`, `ids`, `query`, `change` and others are methods of a model. Rename the field, keep the column: `#[column(name = "key")] pub lookup_key: String`. |
| `duplicate definitions with name active` (E0592), then `multiple active found` (E0034) wherever the column is used | A method has the name of a column, and `Post::active` is the column. Rename the method. |
| `` expected `Vec<Post>`, found `Vec<LoadedPost<..>>` `` (E0308) | The query has `.includes(Post::user)`. Return `Vec<post::With<(post::user,)>>`; in another file, `use super::post::{post, Post};`. |
| `` cannot find `comment` in `super` `` (E0433) at `#[model]` with `has_many(.., as = ..)` or `inverse_of = ..` | Import the other model's module too; `#[model]` makes it next to the struct: `use super::comment::{comment, Comment};`. |
| `no method named user found for struct Post` (E0599) after `.includes(Post::user)` | The function between returns `Post`, which has no loaded relations. Return the type of the row above. |
| `expected an expression` at `inclusion(in = [..])` | The list comes first, without a name: `inclusion(["draft", "live"], message = "..")`. |
| `` expected `u64`, found `i64` `` at `.count()` (E0308) | `count()` gives an `i64`. |
| `unresolved import loco_rs::model::query`; `cannot find module or crate query` | `Post::query()`, with `PaginationQuery` from the prelude and `.paginate(page, page_size)`. |
| `this function takes 1 argument but 2 arguments were supplied` (E0061) | Queries and finders take no `db`. Drop the argument, in the finder and its callers. |
| `no method named into_active_model` (E0599) | Drop the call: what was `impl ActiveModel` is now on the model. |
| `cannot find module or crate auth` (E0433) | `CurrentUser(user): CurrentUser<User>` replaces `auth::JWT`, `auth::JWTWithUser` and `auth::ApiToken`. |
| `cannot find type` or `tuple struct` `JsonValidate`, `JsonValidateWithMessage`, `SharedStore` (E0425, E0531) | `Valid(Json(params)): Valid<Json<T>>`; `Service(svc): Service<T>`. |
| `Page<..> cannot be sent as JSON` (E0277) | `Pager::from(page)`, or a struct of your own with the fields clients read. |
| `` expected `i64`, found `Id<..>` `` (E0308) | `id.into_inner()`. |
| `no method named unwrap` / `as_ref` on `EmailSender` (E0599) | `ctx.mailer` is no `Option`: drop the call. |
| `cannot find function Set` (E0425) | `Post::new().set(Post::title, title)` or `post.change().set(..).update()`. |
| `cannot find type Routes` / `unresolved import loco_rs::controller::AppRoutes` | Draw the route in `src/routes.rs`; remove `routes()` from the controller and make its handlers `pub`. |
| `lifetime parameters or bounds on associated function boot do not match the trait declaration` (E0195) | A leftover `#[async_trait]`. Remove it from `impl Hooks`, `impl Task` and `impl Job`. |
| It compiles, but `no such table`, and `cargo loco db status` lists no migrations | `impl Hooks` has no `migrations`: `fn migrations() -> loco_rs::orm::migrate::Migrations { crate::migrations::all() }`. |
| `method register_tasks is not a member of trait Hooks` (E0407) | It is `fn tasks(tasks: &mut Tasks)`. |
| `method connect_workers is not a member of trait Hooks` (E0407) | `fn jobs(jobs: &mut Jobs) { jobs.register::<Report>(); }`. |
| `cannot find workers in the crate root` (E0433) | The files are in `src/jobs/` now: `crate::jobs::..`. |
| `cannot find trait BackgroundWorker` (E0405) | `impl Job for Report`, with `type Args = Json<ReportArgs>` and `perform(ctx, Json(args))`. |
| `cannot find function routes in module controllers::..` (E0425) | Draw the routes in `src/routes.rs`; `Hooks::routes` only calls `routes::draw(routes)`. |
| `struct takes 0 generic arguments` / `function takes 1 generic argument but 2 were supplied` on `create_app` or `cli::main` | Drop `Migrator`: `create_app::<Self>`, `cli::main::<App>()`. |
| `cannot move out of dereference of AppContext` (E0507) | A clone of the context shares its parts, so a field cannot be moved out: `ctx.config.clone()`, or borrow it with `&ctx.config`. |
| `column .. is Id<..> and NOT NULL; it cannot take i64` (E0277) | `Id::new(params.user_id)`, or take `Id<User>` in the params. |
| `expected &Json<ReportArgs>` at `perform_later` (E0308) | It takes a reference: `Report::perform_later(&ctx, &Json(args))`. |
| `Result is ambiguous` (E0659) | `use loco_rs::orm::*` beside the prelude. Import only the names you need. |
| `cannot find function seed`; `unresolved import serial_test` in tests | Remove both: `boot_test` isolates each test and loads `tests/fixtures/*.yml`. |

At run time:

| Message | Fix |
|---|---|
| `this database was migrated by Loco 1.x .. Nothing was changed` / `UnimportedMigrations` | The database was migrated by 1.x. Run `cargo loco db migrations import --dry-run`, then without `--dry-run`. For a test database, delete it instead. |
| `migration .. stopped half way` | It does not run in a transaction and failed. Read the cause above the message, correct it, run `cargo loco db migrations repair`, then `cargo loco db migrate`. If parts of the migration are in the database, undo them by hand and add `--reverted`, or finish them by hand and add `--applied`. |
| `migration .. failed and was undone` from `db rollback` | Nothing of the failed migration is left. Correct it and run `cargo loco db migrate`. `cargo loco db rollback 1` reverts the migration before it. |
| `cannot decode User.pid: invalid utf-8 sequence` | A UUID that 1.x stored on SQLite as bytes. Add the conversion migration of the guide's step 3; without it, date ranges are wrong too. |
| `can't be blank` for a column that has a default in the database | `#[column(default)]` on the field; with a scale `#[column(decimal(10, 2), default)]`. |
| `invalid input value for enum status: "Draft"` (22P02) while fixtures load | A fixture holds the stored text, `draft`, not the variant's name. |
| A test that expects the id of a new row passes once, then fails | PostgreSQL does not take ids back in a rollback. Find the row by another column. |
| ``No fixture named 'anne' found for fixture set 'users'`` | `app.fixture::<User>("anne")` names a label that `tests/fixtures/users.yml` does not have. Correct the label, or add the row. |
| `fixture is not a hash` | `tests/fixtures/users.yml` is `user1: {..}`, not a list. |
| ``no job named `X` is registered`` | A queued 1.x job whose name no job has. Name the struct as before or return the old name from `Job::job_name`, register it, then `cargo loco jobs retry`. |

## 16. A write that did not happen, or did not roll back

These compile, and some of them answer 200:

| Message | Cause and fix |
|---|---|
| warning or error: ``unused `loco_rs::loco_orm::Run` that must be used``, with the note ``a statement does nothing until it is awaited: add `.await` `` | The `.await` is missing. Add it; the compiler's own suggestion, `let _ = ...`, only hides the warning, and the statement still does not run. New apps have `unused_must_use = "deny"` under `[lints.rust]` in `Cargo.toml`, which makes it an error; add it to an older app. |
| clippy: `non-binding let on a result of a #[must_use] function` or `.. on an expression with #[must_use] type` (`let_underscore_must_use`) | `let _ = post.destroy();` runs nothing, and `let _ = post.destroy().await;` hides the error. Write `post.destroy().await?;`. New apps deny it under `[lints.clippy]`. `let _deleted = post.destroy();` is caught only by the log line below. |
| in the log: ``a write was built and never awaited, so it did not run: add `.await` ``, with `place=src/controllers/posts.rs:41:13` | The same mistake where the compiler cannot see it: `let _ = post.destroy();`, or `let _deleted = post.destroy();`. `place` is the write. Logged by debug builds only. |
| no message at all: `let _post = Post::find(id).await?.publish();`, where `publish` is your own `async fn` | Nothing reports this one, neither the compiler, clippy nor the log: the `_` in the name turns the warning off, and no write was built. Do not bind an `async` call to a `_name`; write `.publish().await?;`. |
| `missing attribute 'body' for Post` | `Partial::get(Post::body)` on a row from `select_partial(..)` that did not name the column (Rails' `MissingAttributeError`). Add the column to the select. |
| ``configuration: no database in scope: run this inside db.scope(..) or name the database with .on(&db). A task started with `tokio::spawn` is outside the scope: start it with Loco's `spawn` `` | A query in a `tokio::spawn`ed task. When nobody awaits the task the request still answers 200; the error is in the log as `a statement did not run, and its error was dropped`, and goes to `ctx.errors`. Use `loco_rs::spawn`, or a job. |
| ``configuration: a transaction opened with `begin()` is open here, and this statement does not name it: it would run on another connection, outside the transaction. Add `.on(&tx)`, or use `db.transaction(..)`, whose block runs its statements in the transaction. To run it outside on purpose, name the database: `.on(&db)` `` | As it says. Prefer the block: it commits and rolls back by itself. |
| ``the response was not sent: `app::views::PostView` does not serialize to JSON: key must be a string. What the handler wrote to the database before this is saved`` | The 500 came after the write, as when a Rails view raises. Fix the type (here a map whose keys are not strings). The same goes for any error after a commit, such as `no route runs the handler` from `path()` (§14): what must not be saved without the response goes in the same `transaction(..)` block. |
| ``configuration: fixtures posts `hello`: `user: anne` names no row: the users fixtures have no `anne`, they have `ann`, `bob` `` | A reference in `tests/fixtures/posts.yml` to a label that `users.yml` does not have. |

## 17. The log says "this request blocked a server thread", or every request is slow at once

The handler ran for more than 250 ms without an `.await` (the warning is logged
in development only; `path` names the request). While it does, other requests
wait, also `/_ping`. Look for `std::thread::sleep`, `std::fs`, a blocking HTTP
client or driver, hashing, image work, a long loop.

| The work | Fix |
|---|---|
| has an async version | use it: `tokio::time::sleep`, `tokio::fs`, `reqwest::Client`, the ORM |
| is CPU work or a blocking library, and the client needs the result | `tokio::task::spawn_blocking(move \|\| work(input)).await.map_err(Error::wrap)?` |
| can finish after the response | a `Job` with `perform_later` |

`timeout_request` does not help: it can only stop a handler at an `.await`.

## 18. The client sees a closed connection, or fewer rows than it asked for

| Symptom | Cause |
|---|---|
| `page_size` in the response is lower than asked | A request can ask for `server.max_page_size` rows (100). Use `Query<PaginationUpTo<1000>>` on the endpoint, or raise the setting |
| reading the body fails with `the client sent no data for 30000 ms` | `server.timeouts.body`: the client stopped in the middle of the body |
| a load balancer reports resets on reused connections | `server.timeouts.idle` (65 s) must be longer than the balancer's idle time |
| a request is cut off at a deploy | It took longer than `shutdown_timeout` (25 s). Long work belongs in a job |

## 19. A message at run time, and what it asks for

| Message | Do this |
|---|---|
| ``fixtures posts `one`: `titel` is neither a column of `posts` nor a reference; its columns are ..`` | Correct the key in the fixture file, or add the column with a migration. |
| `cache.kind is Null, which stores nothing`, or `ctx.cache.get(..)` that never finds anything | Add `cache: {kind: InMem}` to `config/<env>.yaml`: `recipes/cache.md`. |
| `attempting to send email but no email sender configured` | Set `mailer.smtp` with `enable: true` in `config/<env>.yaml`, or `mailer.stub: true` in a test. |
| ``the name `posts` is taken twice`` | Name one of the two routes something else with `.name("..")`. `cargo loco routes` fails with the same text. |
| `` `console` needs the `console` cargo feature `` | Put `console` in `default` under `[features]`, or build with that feature on. |
| `could not decrypt the production credentials` | `LOCO_MASTER_KEY` or `config/credentials/<env>.key` is not the key the file was written with. The variable wins over the file. |
| `` `Post` is marked for strict_loading `` | The code reads an association that was not loaded. Add `.preload(Post::comments)` to the query. |
| `Environment data not found in the schema` from `db drop`, `reset`, `truncate`, `seed --reset` or `schema load` | The database has migrations and does not say which environment it belongs to. Run `cargo loco db migrate` on it once. |
| `` `db migrate` writes to production: the database `app` is marked `production` `` though the environment is another one, or `the database is marked `production` .. no migration was run` at start | The config points at the production database. Correct `database.uri` or `queue.uri`. For a restored copy, run `DISABLE_DATABASE_ENVIRONMENT_CHECK=1 cargo loco db migrate` on it once. |
| `You are attempting to modify a database that was last run in ..` | The config points at a database of another environment. Check `database.uri` before you go on; `DISABLE_DATABASE_ENVIRONMENT_CHECK=1` runs the command anyway. |
| `400`, `413`, `415` or `422` without `errors` | The body, query or path could not be parsed, or the body is too large. In development `debug.exception` in the answer says why (``missing field `title` ``); in production `error` in the request's log line does. |
| `403` and `blocked host` in the log | Add the host to `server.hosts` in `config/<env>.yaml`. In development the answer has the whole line. |

## Failures that are not your code

Rule these out before debugging a generated app — all of them produce errors
that look like defects in what you wrote:

| Symptom | Cause |
|---|---|
| A fresh app fails to compile with type errors | The installed `loco` CLI is older than the `loco-rs` version being depended on |
| DB tests fail with a socket/connection error | No database reachable. `cargo loco doctor` says so directly. |
| `could not connect to database "x" at host:port: ..` | The text gives the reason (refused, login, no such database, TLS, too many clients) and what to check. The pool is not too small. |
| `all pooled connections were in use` | The pool is too small for the load, or something holds a connection for long (a transaction around an HTTP call). |
| `the database is locked: waited 5.000 seconds ..` (SQLite) | Another connection held the write lock that long. Keep write transactions short. |
| `Database not found: x at ..`, or `doctor` reports missing tables | `cargo loco db prepare` creates the database, its tables and the queue's, and loads the seeds. |
| `cannot listen on 127.0.0.1:5150: ..` | Another process has the port. Stop it, or `cargo loco start --port 5151`. |
| Build dies with `killed` / `stopped` and no error | Out of memory. Rebuild with fewer jobs. |
| `couldn't read .../out/bindgen.rs: No such file` | A previous build was killed mid-compile, leaving a partial target directory |

`cargo loco doctor` checks the environment ones in a single command. Run it
before assuming the code is wrong.

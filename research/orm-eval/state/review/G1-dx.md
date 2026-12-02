# G1 — Rails-veteran DX review of the loco-orm guide

Reviewer role: an experienced Rails developer reading `loco-orm/docs/guide/{basics,querying,associations}.md`,
with spot checks against `loco-orm/src`, `loco-orm-macros/src/lib.rs`, `tests/brief.rs` and `tests/proof_*.rs`.
Owner exclusions respected: no implicit lazy loading, dynamic finders, ambient connection, `dyn Any` or string
column names are requested.

**Counts: 7 must-fix, 17 notes.**

Overall: the vocabulary is close to Active Record and the type-level ideas (typed loaded state, create
typestate, scoped conditions) read well. The biggest DX problem is not design. It is that the guide describes a
much larger API than the crate has, while it states that "every Rust block in the guide is a complete doctest"
(basics.md:5). After that, the gaps that would push a Rails developer away are everyday ones: updating from
request params, importing the setters, nesting transactions, and counting or paginating a joined query.

---

## Must-fix

### DX-M1 — Most guide blocks do not compile against the crate (must-fix)
- **Where:** basics.md:5–8 (the doctest claim); every chapter.
- **Problem:** the hidden prelude `use loco_orm::guide::bookstore::*` refers to a module that does not exist
  (`src/lib.rs` has no `guide` module). The bookstore models in basics.md §3 are rejected by the macro itself.
  These attributes and options return "not supported yet" errors:
  - `#[validate]`, `#[lock_version]` and `#[soft_delete]` (`loco-orm-macros/src/lib.rs:432-440`);
  - `#[model(key = (..))]`, `#[model(hooks)]` and `#[model(validate = ..)]` (lib.rs:199-212);
  - `#[db_enum(int)]` (lib.rs:1692);
  - the relation options `through`, `as`, `source`, `dependent`, `counter_cache`, `touch`, `order_by` and
    `inverse` (lib.rs:281-287).

  These APIs used in the guide do not exist at all:
  - **Querying:** `reverse_order`, `scope`, `batches`, `stream`, `Keyset`, `for_update`, `for_share`,
    `skip_locked`, `nowait`, `explain`, `to_sql`, `in_query`, `not_in_query`, `.is(..)`, `Cond::all`,
    `Cond::any`, `Cond::raw`, `in_order_of`, `date()`, `rank()`, `Window`, `count().filter(..)`, `select_as`.
  - **Macros:** `#[projection]`, `#[derive(Row)]`, `alias!`, `loaded!`.
  - **Writes:** `first_or_create`, `create_or_find`, `insert_many`, `upsert`.
  - **Associations:** `join_as`, `with_count` (query.rs:201, 256), `limit_per_parent`, `with_deleted`,
    `load_for`, `count_for`, `Model::preload`, `attach`, `detach`, `ancestors`, `descendants`.
  - **Hooks and validation:** `Hooks`, `Draft`, `Op`, `Validator`.
  - **Transactions:** `transaction_with`, `TxOptions` (exec.rs:271).
  - **Schema:** `db.check_schema`, the whole `loco_orm::migrate` module, `migrations!`, `Migrator`.

  `tests/brief.rs:44` has a comment that says so ("the schema is plain DDL until the migration builder exists").
  A Rails developer copies the bookstore first and gets a wall of errors before writing a single query.
- **Rails equivalent:** the Rails guides are executable against the released gem.
- **Suggestion:** pick one of these:
  - (a) Add a status marker to every block that is not implemented yet (```` ```rust,ignore ```` plus a visible
    "planned, SPEC §x" callout), and keep the doctest claim only for blocks that are compiled.
  - (b) Wire the guide in now (`#[doc = include_str!("../docs/guide/basics.md")] mod guide_basics {}` behind
    `cfg(doctest)`), add `pub mod guide { pub mod bookstore { .. } }` with the subset that compiles today, and
    let CI show which sections are aspirational.

  Either way, give the reader a first runnable model that works today. The `User`/`Post` pair in
  `tests/brief.rs` is a good one.

### DX-M2 — Guide signatures differ from the code for features that do exist (must-fix)
- **Where and problem:**
  - querying.md:300 `page.total_pages()` is a method call, but `Page::total_pages` is a **field**
    (src/query.rs:108). Write `page.total_pages`, or add the method that SPEC §4.7 promises.
  - querying.md:40 `Customer::find_many([Id::new(4), ..], db)` passes an array, but the signature takes
    `Vec<Self::Key>` (src/model.rs:145). Take `impl IntoIterator<Item = impl Into<Self::Key>>`, or use `vec![..]`
    in the guide.
  - querying.md:727-736 `raw::query::<T>(..)` and `raw::execute(..).bind(..).run(db)` do not exist. The real API
    is `raw::sql(text).bind(v).execute(db)` and `raw::execute(text, db)` (src/raw.rs:20, 44, 53), and there is no
    typed raw read at all.
  - associations.md:576 `first.into_parts()` does not exist. The generated method is `into_model()`
    (lib.rs:1625), and it drops the loaded values.
  - basics.md:255 says a field "cannot be called `order`". `RESERVED` (lib.rs:149-167) does not contain
    `order`, but it **does** contain `key`, `count`, `all`, `none`, `create` and `update`. Those are realistic
    column names (`api_keys.key`, `counters.count`), so list them instead.
  - basics.md:370 `fn is_slug(s: &String)`, while SPEC §6.8 says `fn(&str) -> bool`. Also, clippy `ptr_arg`
    fires on `&String`.
- **Rails equivalent:** n/a (accuracy).
- **Suggestion:** fix each line. Add a CI check that compiles every guide block (see DX-M1).

### DX-M3 — `distinct`/grouped `count` and `paginate` fail at run time (must-fix)
- **Where:** querying.md §13.1 (`join(..).distinct()`), §18 (`base.clone().distinct().count(db)`);
  src/query.rs:58-64 returns `Error::Unsupported` for `count()` of a distinct or grouped query.
  `paginate` calls the same `count_rows`, so it fails the same way (query.rs:383).
- **Problem:** "filter by an association, de-duplicate, paginate" is the default index page. The guide
  recommends exactly this pattern, and it type-checks, but it fails at run time on both dialects.
- **Rails equivalent:** `Book.joins(:reviews).where(..).distinct.count` →
  `SELECT COUNT(DISTINCT books.id)`; `.page(2)` works the same way.
- **Suggestion:** for a DISTINCT query whose projection is the whole model, emit
  `COUNT(DISTINCT <key>)`. Otherwise wrap the query in a derived table:
  `SELECT COUNT(*) FROM (<query without order/limit>) t`. Until then, the guide should steer users to
  `Book::reviews.any(..)` (EXISTS), which needs no DISTINCT, and say plainly that join+distinct cannot be
  counted.

### DX-M4 — No way to create or update from request params (must-fix)
- **Where:** basics.md §5.1, §5.3. Neither the guide nor the SPEC has any form of mass assignment.
- **Problem:** the most common write in a web app is "apply this JSON/form body". Today it has two problems:
  - **Required columns:** the typestate builder makes conditional setting of required columns impossible in a
    chain.
  - **PATCH:** each optional field needs `if let Some(v) = p.title { c = c.title(v) }`. A nullable column's
    setter treats `None` as "set NULL", so PATCH's "leave alone" cannot be expressed without a branch per field.

  Ten fields mean ten `if let`s in every update handler. Strong params also have no counterpart.
- **Rails equivalent:** `Post.create!(post_params)`, `post.update!(post_params)` with
  `params.require(:post).permit(:title, :body)`.
- **Suggestion:** add typed, compile-checked input structs. This is not dynamic, and it uses no string names:
  ```rust
  #[derive(Deserialize)]
  #[changeset(Post)]                 // checks every field is a writable Post column of that type
  pub struct PostPatch {
      pub title: Option<String>,          // None = leave alone
      pub body: Option<Option<String>>,   // Some(None) = set NULL
  }
  let post = post.change().apply(patch).update(db).await?;

  #[derive(Deserialize)]
  #[insertable(Post)]                // fails to compile if a required column is missing
  pub struct NewPostParams { pub title: String, pub body: Option<String> }
  let post = Post::new().apply(params).user_id(current.id).create(db).await?;
  ```
  The struct is the permit list. Also add `.title_opt(Option<T>)`, or a `maybe(..)` combinator, for one-off
  handlers.

### DX-M5 — Changeset setters are a trait the guide never tells you to import (must-fix)
- **Where:** basics.md §5.3; loco-orm-macros/src/lib.rs:1504-1513 generates `pub trait BookChanges` and
  implements it for `Changes<Book, T>`.
- **Problem:** in a real app the model lives in `models/books.rs` and the handler in `controllers/books.rs`.
  `book.change().title(..)` then fails with "no method named `title` found for `Changes<Book, OneRow<Book>>`"
  unless the handler has `use crate::models::books::BookChanges`. The guide hides this behind
  `guide::bookstore::*`, and update is a core CRUD step.
- **Rails equivalent:** `book.update(title: ..)` works anywhere.
- **Suggestion:** generate inherent methods on a model-specific wrapper type instead of a trait. One way is
  `Book::change` returning `BookChangeset<T>`, which wraps `Changes`, so nothing needs importing. If the trait
  stays, document `use crate::models::books::{Book, BookChanges}` in basics.md §5.3, and make the macro's
  "method not found" path give a hint (`#[diagnostic::on_unimplemented]` cannot do it, so put a doc alias or a
  note in the first error).

### DX-M6 — Transactions do not compose across model methods (must-fix)
- **Where:** basics.md §10; associations.md §8.2; SPEC §7.2 ("Calling `db.transaction` inside a transaction
  block takes a second connection"); `Executor` (src/exec.rs:129) has no `transaction`, and `Atomic` is an
  empty marker.
- **Problem:** "fat model, slim controller" (AGENTS.md) means methods like `Order::place(..)` that must be
  atomic. A method written against `&Db` opens its own transaction. Called from an outer transaction, it
  silently runs on another connection, which is not atomic and deadlocks with a pool of 1. A method written
  against `E: Executor` cannot open a transaction at all. On top of that, models with
  `counter_cache`/`touch`/`dependent` only accept a transaction, so every controller create must be wrapped
  in one (associations.md:555-558). The closure form also needs `Ok::<_, Error>(order)` turbofish in the most
  common case (basics.md:559).
- **Rails equivalent:** `transaction do … end` nests by joining the outer transaction, and
  `requires_new: true` makes a savepoint.
- **Suggestion:** add a transaction method that any executor can call:
  ```rust
  pub trait Executor {
      // pool → BEGIN; transaction/savepoint → SAVEPOINT (or join)
      async fn atomically<T, Er: From<Error>>(&self, f: impl AsyncFnOnce(&Savepointish) -> Result<T, Er>) -> Result<T, Er>;
  }
  impl Order {
      pub async fn place<E: Executor>(c: &Customer, b: &Book, db: &E) -> Result<Order> {
          db.atomically(async |tx| { /* … */ Ok(order) }).await
      }
  }
  ```
  Also give `Db::transaction` a non-generic `Result<T, Error>` sibling (or make that the default), so `Ok(x)`
  infers. Keep the generic one as `transaction_as::<AppError>`.

### DX-M7 — Eager-loaded rows cannot be passed to a function or view (must-fix)
- **Where:** associations.md §8.3 (`loaded!(Book { author, reviews })`). The macro does not exist. The real
  type is `<Book as Model>::Loaded<(Loaded<book::author, ()>, (Loaded<book::reviews, ()>, ()))>`, a cons list
  in reverse order (load.rs; proof_pb.rs header).
- **Problem:** eager loading is a core association task, and the result has to reach a serializer or a
  template. With no nameable type, every helper must be generic over hidden witness types, or be inlined in
  the handler. The type also depends on the order of the `with` calls.
- **Rails equivalent:** `def summary(book)` is untyped; `book.author` and `book.reviews` just work after
  `includes`.
- **Suggestion:** ship `loaded!` (order-independent), or generate a named alias per load set:
  `#[model] … #[load_set(BookCard = author + reviews)]`. Show one end-to-end example of a handler that maps
  loaded rows to a DTO.

---

## Notes (ranked by how often a typical web app hits them)

### DX-N1 — `find_by!` has no counterpart; callers write the model name as a string (note, high)
- **Where:** querying.md:55-58; tests/brief.rs:149, 266
  (`.ok_or(Error::NotFound { model: "User" })?`).
- **Problem:** "find by slug or 404" is in every show handler. The guide's advice, `.ok_or(..)`, makes the
  caller invent the error with a hand-typed model name. `filter(..).one(db)` is the closest equivalent, but it
  also fails with `MultipleRows`, which is not the same thing.
- **Rails equivalent:** `find_by!(slug:)`.
- **Suggestion:** `Book::find_by_or_not_found(cond, db)`, or a `.required()` adapter on `Result<Option<M>>`
  that fills in `M::NAME`. Alternatively `query.first_required(db)`.

### DX-N2 — `delete` means the opposite of what it means in Rails (note, high)
- **Where:** basics.md:358-360.
- **Problem:** in Rails, `delete` skips callbacks and `destroy` runs them. In Loco, `delete` runs hooks. A Rails
  developer reading `book.delete(db)` in review assumes no hooks ran. There is also no query-level "delete
  each row with hooks" (`destroy_all`).
- **Suggestion:** call the record verb `destroy` and keep `delete_all` without hooks, so the meaning matches
  Rails. Add `destroy_all` for the query form, implemented as batches with hooks. If the name stays, put a
  bold warning in basics.md §5.4.

### DX-N3 — Renames with no stated reason (note)
- **Where:** querying.md §1 table; basics.md §1.
- **Problem and suggestion:**
  - `filter` for `where`: give the reason (`where` is a Rust keyword).
  - `one` for `sole`: `sole` is Rails' name; `one` is sqlx's. Say which and why.
  - `with` for `includes` and `related` for the association reader: explain them.
  - `in_list` and `in_query` for `where(id: [..])`: one overloaded `is_in(..)` taking a list or a query reads
    better.
  - `change()` + `update(db)` for `update(attrs)` is fine, but say so in one line.
  - Rust ranges are a natural fit for Rails' `where(year: 1990..2000)`: add
    `Book::year_published.within(1990..2000)`.

### DX-N4 — Scopes do not compose after `join`/`with`; there are two scope shapes (note)
- **Where:** querying.md §15.
- **Problem:** `fn recent(q: Query<Book>) -> Query<Book>` takes `Query<Book, Book, ()>`. After `.with(..)` or
  `.join(..)` the type is `Query<Book, S, L>` and `.scope(Book::recent)` no longer type-checks. Rails users
  chain scopes in any order (`Book.includes(:author).in_print.recent`). The guide also mixes `Cond` scopes and
  `Query` scopes, so call sites read `Book::filter(Book::in_print()).scope(Book::recent)`.
- **Suggestion:** document the generic form (`fn recent<S, L>(q: Query<Book, S, L>) -> Query<Book, S, L>`) and
  its bounds. Better, show the extension-trait pattern so that
  `Book::query().with(Book::author).in_print().recent()` works.

### DX-N5 — Validation errors are looked up by string; common rules are missing from the guide (note)
- **Where:** basics.md:412 `errors.on("rating")`; SPEC §6.8 `on(&self, column: &str)`.
- **Problem:** this conflicts with the project's own "no string column names" rule; a typo returns an empty
  slice. The guide also leaves out four things:
  - `presence`, for blank strings (a NOT NULL column still accepts `""`);
  - `on: :create` and conditional (`if:`) validations;
  - `errors.full_messages`;
  - a serialisable form for a 422 JSON body.
- **Rails equivalent:** `errors[:rating]`, `validates :title, presence: true, on: :create`,
  `errors.full_messages`.
- **Suggestion:** `errors.on(Review::rating)`, plus `#[validate(presence)]` in the guide. Add a
  `#[validate(.., on = create)]` option, and `impl Serialize for ValidationErrors`
  (`{"rating": ["must be ≤ 5"]}`).

### DX-N6 — Hooks cannot see what changed; no `normalizes` (note)
- **Where:** basics.md §7.
- **Problem:** `after_write(&self, op, db)` has no access to the changeset, so "email changed → send
  confirmation" cannot be written. The guide's only hook example lowercases an email, which Rails 7.1 now does
  declaratively. There is no shared `before_save`, so the same normalisation has to be written twice, once for
  create and once for update.
- **Rails equivalent:** `saved_change_to_email?`, `normalizes :email, with: ->(e) { e.strip.downcase }`,
  `before_save`.
- **Suggestion:** pass the changed column set to `after_write`
  (`op: Op::Update { changed: &ChangedColumns<Self> }` with `changed.contains(Subscriber::email)`). Add a
  `#[normalize(with = fn)]` field attribute, and a `before_save` that runs for both create and update.

### DX-N7 — Counter cache, `touch` and `dependent` force a transaction at every call site (note)
- **Where:** associations.md §8.2.
- **Problem:** `Reply::new()…create(db)` does not compile on a pool, so every controller action that creates a
  reply wraps it in `db.transaction(..)`. That is boilerplate on a hot path. SPEC §1.1 excludes "an implicit
  transaction per save", but the owner's hard exclusions do not.
- **Suggestion:** let `create(&Db)` on a multi-statement model open and commit its own transaction, which is
  visible in the docs and in the type (the pool is `Atomic`-capable). Keep the compile error only for a bare
  `Connection`.

### DX-N8 — Pagination ergonomics (note)
- **Where:** querying.md §6; src/query.rs:96-109.
- **Problem:** `paginate(2, 25, db)` takes two positional `u64`s that are easy to swap. `Page` is not
  `Serialize`, and has no `has_next`, `next_page` or `prev_page`, and no `map` (all promised in SPEC §4.7).
  `total` is `i64` here and `u64` in the SPEC. `page = 0` is a validation error, which the guide does not
  mention (in Rails, kaminari clamps it).
- **Suggestion:** `paginate(PageRequest { page, per_page }, db)` (deserialisable straight from the query
  string), `impl Serialize for Page<T: Serialize>`, `Page::map` to turn rows into DTOs, and `has_next`.

### DX-N9 — Aggregates take more code than Rails' (note)
- **Where:** querying.md §22.
- **Problem:** `Order.sum(:total)` becomes `Order::query().select(sum(Order::total)).one(db).await?`, which
  returns `Option<Decimal>`.
- **Suggestion:** add terminals `sum`, `avg`, `min` and `max` next to `count`, e.g.
  `Order::query().sum(Order::total, db)`, plus a `pluck`-style alias for `select(col).all`.

### DX-N10 — The guide never shows how to get a `Db` (note)
- **Where:** basics.md (no connection section). `Db::connect` and
  `ConnectOptions::new(url).max_connections(..)` exist (exec.rs:61-120) and appear only in tests/brief.rs:281.
- **Rails equivalent:** `config/database.yml`.
- **Suggestion:** add a short §0 covering `Db::connect`, the pool options, and how a Loco app exposes the `Db`
  (`ctx.db`).

### DX-N11 — Custom and newtype column types are not covered (note)
- **Where:** basics.md §2.2. SPEC §2.4 says the type list is "complete".
- **Problem:** `Email(String)`, `Money(Decimal)` and `Slug` newtypes are idiomatic Rust, and Rails has the
  attribute API and `serialize` for this. The guide does not say whether a newtype field compiles.
- **Suggestion:** add `#[derive(DbType)] #[db_type(transparent)] struct Email(String);` and document it.

### DX-N12 — Reading and building through one record's association takes too much code (note)
- **Where:** associations.md §2.1-2.3.
- **Problem:**
  - Reading: `book.related(Book::author).one(db)` uses a terminal whose `MultipleRows` case cannot happen for a
    belongs_to. For has_one, `related(..).first(db)` is the idiom, so the terminal differs by relation kind.
  - Building: `author.books.create(..)` becomes a builder that repeats `.author_id(author.id)` by hand.
- **Rails equivalent:** `book.author`, `author.books.create!(..)`.
- **Suggestion:**
  - Add `book.fetch(Book::author, db)`, an explicit await on an explicit executor (not lazy), whose return type
    follows the relation's cardinality: `Author`, `Option<Account>` or `Vec<Book>`.
  - Add `author.build(Author::books)`, which returns `NewBook` with `author_id` already in the `Set` state.

### DX-N13 — Find-or-create repeats the value (note)
- **Where:** querying.md §19.
- **Problem:** `Tag::filter(Tag::name.eq("rust")).first_or_create(Tag::new().name("rust"), db)` states "rust"
  twice, and the two can drift apart.
- **Rails equivalent:** `Tag.find_or_create_by(name: "rust")`.
- **Suggestion:** fill the create shape from `eq` conditions on the query:
  `Tag::filter(Tag::name.eq("rust")).first_or_create(db)` when every required column is fixed by an `eq`.
  Otherwise take `|new| new.extra(..)`, like Rails' `create_with`.

### DX-N14 — `#[model]` and `#[db_enum]` force their own derives (note)
- **Where:** lib.rs:543-545 (`Clone, Debug, PartialEq`) and lib.rs:1716 (`Clone, Copy, Debug, PartialEq, Eq,
  Hash`).
- **Problem:** a user who writes `#[derive(Debug, Serialize)]` gets a "conflicting implementations" error for
  `Debug`. A model containing an `f64` cannot opt out of `PartialEq` semantics. The macro also generates a
  `mod <snake_name>` next to the struct, which can collide with a user module of that name. None of this is in
  the guide.
- **Suggestion:** document it in basics.md §3, or only add derives that are missing.

### DX-N15 — `From<K> for Id<M, K>` weakens typed ids (note)
- **Where:** src/types.rs:206; basics.md:52-54.
- **Problem:** `Customer::find(10, db)` compiles, and so does `Book::find(author.id.into_inner(), db)`. The
  guide says a book id "cannot be passed where an author id is expected", but any raw integer converts silently.
  The guide also never shows the common case of `Path(id): Path<Id<Book>>` from a route; the type is
  `Deserialize` and `FromStr`, but readers are not told.
- **Suggestion:** drop the blanket `From` (keep `Id::new`), or document the trade-off. Add the extractor
  example.

### DX-N16 — Some guide sections are unclear (note)
- **Where and problem:**
  - querying.md:303-305: the result type of `Keyset … fetch` is not shown, nor what `first.next` is.
  - associations.md §7.1 names `LoadedAuthor` but never shows its generic parameters.
  - basics.md:565 says operations take "a replica", but src/exec.rs:254 notes that a replica reads the primary
    today.
  - The `Suits<W>` and `Atomic` bounds behind several compile errors are not explained anywhere in the guide.
  - querying.md §12.2 says SQLite row locks return `Error::Unsupported` at run time. Given the type-level
    ambitions elsewhere, say why this is not a compile-time dialect check.

### DX-N17 — Rails features absent and not discussed (note, lower frequency, ranked)
1. `has_secure_password`, `has_secure_token`, `generates_token_for`: needed by every auth flow. A field
   attribute or a documented recipe would do.
2. `touch` on a record, `toggle!`, and `update_columns` / skip-validation on a single record
   (`skip_validation()` is in the SPEC, not the guide).
3. `after_rollback` and `around_*` hooks; `reset_counters` for counter caches.
4. SQL logging and query tags (Rails `QueryLogs`, the development log of statements): the guide has only
   `to_sql`.
5. `encrypts` (Active Record encryption), and `store_accessor` over the existing `Json` type.
6. `cache_key` / `cache_version` for HTTP and fragment caching.
7. Multiple databases and sharding beyond one replica.
8. `accepts_nested_attributes_for` (excluded by the SPEC, not by the owner). A short "do this instead" section
   would help, e.g. a transaction plus typed child params (DX-M4).
9. A section on enum predicates and scopes, which the guide intentionally leaves out. The reasoning in
   querying.md §17 is fine; no change needed.

# G1 coherence review — loco-orm

Reviewer scope: the public API index (rustdoc JSON through `scripts/orm/api_scan.py`,
456 public items; plus `loco-orm/src/lib.rs` re-exports and the item names `#[model]`
generates), `loco-orm/docs/guide/{basics,querying,associations}.md`, and
`DECISIONS.md` D61–D68. Nothing else was read: no function bodies, no SPEC, no other
review. Claims about behaviour are therefore taken from the guide and the decisions,
not from the code.

Side finding from generating the index: `api_scan.py` currently exits with
**4 `str-name` violations** (see must-fix 10).

## Must-fix (12)

### 1. The guide still presents D61 planned gaps as exclusions
- **Where:** `associations.md` §2.6 (HABTM: "Not provided … Why: … Loco starts with the form that survives"), §3.2 ("Always `through`"), §5 (STI: "Not provided. Rust has no class inheritance"), §6, §8.1 ("Not provided: … `autosave`, `strict_loading`, `readonly`"); `querying.md` §1 table last row, §9 ("drops the rest"), §11 ("Read-only records: Not provided"), §14 ("`strict_loading` has no counterpart"), §15 ("There is no `default_scope` and therefore no `unscoped`").
- **Problem:** D61 names HABTM, STI as a closed enum, default scopes, readonly records, autosave and strict loading as SPEC v1.1 backlog, "to be designed typed, not refused". The guide argues they should not exist. The guide and the decision log give opposite answers.
- **Change:** Reword each as `Not yet implemented — planned (deferred: <feature>)` with today's workaround. Keep "not provided" only for the five owner exclusions (in the guide: dynamic finders §16, implicit lazy loading).

### 2. "Loaded" names two different things, and the loaded row has four names
- **Where:** API `load::Loaded<R, N>` (returned by `RelationOps::filter/order_by/with`, `impl Preload for Loaded`) is the *refined relation to load*. The guide uses `Loaded<Book>` as a *loaded row* (`associations.md` §8.3 `into_parts`), `LoadedAuthor` / `LoadedReview<…>` (§7.1, §8.3 table), `book::With<(..)>` and `loco_orm::With<M, R>` (§8.3, D65.7). D65.7 also names a `loaded!` macro that `lib.rs` does not re-export and the guide never shows.
- **Problem:** one word for the request and the result; four spellings for the result; traits `Load`, `LoadSet`, `LoadList`, `Preload` plus planned `Model::preload` and `R.load_for` add a third word for the method `with`.
- **Change:** Rename the spec type (for example `Include<R, N>`), reserve `Loaded` for rows, and pick one public row name (`book::With<(..)>` *or* `LoadedBook<(..)>`; the other becomes private). Either export and document `loaded!` or strike it from D65.7.

### 3. The changeset has two public types and an asymmetric state parameter
- **Where:** `write::Changes` (root export, with `update` / `update_all`), generated `BookChanges<T>` (D65.6, `basics.md` §5.3), `Model::Changes<T>`; D68.18 writes `Changes<M, OneRow<M>>`; D68.7 puts `skip_hooks()` on `Changes`; D62.10 says "the Changes trait in the prelude" (the prelude exports no `Changes`).
- **Problem:** a user cannot tell whether a helper should take `Changes<Book, _>` or `BookChanges<_>`. `BookChanges<OneRow<Book>>` repeats the model while `BookChanges<ManyRows>` does not. D62.10 is stale.
- **Change:** One nameable type. Make `OneRow` unparameterised so the pair is `BookChanges<OneRow>` / `BookChanges<ManyRows>`, hide the generic `write::Changes` (or make `BookChanges` a plain alias of it and say so), and amend D62.10.

### 4. `any` / `none` / `exists` / `all` each mean two or three things
- **Where:** `Model::none()` and `Query::none()` (empty query) against `RelationOps::none()` (NOT EXISTS condition); `Query::exists(db)` (terminal, bool) against `RelationOps::exists()` (condition); `RelationOps::any(cond)` (EXISTS) against planned `Cond::any(list)` (OR-fold, `querying.md` §3.4); `Model::all(db)` / `Query::all(db)` (terminal) against planned `Cond::all(list)` (AND-fold) and `Query::all_rows()` (unfiltered-write opt-in); plus `Cond::always()` / `Cond::never()`.
- **Problem:** `Book::none()` and `Book::reviews.none()` are one token apart and unrelated. A reader cannot predict the meaning from the receiver.
- **Change:** Relation predicates follow Rails `where.missing` / `where.associated`: `R.missing()` replaces `R.none()`, and `R.any(cond)` stays as the conditioned form of `R.exists()`. Name the planned folds `Cond::all_of(list)` / `Cond::any_of(list)` before they ship.

### 5. Three ways to combine two conditions, and an undocumented `on` in the prelude
- **Where:** `&` / `|` (D62.8: widen the scope tuple), `Cond::and` / `Cond::or` (same scope), free functions `both` / `either` (`Cond<A>, Cond<B> -> Cond<(A, B)>`), all reachable from the prelude; `expr::on(a, b) -> Cond<(A::Scope, B::Scope)>` is in the prelude and appears nowhere in the guide, whose `join_on` example uses `Author::id.eq(Book::author_id)`.
- **Problem:** `both(a, b)` has the same signature shape as `a & b`. `querying.md` §3.4 mentions `both` / `either` without saying when to prefer them. `on` duplicates cross-table `eq` and collides in name with the planned `ValidationErrors::on` and `Migrator::on_event`.
- **Change:** Operators are the one binary spelling; the list folds of must-fix 4 are the one functional spelling. Take `both`, `either` and `on` out of the prelude unless the guide can state a case only they cover; if `on` is the intended key-equality for `join_on`, the guide example must use it.

### 6. No single terminal-verb scheme; `raw` contradicts itself
- **Where:** API `raw::sql(text).bind(..).execute(db)` and immediate `raw::execute(text: &str, db) -> Result<u64>`. Guide (planned, `querying.md` §20) `raw::execute(text).bind(..).run(db)` and `raw::query::<T>(text).bind(..).all(db)`. D68.21 `insert_many(..).run` / `.returning`. Planned keyset pagination ends in `.fetch(db)` (§6).
- **Problem:** `raw::execute` is an immediate call in the API and a builder in the guide. The "affected rows" terminal is `execute` in one place and `run` in two. `fetch` is a fourth word for "give me rows" beside `all` / `first` / `one`.
- **Change:** Fix the table now: rows end in `all` / `first` / `one`; statements without a result set end in `run`. So `raw::execute(text).bind(..).run(db)` and `raw::query::<T>(text)…all(db)` as the guide plans; remove `raw::sql` and the two-argument `raw::execute`; the keyset terminal becomes `all(db)` (or `page(db)`), not `fetch`.

### 7. The finder family is not predictable from Rails or from itself
- **Where:** `Model` mirrors `query`, `filter`, `none`, `all`, `count`, `find_by`, but not `first`, `last`, `exists`, `order_by`, `with` (the guide has to write `Customer::query().first(db)`, `Customer::query().exists(db)`). `Query` has `find` but no `find_by`. Option-to-NotFound exists twice (`Model::find_by_or_not_found`, `Required::required()`, D65.8) while `querying.md` §2.1 says "there are no `!` variants … use `.ok_or(..)`" and mentions neither. `find_many(keys: Vec<Key>)` takes a `Vec` while `in_list` takes any iterable, and D68.21 writes `find_many([])`.
- **Problem:** no rule tells a user which verbs work on the model directly. The guide and D65.8 disagree on how to get `find_by!`. Key lists have two input types.
- **Change:** State and apply one rule: every `Query` terminal and `filter` exist on `Model`; builders start at `query()`. Add `Query::find_by`. Document `.required()` in §2.1 as the single `!` spelling and drop the `find_by_or_not_found` duplicate name. `find_many` takes `impl IntoIterator<Item = Key>`.

### 8. The guide contradicts D65/D68 on behaviour
- **Where and problem:**
  - `associations.md` §3.3: use `dependent = delete | nullify | restrict` "only when the child model's hooks must run". D68.13: `dependent = delete` is one `DELETE` *without* child hooks.
  - `querying.md` §19: `let tag: Tag = …first_or_create(..)`. D68.3: `first_or_create -> Result<(M, bool)>` (which also matches `create_or_find` two lines below).
  - `basics.md` §6 and §7 list `upsert` among validated / hook-free bulk writes. D68.21 and D68.22 call it `upsert_many`.
  - `querying.md` §12.2 writes `Ok::<_, Error>(())` inside `db.transaction`. D65.2 says `transaction` needs no turbofish (`basics.md` §10 has none).
- **Change:** Bring the four guide passages in line with the decisions (or amend the decisions); in §3.3 the reason to use `dependent` becomes "the schema is not yours".

### 9. The guide describes absent API in the present tense, without the planned marker
- **Where:** `basics.md` §2.2 `db.check_schema::<Book>()` and `#[lock_version]` / `#[soft_delete]` as conventions; `querying.md` §3.1 "`in_query not_in_query` … exist on every column" (the `Compare` trait has neither; §3.6 marks them planned); §1 table lists `reverse_order`, the lock verbs and `batches` as plain equivalents; §15 `with_deleted()` / `only_deleted()` "built in"; §18 "`to_sql(dialect)` shows what a query would send"; `associations.md` §7.4 `order_by = Book::title` and §7.5 `inverse`.
- **Problem:** the guide's own convention is that anything not implemented carries "Not yet implemented — planned (deferred: …)". These sentences break it, so a reader cannot trust unmarked prose.
- **Change:** Tag each inline with `(planned, deferred: <feature>)`, as §3.4 already does for `Cond::all`, and add a "planned" column or footnote marks to the §1 table.

### 10. String field and column names in the error surface; `api_scan` is red
- **Where:** `basics.md` §6 `errors.on("rating")`; API `ValidationErrors::add(field: impl …, message)` and `single(field, message)`, and no `on`; `Error.column: String` / `Option<String>`, `Violation.column`, `Violation.table` (the four `str-name` violations the scanner reports).
- **Problem:** D68.17 makes `on<C: Column>(column)` typed; the guide shows a string; the owner's exclusion list contains string column names; the project's own gate fails.
- **Change:** Guide becomes `errors.on(Review::rating)`. Add a typed `add(column, message)` and keep the string form under a distinct name for non-column errors (for example `add_base("page", ..)`). For the driver-reported `column` / `table` on `Error` and `Violation`, record a decision that database-reported names are output data and allowlist them in `api_scan.py`, or rename the fields; do not leave the gate failing.

### 11. Transactions: overlapping closures and two near-synonym traits
- **Where:** on `Transaction` and `Savepoint`: `transaction(f) -> Result<T>`, `transaction_as(f) -> Result<T, Er>`, `savepoint(f) -> Result<T, Er>`, `begin_savepoint()`; on `Db`: `transaction`, `transaction_as`, `begin`; planned `transaction_with(TxOptions, f)` (`querying.md` §12.2). Traits `Atomic` (Transaction, Savepoint) and `Transact` (Db, Transaction, Savepoint); `Transact` is in the prelude but not at the crate root, `Atomic` is in both.
- **Problem:** per D65.2 a nested `transaction` call opens a savepoint, so `tx.savepoint(f)` and `tx.transaction_as(f)` are the same operation under two names. `_as` and `_with` will multiply into four closure entry points. `Atomic` ("is inside a transaction") and `Transact` ("can open one") differ by one syllable.
- **Change:** Keep `transaction` / `transaction_as` everywhere and `begin` / `begin_savepoint` for guards; drop the closure `savepoint(f)`. Put the options on a builder (`db.transaction_with(opts)` returning something with the same two methods, or `TxOptions::…run(db, f)`) so there is no `_with_as`. Rename `Atomic` to `InTransaction` (or similar) and export `Transact` at the root.

### 12. Type-level machinery is public and would be stabilised with the API
- **Where:** `scope::{Scope, Within, Same, Both, Agg, InAgg, NoScope, Opt, OptPos, Pos}`, `load::{Here, There, Cardinality, One, OptionalOne, Many, Load, LoadList, LoadSet, Preload}`, `expr::{Assign, AssignExpr, Operand, Present, Value, Summable, Maybe, Optional, Plain, ByExpr, ByRecord, BySort, IntoCond, IntoExpr, IntoOrder}`, `write::{Set, Unset}`, `exec::{Suits, WriteKind, SingleStatement, MultiStatement, BoxFuture}`, `types::{Bind, LogicalType, SqlType::to_bind, Nullability}`, `model::ColumnInfo`; generated `__names`, `__has_*`, `__*_is_set`, `__*_operand` as `pub` items in the model's module.
- **Problem:** roughly half of the public types and traits are proof plumbing that the guide never names. D62 and D63 show this layer changes whenever the compiler forces it (cons list, `SameSet`, `Present`), and `lib.rs` already has a `__private` module that re-exports most of it. `Bind` and `LogicalType` expose the render vocabulary.
- **Change:** Publish only what the guide teaches. Make the plumbing modules `#[doc(hidden)]` (or reachable only through `__private`), seal the traits users must not implement, and make `api_scan` fail on any public item that neither the guide nor an explicit allowlist names.

## Notes (10)

1. **Sort / Order.** D68.26 renamed the type to `Sort`, but the trait is still `IntoOrder`, the parameter is `order: O`, and `BySort` / `ByExpr` / `ByRecord` sit beside it. Finish the rename (`IntoSort`) or the concept keeps two nouns.
2. **`join_on::<Author, _, _>(..)`** (D62.7) needs two placeholder type arguments, while the planned `join_as::<Manager, _>(..)` needs one. If the inferred parameters move to `impl Trait` position, both become `::<T>`. This is the least pleasant line in the guide and worth fixing before it is frozen.
3. **`reviews_count()` against `replies_count`.** The `with_count(R)` accessor is `<relation>_count()`, which is exactly the Rails counter-cache column name. D68.15 says the field is the cached value and the method is a real `COUNT`, so `topic.replies_count` and `topic.replies_count()` can differ on the same value. Choose a different accessor shape before `with_count` ships.
4. **`count()`, `count_of(expr)`, `count_distinct(expr)`, `Model::count(db)`, planned `R.count_for(&rows, db)`.** `_of` and `_for` are easy to confuse; the free `count` in the prelude shadows nothing but reads oddly beside `Book::count(db)`.
5. **Two spellings of one relation.** `Book::author` (constant) in queries, `book::author` (type) in `book::With<(book::author, ..)>` and in compiler messages (`book::title`). Rust forces the split (D62.10), but the guide introduces the lowercase module only in `associations.md` §8.3; it needs one paragraph in `basics.md`.
6. **Create shape.** It is "create shape" in prose, `NewBook<..>` when generated, `NewPost<Ready>` in D68.18 and `Draft<'_, Self>` in hooks. The guide gives the changeset a nameable type (`basics.md` §5.3) but never says how to name the create shape in a signature.
7. **Root against prelude.** `Transact`, `RelationOps`, `Compare`, `Text` are prelude-only; `Select`, `Sort`, `OneRow`, `ManyRows`, `ConnectOptions`, `Clock` are root-only; `Grouped` is in neither although it is a return type users see. The rule should be "the prelude is a subset of the root".
8. **Length has three words.** `#[column(max_len = 40)]`, `#[validate(length(max = 200))]`, migration `t.string("title").limit(200)`. Likewise negation is `ne`, `not_like` / `not_in_list`, and `is_not_null`; there is `ilike` but no `not_ilike`, `between` but no `not_between` (gaps, to be filled in the same scheme).
9. **Mixed Rails and Laravel vocabulary for polymorphism.** `#[morph_to]` and `t.morph(..)` are Laravel; `as = imageable` on `has_many` is Rails. It works, but a Laravel developer will look for `morph_many` and a Rails developer for `polymorphic`. Say so once in `associations.md` §4.1. Also `t.references("author_id", "authors")` takes the column name where Rails takes the relation name.
10. **Option handling differs by position.** Nullable setters reject `Option<&str>` (D62.6) while the planned `Author::title.is(wanted.as_deref())` accepts it in a comparison, and `eq(None)` does not compile. Each is defensible; together they need one table in the guide.

## Overall verdict

The core of loco-orm is coherent and already reads like one design: a typed column
constant, one condition type, one query value, an explicit executor as the last
argument, `filter` / `order_by` / `with` / `join` used identically on models, queries,
projections and relations, and `create` / `change().update` / `delete` with `_all`
bulk twins. A Rails developer can guess most of the read path. It is not yet
pristine. The edges where features were added late (loaded rows, changesets,
relation predicates, raw SQL, transactions) each grew a second or third name for the
same idea, the guide still argues against features that D61 reclassified as planned,
several guide passages disagree with D65/D68 on behaviour or describe absent API as
present, and about half of the public surface is type-level plumbing that should not
be stabilised. None of the twelve items needs a redesign; they are renames,
consolidations, visibility changes and guide edits. With them applied, and the
`api_scan` gate green, the surface would be one I would be comfortable freezing.

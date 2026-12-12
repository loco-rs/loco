# API audit 1 — loco-orm as one product

Architect: Opus (D135, D137). Date 2026-12-05, branch `claude/zen-cerf-rrf4oa` at `df9f618`.
Read: `loco-orm/SPEC.md` (§2, §5, §7, §11 verb table, §12, §16), `loco-orm/src/lib.rs`
(prelude), the public modules (`model`, `query`, `query/*`, `write`, `write/assoc`,
`write/graph`, `upsert`, `exec`, `error`, `raw`, `load`, `migrate`), the field/setter
code of `loco-orm-macros`, and `loco-orm/docs/guide/querying.md` (plus the head of
`basics.md`). Compared against ActiveRecord 8.1 and Eloquent, and against how a Loco
app (`loco-new/base_template`) will call it (see `w6-plan.md`).

Severity: **H** = a newcomer or a Loco app hits it on day one, or two units already
disagree; **M** = inconsistency a reader notices and must memorise; **L** = cleanup.

The rule this audit proposes for every signature (it is what most of the crate already
does, so it costs the fewest changes):

> **R1.** `db` is the last argument. Only a closure body may follow it
> (`find_each(size, db, |row| ..)`).
> **R2.** A verb has one meaning and one result shape everywhere it appears (model,
> query, association proxy).
> **R3.** One way to do a thing. A second spelling exists only when the verb table says
> why.
> **R4.** The prelude holds the names application code writes; traits that only add
> methods are imported as `_`.

---

## 1. Findings

### F1 (H) Association proxies put `db` first; everything else puts it last

`write/assoc.rs` — every writer and two readers take `db` first:
`HasManyOf::create(&self, db, new)` :331, `push(db, child)` :341, `delete` :358,
`destroy` :367, `replace(db, children)` :440, `set_ids` :477; `HasOneOf::create` :528,
`set` :561; `BelongsToOf::set` :643, `create` :660; `ThroughManyOf::create` :822, `push`
:852, `delete` :864, `destroy` :873, `replace` :923, `set_ids` :973; `ThroughOneOf::set`
:1015, `create` :1048; `contains(db, child)` :1269; `first_or_create(db, new)` :1355 and
:1415; `find_or_create_by(db, cond, new)` :1369; `delete_all(db, how)` :1389, :1429.
The same proxy has `first_n(n, db)` :1294 (db last). The rest of the crate is db-last:
`Keyed::find(key, db)` model.rs:571, `Query::paginate(page, per, db)` query.rs:641,
`Query::first_or_create(new, db)` query.rs:1191, `Record::attach(rel, target, db)`
model.rs:807. This is the drift D135 was written about (Y1/W1 vs Q/W2).

Proposed (R1), all on the proxies:

```rust
pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>;
pub async fn push<E>(&self, child: &R::Target, db: &E) -> Result<R::Target>;
pub async fn delete<E>(&self, child: &R::Target, db: &E) -> Result<u64>;
pub async fn replace<E>(&self, children: &[R::Target], db: &E) -> Result<Vec<R::Target>>;
pub async fn set_ids<E>(&self, ids: impl IntoIterator<Item = <R::Target as Keyed>::Key> + Send, db: &E) -> Result<u64>;
pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<..>;      // unchanged result
pub async fn contains<E: Executor>(&self, child: &R::Target, db: &E) -> Result<bool>;
pub async fn first_or_create<E, N>(&self, new: N, db: &E) -> Result<(R::Target, bool)>;   // see F2
pub async fn find_or_create_by<E, N, C, I>(&self, cond: C, new: N, db: &E) -> Result<(R::Target, bool)>;
pub async fn delete_all<E>(&self, how: Dependent, db: &E) -> Result<u64>;
```

### F2 (H) The same verb returns different shapes

- `first_or_create`: `Query::first_or_create(new, db) -> Result<(M, bool)>` query.rs:1191
  (SPEC §6.1) but `HasManyOf/ThroughManyOf::first_or_create -> Result<Target>`
  assoc.rs:1355, :1415, and `find_or_create_by -> Result<Target>` :1369. There is no
  `Query::find_or_create_by` at all, though the proxy has one.
- `clear`: `HasManyOf::clear -> u64` :402, `HasOneOf::clear -> bool` :586,
  `BelongsToOf::clear -> R::Source` :697, `ThroughOneOf::clear -> bool` :1059.
  (BelongsTo returning the updated owner is right — it changed the owner's row; the
  other three should agree.)
- habtm: `Record::attach -> Result<()>` model.rs:807, `detach -> Result<u64>` :861;
  SPEC §5.2 says both are `Result<bool>` and take a key, the code takes `&Target`.
- `one`: `Query::one(db) -> Result<M>` (exactly one row, else `NotFound` /
  `MultipleRows`) query.rs:617, but the collection proxy's `one(db) -> Result<bool>`
  assoc.rs:1289 ("is there exactly one child", Rails `one?`), next to
  `many -> bool` :1284 and `is_empty -> bool` :1263.

Proposed: `*_or_create` returns `(T, bool)` everywhere (true = created) and
`Query::find_or_create_by(cond, new, db) -> Result<(M, bool)>` is added;
`HasManyOf::clear`, `ThroughManyOf::clear -> Result<u64>`, `HasOneOf::clear`,
`ThroughOneOf::clear -> Result<bool>` (one row or none) stay, documented as "how many
links went"; the habtm verbs move to the proxy (F4) returning `Result<bool>`; the
proxy's `one`, `many`, `is_empty` are **removed** (`count(db)` and `exists(db)` say the
same thing with no new meaning for `one`).

### F3 (H) The verb table no longer describes the crate

SPEC.md:2679 says "Closed list … CI lints the crate against it". It does not:

- **In the table, not in the crate:** `.batches(n, &db)` (2721), `.stream(&db)` (2722),
  `.keyset(&ks)` (2723), `.explain(&db)` (2728), `.with_count(rel)` / `rel.count_for`
  (2717), `Post::preload(rows, rel, &db)` / `rel.load_for` (2716), `.scope(f)` (2724),
  `in_order_of` (2705), `new.create_or_find(by, &db)` (§11.2), `db.transaction_with(
  TxOptions…)` (§11.2; exec.rs:487 TODO), `#[soft_delete]`, `restore`, `force_delete`,
  `with_deleted`, `only_deleted` (macro refuses the attribute, lib.rs:1070).
- **In the crate, called "not provided" by the table:** HABTM
  (`#[has_and_belongs_to_many]`, D101; table 11.3 and §12 #15 say "not provided"),
  `sync` (`Record::reattach` / `reattach_ids`, model.rs:824, :841), STI
  (`#[sti_enum]`, `becomes`, D116; §11.3 and §12 #27 say "not provided"), nested
  attributes / autosave (`Graph`, D114; §11.2 says "not provided").
- **In the crate, absent from the table:** `find_each`, `find_in_batches` (query.rs:710,
  :762), `nth`, `nth_last` (:580, :596), `assoc(..)` and the five proxy types,
  `create_saved` / `update_saved` / `Saved<M>`, `insert` / `insert_only`,
  `returning_keys`, `merge_none`, `unscope_joins`, `unscope_loads`, `create_with`,
  `skip_query_cache`, `Executor::cached`, `becomes`, `to_sql`.

Proposed: rewrite §11 with a **Status** column (`shipped` / `planned (deferred: x)` /
`not provided — why`), generated rows checked by a script that diffs the table's
`Loco` column against `cargo +nightly rustdoc -- -Z unstable-options --output-format
json` public items (the D135 reviewer runs it per merge). Fix §12 #15, #27 and PLAN
§1.4 "excluded by design" to match D101/D116, and strike §16's "Nothing here was
compiled" header (PE, PB, PD are compiled proofs now).

### F4 (H) Two ways to work a relation from one record

- Read: `post.related(Post::comments) -> Query<Comment>` model.rs:876 **and**
  `post.assoc(Post::comments).query()` assoc.rs:1240 (doc: "the same as related").
- Insert a child: `Comment::new().post_id(post.id)…create(db)` (SPEC §5.2: "one way to
  insert") **and** `post.assoc(Post::comments).create(db, Comment::new()…)` (§5.2.1).
- Link many-to-many: habtm via `Record::attach / detach / reattach / reattach_ids`
  model.rs:807–861; `has_many … through` via `assoc(rel).push / delete / replace /
  set_ids`. Same concept, two vocabularies, chosen by which macro declared the relation.
- Empty a collection: `clear` :402, `destroy_all` :417, `delete_all(how)` :1389.
- Remove one child: `delete` :358 and `destroy` :367 on the proxy, while the record verb
  table says "`destroy`, `delete` → `post.delete` … one verb" (§11.2).

Proposed (R3): `record.related(rel)` is the one read entry (a `Query`); `record.assoc(rel)`
is the one write entry, with Rails' collection names for **every** many-relation,
habtm included:

```rust
impl<'a, R: Habtm> Assoc for R { type Proxy<'a> = HabtmOf<'a, R>; }   // new
impl<R> HabtmOf<'_, R> {
    pub async fn push<E>(&self, target: &R::Target, db: &E) -> Result<bool>;          // was attach
    pub async fn delete<E>(&self, target: &R::Target, db: &E) -> Result<bool>;        // was detach
    pub async fn replace<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>;     // was reattach (Rails `=`, Laravel sync)
    pub async fn set_ids<E>(&self, ids: impl IntoIterator<Item = <R::Target as Keyed>::Key> + Send, db: &E) -> Result<u64>; // was reattach_ids
    pub async fn clear<E>(&self, db: &E) -> Result<u64>;
    pub async fn contains<E: Executor>(&self, target: &R::Target, db: &E) -> Result<bool>;
}
```

Remove `Record::attach`, `detach`, `reattach`, `reattach_ids`; remove the proxies'
`query()` (use `related`), `destroy` (the proxy `delete` already follows `dependent`,
and `Dependent::Delete` is the "run each row's delete" choice) and `destroy_all`
(= `delete_all(Dependent::Delete, db)`). Keep `assoc(rel).create(new, db)` and state in
§5.2 why it is the second way (it injects the key and runs the counter/touch of the
owner in the same transaction); delete the "one way to insert" sentence.

### F5 (H for W6) Prelude names collide with `loco_rs::prelude`

`loco_orm::prelude` exports `Error`, `Result`, `Json` (column wrapper), `Query` and
`Hooks` (lib.rs:67–86). `loco_rs::prelude` exports `Error`, `Result`, `Json` (axum
response), `Query` (axum extractor), and Loco's app trait is `loco_rs::app::Hooks`.
A Loco controller that globs both preludes gets E0659 at the first use of any of the
five. A model file has the same problem with `Hooks`.

Proposed: (a) rename the model trait `Hooks` → **`Callbacks`** and the struct switch
`#[model(hooks)]` → `#[model(callbacks)]` (Rails' word; frees `Hooks` for Loco's app
hooks, which every Loco user already knows); (b) leave `Error`/`Result`/`Json`/`Query`
in the ORM prelude (they are the right names standalone) and have the Loco seam's
prelude shadow them explicitly (w6-plan §2.6). Explicit `pub use` beats a glob in the
same module, so `loco_rs::prelude::*` stays one import.

### F6 (M) Prelude bloat: 99 names

lib.rs:66–86. Beyond what application code names, it exports:

- introspection: `has_inverse`, `inverse_of`, `RelationInfo` (load.rs:527, :532);
- query-cache internals: `CacheHit`, `CacheStats`, `Cached`;
- executor markers only needed in generic signatures: `Primary`, `Replica`,
  `InTransaction`, `Savepoint`, `Connection`, `Dialect`;
- window types: `Bound` (shadows `std::ops::Bound` for any file that globs the
  prelude and then uses ranges), `Frame`, `Window`;
- write internals: `Writable`, `Op`, `Draft`, `Loaded`, `Graph`, `Destroy`,
  `Dependent` — of which `Dependent/Loaded/Graph/Destroy` are in the prelude but not
  at the crate root (lib.rs:47–61 vs :82);
- 30 free functions (`avg_decimal`, `avg_distinct`, `case_of`, `count_of`, `lag`,
  `lead`, `dense_rank`, `row_number`, `length`, `lower`, `upper`, …);
- extension traits imported by name (`Compare`, `Text`, `Bits`, `Array`, `JsonDoc`,
  `RawKey`, `Alias`, `RelationOps`, `Record`, `Keyed`, `Model`, `Transact`, `Required`).

Proposed prelude (R4):

```rust
pub mod prelude {
    pub use crate::{db_enum, model, sti_enum, alias};
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Db, Executor, Transaction};
    pub use crate::expr::{Cond, Expr};
    pub use crate::model::{Callbacks, Draft, Op};               // F5
    pub use crate::query::{Page, Query};
    pub use crate::write::Dependent;
    pub use crate::types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
    // method carriers, unnameable on purpose
    pub use crate::expr::{Alias as _, Array as _, Bits as _, Compare as _, JsonDoc as _, RawKey as _, Text as _};
    pub use crate::load::RelationOps as _;
    pub use crate::model::{Keyed as _, Model as _, Record as _, Required as _};
    pub use crate::exec::Transact as _;
}
/// SQL functions for select lists: `use loco_orm::sql::*` where you write aggregates.
pub mod sql { pub use crate::expr::{avg, avg_decimal, /* …all 30… */ upper, val, Bound, Frame, Window}; }
```

Every type removed from the prelude stays at the crate root.

### F7 (M) `Loaded` names two different things

`write/assoc.rs:1087 pub struct Loaded<R>` (an explicit loaded collection, D115) is in
the prelude, while SPEC §5.3 calls the typed preload wrapper `LoadedPost<L>` and says
"the name `Loaded<R, N>` is struck" (D69.2). Proposed: rename it
`pub struct Collection<R: Relation>` (Rails' `CollectionProxy#target`), and
`proxy.unloaded()` → `proxy.collection()`.

### F8 (M) Three transaction entry points, one of them twice

`Db::transaction` (inherent, exec.rs:512), `Transact::transaction` (trait, exec.rs:265,
implemented for `Db`, `Transaction`, `Savepoint`, exported in the prelude),
`Db::transaction_as` (:520, other error type), `Db::transaction_boxed` (:542, hidden).
Every example already writes `Ok::<_, Error>(..)`, so the error type is always named.

Proposed: one trait method, generic in the error, no inherent copy:

```rust
pub trait Transact: Primary {
    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = std::result::Result<T, Er>> + Send
    where F: AsyncFnOnce(&Transaction<'_>) -> std::result::Result<T, Er>, Er: From<Error> + Send;
}
```

Remove `transaction_as`; keep `transaction_boxed` hidden until §16.1 is closed by W6
(an axum handler that opens a transaction is the real test).

### F9 (M) Bulk writes refuse the pool; single writes do not

`InsertMany::run`, `returning`, `returning_keys` (write.rs:1051–1091),
`Upsert::run`/`returning` (upsert.rs:370, :387, :408, :425) require
`E: InTransaction`. A hooked single write on `&Db` opens its own transaction
(`impl Suits<MultiStatement> for Db`, exec.rs:344, D87). So `User::insert_many(rows)
.run(&ctx.db)` does not compile in a seed task, while `user.create(&ctx.db)` with
`after_write` does. Rails' `insert_all` needs no block.

Proposed: bound bulk terminals `E: Executor + Suits<MultiStatement>` (as hooked writes);
on `&Db` a run that fits one statement sends one statement, and a chunked run opens its
own transaction. Signature: `pub async fn run<E>(self, db: &E) -> Result<u64> where E:
Executor + Suits<MultiStatement>`.

### F10 (M) `Page` speaks a third pagination vocabulary

query.rs:235 `Page { items, page, per_page, total: i64, total_pages: u64 }`; Loco's
`PagerMeta` and the starter's `dtos::common::Page` say `page, page_size, total_pages,
total_items` (all `u64`). `paginate(0, ..)` is `Error::Validation` (query.rs:653) — a
validation error about no column, where Loco's `PaginationQuery` and kaminari clamp.

Proposed:

```rust
pub struct Page<T> { pub items: Vec<T>, pub page: u64, pub page_size: u64, pub total_items: u64, pub total_pages: u64 }
impl<T> Page<T> { pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U>; }
pub async fn paginate<E: Executor>(self, page: u64, page_size: u64, db: &E) -> Result<Page<L::Output>>; // page 0 ⇒ 1, page_size 0 ⇒ 1
```

### F11 (M) Upsert reuses `update_all` and splits `set`

`UpsertOn::update_all()` upsert.rs:193 means "on conflict, copy every proposed column";
`Changes::update_all(db)` means "bulk `UPDATE … WHERE`". Same name, unrelated meaning.
`UpsertOn::set` :201 / `set_nullable` :214 split by nullability, while changeset
setters take either through `AssignExpr`.

Proposed: `pub fn update_all_columns(self) -> UpsertOn<M, Updating, R>`; one
`pub fn set<C, V, W, I>(self, column: C, value: V) -> UpsertOn<M, Updating, R> where C:
Column<Model = M>, V: AssignExpr<C, W>, V::Out: Within<M, I>`.

### F12 (M) Non-key generated values cannot satisfy the create type-state

`#[key(generate = f)]` exists for keys only. A `NOT NULL` column the application fills
(Loco's `users.pid`, `users.api_key`, any slug or token) is a required slot of
`User::new()`, and `Callbacks::before_create` cannot fill a type-state slot. Every call
site must pass `Uuid::new_v4()`; forgetting is a compile error, which is safe but not
the Rails/Laravel experience (`before_create { self.pid = SecureRandom.uuid }`,
`$attributes`/`creating`).

Proposed field attribute: `#[column(generate = path)]` where `path: fn() -> T`; the
field becomes optional in the create shape and is filled at `create`/`insert_many`
when unset (same code path as `#[key(generate)]`). SPEC §2.3 row.

### F13 (M) No optional setter for PATCH bodies

The changeset setters (macros lib.rs:3122–3160) take a value; an update DTO with
`Option<T>` fields becomes a ladder of `if let Some(v) = p.title { ch = ch.title(v) }`.
Eloquent `fill($request->validated())`, Rails `update(params.compact)`.

Proposed, generated on `PostChanges<T>` and generic over the column so nothing is
string-named:

```rust
pub fn set_some<C, V>(self, column: C, value: Option<V>) -> Self
where C: Column<Model = Post>, V: Into<C::Field>;   // None leaves the column untouched
```

### F14 (M) `#[model]` hard-codes the crate path

The macros emit `::loco_orm::…` (15 `quote!(::loco_orm::__private)` sites in
loco-orm-macros/src/lib.rs, e.g. the `Saved` path at :3078). An app that reaches the ORM
as `loco_rs::orm` (PLAN §1.1) does not compile unless it also lists `loco-orm` in its
own `Cargo.toml` with matching features.

Proposed: `#[model(crate = loco_rs::orm)]`, `#[db_enum(crate = ..)]`,
`migrations!(crate = ..; m…)`; default `::loco_orm`. Loco's generators always emit the
override, so an app has one dependency. (Interim for W6: apps depend on both crates.)

### F15 (L) `find` and `find_many` take keys differently

`Keyed::find(key: impl Into<Self::Key>)` model.rs:571 accepts `7`; `find_many(keys:
impl IntoIterator<Item = Self::Key>)` :590 needs `[Id::new(7), Id::new(8)]`. SPEC §2.7
says `impl Borrow<Self::Key>` for `find`. Proposed: `find_many<K: Into<Self::Key>>(keys:
impl IntoIterator<Item = K>, db: &E)`, and fix the SPEC signature. The guide should
then write `Customer::find(10, db)`, not `Customer::find(Id::new(10), db)`
(querying.md:44).

### F16 (M) Error categories

- `Error::Validation` carries API misuse (`paginate(0, ..)`, query.rs:653) — fixed by F10.
- `Error::Configuration(String)` covers config errors and misuse (`and`/`or` with
  different shapes, §11.1; bad migration definitions §10.4).
- No predicates for the common branches. A Loco handler that wants "404 vs 409 vs 500"
  must match struct variants with `{ .. }`.

Proposed: `impl Error { pub const fn is_not_found(&self) -> bool; pub const fn
is_unique_violation(&self) -> bool; pub fn validation(&self) -> Option<&ValidationErrors>; }`
and a separate `Error::Misuse(&'static str)` for API misuse (keeping `Configuration`
for connect/migration config). `label()` (error.rs:440) stays the stable machine name.

### F17 (L) Four ways to create

`create(db) -> M`, `create_saved(db) -> Saved<M>`, `insert(db) -> u64` (no read-back,
§28), `insert_only` (hidden, write.rs:876), and `update` / `update_saved`. `insert` is
Rails' `insert` (no callbacks, no read-back) and earns its place; `*_saved` exists only
for `previous_changes`. Proposed: keep, but list all in the verb table (F3) with one line
each on why; no rename.

### F18 (L) Stale TODOs and SPEC sentences

`model.rs:738` (dependents run since W2: write.rs:1592 calls `__dependents`),
`query.rs:398` (`join_as` exists, query/alias.rs:55), `raw.rs:8` (migrations exist),
`raw.rs:53` (mis-indented field). SPEC §5.2's `Attach` trait (bool, key argument,
`PureJoin`) describes an API that was never built. Delete or correct each.

### F19 (H) The guide is not a newcomer's guide yet

`docs/guide/querying.md` (2,558 lines):

1. **Stale intro table** :13–34 says `find_each`/`in_batches` are planned
   (`batches`, deferred) — they shipped (§52); says `only`, `rewhere` are "not yet
   implemented" — shipped (query/merge.rs:211, :222); points `unscope` at §48 — it is §50.
2. **§2.2 teaches an API that does not exist** (`batches`, `stream`, :93–122) instead
   of `find_each`/`find_in_batches`, which do.
3. **Order:** headings run 1–48, then 49, 50, 51, 58, 52, 54, 55, 57, 59, 53; there is no
   56. §§27–59 are one-per-unit appendices (bitwise operators, "keys as integers", "a
   has_one through a polymorphic join") between which the everyday material
   (association writers §49, find-or-create §19, scopes §15/§50) is scattered.
4. **Examples are not compiled.** Hidden lines import `loco_orm::guide::bookstore`,
   which does not exist (lib.rs has no `guide` module); PLAN §1.2 promised the guide as
   rustdoc modules with every block a doctest. Only the blocks a unit copied "verbatim"
   into a test are checked.
5. **24 "Not yet implemented" blocks** in querying.md (41 across the four chapters);
   each interrupts the page a newcomer reads first.

Proposed: (a) `#[cfg(doc)] #[doc = include_str!("../docs/guide/querying.md")] pub mod
guide_querying {}` and friends, plus `#[doc(hidden)] pub mod guide { pub mod bookstore;
}` compiled only under `cfg(any(test, doctest))`, so every non-`ignore` block is a
doctest; (b) re-order querying.md to the Rails guide's order, folding §§27–59 into the
section they extend (writers into Associations, find-or-create into §19, batches into
§2.2, merge into §18), with appendices only for PostgreSQL-only operators; (c) move
"Not yet implemented" blocks to one `## Planned` section at the end of each chapter.

### F20 (L) Collection-proxy readers duplicate `Query`

`HasManyOf`/`ThroughManyOf` re-expose 16 readers (`count`, `exists`, `first`, `last`,
`first_n`, `last_n`, `ids`, `find_each`, `find_in_batches`, …; assoc.rs:1226–1340) that
are all `self.query().x(db)`. With F4's "read through `related`", the proxy keeps only
what needs the owner's key in a write (`contains`, `load` → `Collection`) and drops the
rest. Fewer names, nothing lost: `post.related(Post::comments).count(db)`.

### F21 (M) App code cannot spell "an executor that may write `M`" briefly

Every write terminal is bounded `E: Executor + Suits<M::Write>` (e.g. `Record::delete`
model.rs:739). `Suits` lives in `loco_orm::exec` and `__private`, not the prelude, and
`M::Write` is an associated type. A fat-model method that should run on the pool *or*
inside the caller's transaction must be written
`async fn verify<E: Executor + loco_orm::exec::Suits<<User as Model>::Write>>(self, db: &E)`,
so app code will take `&Db` and lose transaction composition.

Proposed (exec.rs, prelude):

```rust
/// An executor that may run a write of `M` (pool, connection, transaction, savepoint as `M` requires).
pub trait Writes<M: Model>: Executor + Suits<M::Write> {}
impl<M: Model, E: Executor + Suits<M::Write>> Writes<M> for E {}
// app: async fn verified(self, db: &impl Writes<User>) -> Result<User>
```

---

## 2. What is good and should not move

- `Model::query/filter/find/find_by/first/last/one/all/count/exists/paginate` with db
  last, `.required()` as the one bang, `Option` for `find_by/first/last`, `Err(NotFound)`
  for `find/one` — exactly Rails/Eloquent semantics with Rust's `?` (§12 #9).
- `post.change().title(..).update(db)` and `Post::new().title(..).create(db)`: typed,
  no hidden dirty state, and the call site shows what is written.
- Typed `Cond<S>` with `&`, `|`, `!` and `filter(Option<Cond>)` for dynamic filters
  (querying.md §3.4) — better than both AR and Eloquent.
- Migrations as recorded, reversible `change` (§10) and the `Migrator` runner.

---

## 3. Ranked changes, one Sonnet unit per group

Each group is self-contained, compiles on its own, and updates SPEC, the guide section it
touches and the tests that call the changed signatures. Order = rank. Groups 1–3 should
land before W6 unit B/C pass their friction logs back (w6-plan §5), because those apps
would otherwise be written against the old spellings.

| Rank | Group | Findings | Owned files |
|---|---|---|---|
| 1 | **AU1 — argument order and result shapes of association proxies** | F1, F2 (proxy part), F4 (proxy removals: `query`, `destroy`, `destroy_all`, `one`, `many`, `is_empty`), F20 | `loco-orm/src/write/assoc.rs`, `loco-orm/src/query.rs` (add `find_or_create_by`), `loco-orm/tests/w1_features.rs`, `w2_features.rs`, `y1_features.rs` and any test that calls a proxy writer (grep `assoc(`), SPEC §5.2.1–5.2.3, guide querying §49, §52, §58 |
| 2 | **AU2 — habtm on the proxy** | F4 (habtm `HabtmOf`; remove `Record::attach/detach/reattach/reattach_ids`), F2 (habtm results) | `loco-orm/src/model.rs` (Record), `loco-orm/src/write/assoc.rs` (new `HabtmOf` block — coordinate: run after AU1 merges), `loco-orm/src/write.rs` (`attach_join` etc. stay as internals), `loco-orm-macros/src/lib.rs` (only if `Assoc` impls are macro-emitted), tests that call `attach`/`reattach` (grep), SPEC §5.2, guide §43, §58 |
| 3 | **AU3 — prelude and names** | F5 (`Hooks`→`Callbacks`, `#[model(callbacks)]`), F6 (prelude, `loco_orm::sql`), F7 (`Loaded`→`Collection`), F18 | `loco-orm/src/lib.rs`, `loco-orm/src/model.rs` (trait rename), `loco-orm/src/write/assoc.rs` (`Collection` rename only — after AU2), `loco-orm-macros/src/lib.rs` (`hooks` keyword), every test file via `sed` (mechanical), SPEC §2.2, §6.9, §11, guide basics §hooks |
| 4 | **AU4 — writes: bulk on the pool, generated columns, PATCH setter, upsert names** | F9, F11, F12, F13 | `loco-orm/src/write.rs` (`InsertMany` bounds), `loco-orm/src/upsert.rs`, `loco-orm-macros/src/lib.rs` (`#[column(generate)]`, `set_some`), new `loco-orm/tests/au4_features.rs`, SPEC §2.3, §6.1–6.3, guide basics §create/update |
| 5 | **AU5 — reads and errors: Page, find_many, transaction, Error helpers** | F8, F10, F15, F16, F21 | `loco-orm/src/query.rs` (`Page`, `paginate`), `loco-orm/src/model.rs` (`find_many`), `loco-orm/src/exec.rs` (`Transact`, `Writes`), `loco-orm/src/error.rs`, tests that read `page.total`/`per_page` or call `transaction_as` (grep), SPEC §4.7, §7.2, §8, guide querying §2.1, §6 |
| 6 | **AU6 — the verb table and the guide** (docs only, last: it describes 1–5) | F3, F17, F19 | `loco-orm/SPEC.md` §11, §12, §16; `loco-orm/docs/guide/*.md`; `loco-orm/src/lib.rs` (doc-only `guide_*` modules and `#[doc(hidden)] guide::bookstore` under `cfg(doctest)`); new `scripts/orm/verb_table.py` (rustdoc-JSON diff) |
| — | **F14 (`crate =` override)** goes with W6 unit A (w6-plan §5), not here. | | |

Order: AU1 → AU2 → AU3 serially (they share `write/assoc.rs`, `model.rs` and the
macro crate); then AU4 ∥ AU5 (disjoint: AU4 owns `write.rs`, `upsert.rs`, the macros;
AU5 owns `query.rs`, `model.rs`, `exec.rs`, `error.rs`); AU6 last. The D135 reviewer
checks every group against R1–R4.

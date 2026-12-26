# Batch 7 — API fixes: architect brief

Architect: Opus (D135). Date 2026-12-06. Branch `claude/zen-cerf-rrf4oa` at `91a2876`
(verify 36 green), with `claude/orm-unit-c2b` at `a475955` (C2b, D146, not merged yet) read
as the state `write/assoc.rs` and `model.rs` will be in.

Inputs: `coord/api-audit-1.md` (F1–F21, groups AU1–AU6), `coord/w6-friction.md` (A1–A11,
B1–B17, C1–C20), `coord/w6-plan.md` §6 (G1–G16), HANDOFF "Next actions" (typed validation
error kind; one catalog reader instead of `render/reflect.rs` + `render/reflect_table.rs`),
`loco-orm/SPEC.md` §11 (verb table) and `loco-orm/src/lib.rs` (prelude).

Out of scope: the sea-query replacement (another architect owns `render/mod.rs`,
`render/ddl.rs`, `render/insert_select.rs`). No unit here edits those three files except the
one line named in B7-S. `with_count` (G11) needs a new render node and waits for that work.

Rules every unit follows (audit R1–R4, kept): `db` is the last argument, only a closure may
follow it; one verb has one result shape; one way to do a thing; the prelude holds the names
app code writes, method-carrier traits are imported `as _`. No backwards compatibility:
change signatures outright and port every call site (loco-orm tests, conformance tests and
models, examples, loco-rs seam, guide, SPEC).

---

## 1. Every finding against the current code

Status: **fixed** (already in the code: drop), **open → unit**, **loco-rs** (seam or Loco
side, not loco-orm; listed so nothing is lost), **none** (no change wanted).

### 1.1 API audit 1

| # | Finding | Status today | Where it goes |
|---|---|---|---|
| F1 | proxies take `db` first | open: every writer of `HasManyOf`, `HasOneOf`, `BelongsToOf`, `ThroughManyOf`, `ThroughOneOf` and C2b's new `HabtmOf` (`push(db, ..)`, `push_with(db, ..)`, `delete_all(db, how)`, `contains(db, child)`, ...) | B7-P |
| F2 | one verb, several result shapes | proxy part open: `first_or_create` / `find_or_create_by` answer `Target` on the proxies, `(M, bool)` on `Query`; `replace` / `set_ids` answer `Vec<Target>` on `HasManyOf`, `u64` on through/habtm; proxy `one`/`many` are booleans. `Query::find_or_create_by` missing. Habtm part **fixed differently** by D128/D146: `HabtmOf::push -> ()`, `delete -> u64`, as the other proxies; the audit's `bool` is dropped (a habtm `<<` may link twice, as Rails) | B7-P (proxy), B7-E (`Query`) |
| F3 | verb table stale | open: SPEC §11 still says HABTM / STI / `sync` "not provided" (2869, 2875, 2880), §12 #27, §16 "Nothing here was compiled" (3020) | B7-V |
| F4 | two ways to work a relation | habtm part **fixed** by C2b (D146: `Record::attach/detach/reattach/reattach_ids` removed, `HabtmOf` is the one writer; `HabtmOf::destroy*`, `ThroughManyOf::destroy_all` dropped). Open: proxy `query()` duplicates `related`, `HasManyOf::destroy` / `destroy_all` duplicate `Record::delete` / `delete_all(Dependent::Delete)` | B7-P |
| F5 | `Hooks` collides with Loco's `Hooks` | open (`model.rs:368`, `#[model(hooks)]` macros :400). `Error`/`Result`/`Json`/`Query` are shadowed by the seam (W6-A): **fixed** | B7-M |
| F6 | prelude of 99 names | open (lib.rs prelude unchanged, plus `Reflect`, `Chain`, `NestedMany`, `TableAlias` added since) | B7-V |
| F7 | `Loaded` names two things | open (`write/assoc.rs` `Loaded<R>`, `unloaded()`) | B7-P |
| F8 | three transaction entry points | open (`Db/Transaction/Savepoint::transaction_as`, `Db::transaction_boxed`, trait `Transact`). G14 is **settled** (B17: a handler transaction compiles under `#[debug_handler]`), so `transaction_boxed` goes too | B7-E |
| F9 | bulk writes refuse the pool | open (`InsertMany::run/returning/returning_keys`, `Upsert` bulk `run/returning`: `E: InTransaction`) | B7-W |
| F10 | `Page` vocabulary, `paginate(0)` is a validation error | open (`per_page`, `total: i64`; query.rs:707). D152 added `From<loco_orm::Page<T>> for Pager` on the loco-rs side only | B7-E |
| F11 | upsert `update_all` / `set_nullable` | open (upsert.rs:200, :221) | B7-W |
| F12 | non-key generated columns | open | B7-M |
| F13 | no PATCH setter | open | B7-M |
| F14 | macros hard-code `::loco_orm` | open (macros :3412 and the rest) | B7-M |
| F15 | `find` vs `find_many` keys | `find` **fixed** (`impl From<K> for Id<M, K>`, types.rs:397: `Post::find(7, db)` compiles). `find_many` still wants `Self::Key`; the guide still writes `Customer::find(Id::new(10), db)` | B7-M (`find_many`), B7-V (guide) |
| F16 | error categories | predicates open. `paginate(0)` misuse goes with F10. `Error::Misuse` is **dropped**: after F10 no common misuse path is left that callers branch on; `Configuration(String)` keeps the rest | B7-E |
| F17 | four ways to create | none in code; verb-table rows | B7-V |
| F18 | stale TODOs and SPEC sentences | open: `model.rs:761` (dependents run), `query.rs:455` (`join_as` exists in `query/alias.rs:55`), `raw.rs:8` (migrations exist), SPEC §5.2 `trait Attach` (1229). Each unit deletes the stale TODOs in the files it owns; SPEC and `raw.rs` go to B7-V | owners, B7-V |
| F19 | guide not a newcomer's guide | open (querying.md 19 "Not yet implemented", 41 across four chapters; no compiled guide modules) | B7-V |
| F20 | proxy readers duplicate `Query` | open (`collection_reads!`: 16 readers) | B7-P |
| F21 | no short bound for "may write `M`" | open | B7-E |

### 1.2 W6 friction rows

| Row | Status today | Where it goes |
|---|---|---|
| A1 typed error kind for 422 bodies (also HANDOFF follow-up) | open: `ValidationErrors::entries` is `pub(crate)`, `ErrorKind` has no stable code; loco-rs `src/validation.rs:135` sniffs messages | B7-E (+ loco-rs `src/validation.rs`) |
| A2 SQLite pragmas | loco-orm **fixed** (D145: `ConnectOptions::pragma`, `journal_mode`, `synchronous`); loco-rs `src/orm/db.rs:38` still rejects `sqlite.pragmas`. `connect_timeout` is **dropped**: sqlx's `acquire_timeout` bounds the connect and the seam already maps `connect_timeout` to it | B7-E (loco-rs `db.rs` wiring) |
| A3 `db create` | open: the seam matches SQLSTATE `42P04` itself | B7-E |
| A4 `delete_all` in a generic helper | open (F21) | B7-E |
| A5 seed with ids | open (G4) | B7-W (records as rows), B7-E (`reset_key_sequence`), B7-V (seam `db::seed`) |
| A6 clock stands still after travel | loco-rs (`src/orm/clock.rs`) | — |
| A7 `Db: Debug` | open | B7-E |
| A8 `Error: Clone` | open (`#[derive(Debug)]` only, error.rs:401) | B7-E |
| A9 `select` collision | loco-rs | — |
| A10 `migrate::State` vs axum `State` | open | B7-S |
| A11 status table | open | B7-S (`Display`), B7-V (seam uses it) |
| B1 direct `loco-orm` dep, `uuid`/`chrono` features | serde on `chrono`/`uuid` **fixed** (N2, loco-orm Cargo.toml); `uuid/v4` and the `crate =` override open | B7-M |
| B2 `transaction_as` name | open (F8: one generic `transaction`) | B7-E |
| B3 `#[validate(email)]` | open | B7-M |
| B4 `message =` on every rule | open (only `presence`/`absence`/`unique` take it) | B7-M |
| B5, B7 `required()` in `ModelResult` fns, testing prelude | loco-rs (`testing::prelude` re-exports `Required`; `ModelResult` stays Loco's) | B7-V (seam line) |
| B6 seed fixtures | open (G4) | as A5 |
| B8 `pid`/`api_key` generated | open (G5) | B7-M |
| B9 `Taken` → 409 | open: needs `ValidationErrors::has_kind` | B7-E |
| B10, C11 page mapping | open (F10) | B7-E |
| B11, B13, B14, B15, B17 | none | — |
| B12 `Hooks::migrations` | none (generator emits it) | — |
| B16 `doctor` sea-orm-cli check | loco-rs | — |
| C1 direct dep | open (G1) | B7-M |
| C2 naming the eager-loaded row | open. The type cannot be named from the query on stable Rust (no `typeof`/TAIT); what can be fixed is the nesting: `Nested<post::comments, (comment::author,)>` instead of `Include<post::comments, (Include<comment::author>, ())>`, and `With` made public | B7-E |
| C3 helper on pool or caller's transaction | open (F21) | B7-E |
| C4 `find_or_create_by` | `Query::first_or_create -> (M, bool)` **fixed** (query.rs:1261). `find_or_create_by` and the race-safe `create_or_find_by` open | B7-E |
| C5 slug from title in a callback | open (G6). A sync callback can now `Draft::set` (model.rs:560), but the create shape still requires the slot | B7-M |
| C6 PATCH ladder | open (G7) | B7-M |
| C7 Rust-written seeds | as A5 | B7-W, B7-E, B7-V |
| C8 testing prelude | loco-rs | B7-V (seam line) |
| C9 `sum` and 1-tuple `select` | open (`projection_tuple!` starts at 2, query.rs:974) | B7-E |
| C10 `paginate(0)` is 422 | open (F10: clamp) | B7-E |
| C12 `Timestamp` serde | **fixed** (loco-orm enables `chrono/serde` since N2) | — |
| C13 `Post::find(Id::new(id))` | **fixed** in code (`find(7, db)` compiles); the example and the guide still wrap | B7-V |
| C14, C16, C17, C19, C20 | loco-rs / none | — |
| C15 µs truncation vs frozen clock | loco-rs (Loco's `ctx.clock.freeze` should round to µs) | — |
| C18 `find_each` on a query | **fixed**: `Query::find_each(size, db, each)` exists (query.rs:821); the guide still teaches `batches` | B7-V (guide) |

### 1.3 W6 plan gaps

| Gap | Status | Where |
|---|---|---|
| G1 crate path | open | B7-M |
| G2 prelude collisions | four **fixed** by the seam; `Hooks` open | B7-M |
| G3 pragmas, connect timeout | **fixed** in loco-orm (D145); seam wiring open | B7-E |
| G4 records with keys, sequence reset | open | B7-W, B7-E, B7-V |
| G5, G6 generated / callback-filled columns | open | B7-M |
| G7 PATCH setter | open | B7-M |
| G8 `Page` names | open | B7-E |
| G9 bulk on the pool | open | B7-W |
| G10 `Writes<M>` | open | B7-E |
| G11 `with_count` | open, **not in batch 7** (needs a render node; after the sea-query replacement) | — |
| G12 drift registry | loco-orm side **fixed** (`SchemaReader::check_schema::<M>`, migrate/drift.rs:71); `Hooks::check_schema` is W6-D | — |
| G13 `Serialize` | model **fixed** (seam test `a_model_can_derive_serialize`); loaded wrappers untested | B7-M |
| G14 transaction in a handler | **fixed** (B17) | — |
| G15 `#[db_enum(int)]` | open, no app needs it; not in batch 7 | — |
| G16 `db schema` | **fixed** by X1 (D150 dump) | — |

### 1.4 HANDOFF follow-ups

| Follow-up | Where |
|---|---|
| typed error kind on validation errors | B7-E (A1) |
| one catalog reader (`render/reflect.rs` + `render/reflect_table.rs`) | B7-S |
| S2's two MySQL-only rows `deferred` → `na` | B7-S (manifest rows, `decision = "D160"`) |
| example PG tests must create/drop their own database | not API; B7-V does it while it touches the examples' test support |

---

## 2. Units

Six code-owned units, decisions **D156–D161** in this order. B7-P, B7-W, B7-M, B7-E and
B7-S run in parallel (B7-P once C2b is merged). B7-V runs last.

### File ownership

| File | Owner |
|---|---|
| `loco-orm/src/write/assoc.rs` | B7-P |
| `loco-orm/src/write.rs`, `upsert.rs`, `insert_select.rs` | B7-W |
| `loco-orm-macros/src/lib.rs`, `migration_list.rs`; `loco-orm/src/model.rs`, `validate.rs`, `write/callbacks.rs`; `loco-orm/Cargo.toml` | B7-M |
| `loco-orm/src/query.rs`, `query/*.rs`, `exec.rs`, `exec/*.rs`, `error.rs`, `load.rs`; loco-rs `src/validation.rs`, `src/orm/db.rs`, `src/controller/views/pagination.rs` | B7-E |
| `loco-orm/src/render/reflect.rs`, `render/reflect_table.rs` (deleted), `migrate/reflect.rs`, `migrate/dump.rs`, `migrate/runner.rs`, `migrate/tasks.rs` | B7-S |
| `loco-orm/src/lib.rs` prelude, `raw.rs`, `SPEC.md` §11/§12/§16, `docs/guide/*`, `scripts/orm/verb_table.py`; loco-rs `src/prelude.rs`, `src/testing/prelude.rs` | B7-V |

Shared files, edited only line-locally and hand-unioned at merge (the existing practice):

- `loco-orm/src/lib.rs` re-export lines: B7-P renames `Loaded` → `Collection` (root,
  prelude, `__private`); B7-M renames `Hooks` → `Callbacks`; B7-E adds `Writes`, `Nested`,
  `With` at the crate root; B7-S renames `State` → `MigrationState` where re-exported. Nobody
  else touches lib.rs before B7-V.
- Call sites in `loco-orm/tests/*.rs`, `loco-orm-conformance/{src,tests}/**`, `examples/**`:
  each unit ports the calls its signature change breaks. Different units change different
  tokens on different lines (proxy argument order vs `impl Hooks for` vs `.per_page`), so
  `merge_resolve.py` and git's line merge handle them. Each unit adds its **own** new test
  file; no unit adds tests to another's file.
- `SPEC.md`: each unit edits only the section of its API (named below); §11 is B7-V's.
- `DECISIONS.md`: one table row + `decisions/D15x.md` per unit.

### Order dependencies

1. **C2b (D146) merges before B7-P starts**: both rewrite `write/assoc.rs`.
2. **B7-V starts after B7-P, B7-W, B7-M, B7-E and B7-S are merged**: the prelude, the verb
   table and the guide describe their final names, and the seam's `db::seed` needs B7-W's
   records-as-rows and B7-E's `reset_key_sequence`.
3. No other order. B7-W does not need B7-E's `Writes<M>` (it bounds on `Suits<MultiStatement>`
   directly); B7-P does not need B7-E's `Query::find_or_create_by` (the proxy keeps its own
   query); B7-M's `find_many` change compiles with the existing callers in `assoc.rs`
   (`K = Key` is `Into<Key>`).

---

### B7-P — association proxies (D156)

Closes audit F1, F2 (proxy part), F4 (remainder), F7, F20. No B/C row (the apps used `related`
and C2b already moved the blog's habtm call); it changes the call sites C2b wrote.

**Owns** `loco-orm/src/write/assoc.rs`. SPEC §5.2.1–§5.2.4; guide sections on association
writers (querying §49, §58, §63 as numbered today).

Signatures (`E` is bounded as today: `Executor + Suits<<T as Model>::Write>` with `T` the
written model; only the argument order and the result types change):

```rust
// HasManyOf<'_, R>
pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target>;                // unchanged
pub async fn create<E, N: PartialRow<R::Target>>(&self, new: N, db: &E) -> Result<R::Target>;
pub async fn push<E>(&self, child: &R::Target, db: &E) -> Result<R::Target>;
pub async fn delete<E>(&self, child: &R::Target, db: &E) -> Result<u64>;
pub async fn clear<E>(&self, db: &E) -> Result<u64>;
pub async fn replace<E>(&self, children: &[R::Target], db: &E) -> Result<u64>;            // was Vec<Target>
pub async fn set_ids<E, K>(&self, ids: impl IntoIterator<Item = K> + Send, db: &E) -> Result<u64>
    where K: Into<<R::Target as Keyed>::Key>;                                              // was Vec<Target>
pub async fn delete_all<E>(&self, how: Dependent, db: &E) -> Result<u64>;
pub async fn first_or_create<E, N>(&self, new: N, db: &E) -> Result<(R::Target, bool)>;   // true = created
pub async fn find_or_create_by<E, N, C, I>(&self, condition: C, new: N, db: &E) -> Result<(R::Target, bool)>
    where C: IntoCond<R::Target, I>, N: PartialRow<R::Target>;
// removed: destroy (use `child.delete(db)`), destroy_all (use `delete_all(Dependent::Delete, db)`)

// HasOneOf<'_, R>
pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>>;             // unchanged
pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>;
pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<R::Target>;
pub async fn clear<E>(&self, db: &E) -> Result<bool>;

// BelongsToOf<'_, R>
pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<R::Source>;
pub async fn create<E, N>(&self, new: N, db: &E) -> Result<(R::Source, R::Target)>;
pub async fn clear<E>(&self, db: &E) -> Result<R::Source>;

// ThroughManyOf<'_, R>
pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>;
pub async fn create_with<E, N, J>(&self, new: N, join: J, db: &E) -> Result<R::Target>;
pub async fn push<E>(&self, target: &R::Target, db: &E) -> Result<R::Join>;
pub async fn push_with<E, N>(&self, target: &R::Target, join: N, db: &E) -> Result<R::Join>;
pub async fn delete<E>(&self, target: &R::Target, db: &E) -> Result<u64>;
pub async fn destroy<E>(&self, target: &R::Target, db: &E) -> Result<u64>;   // kept: destroys join rows whatever `dependent` says
pub async fn clear<E>(&self, db: &E) -> Result<u64>;
pub async fn replace<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>;
pub async fn set_ids<E, K>(&self, ids: impl IntoIterator<Item = K> + Send, db: &E) -> Result<u64>
    where K: Into<<R::Target as Keyed>::Key>;
pub async fn delete_all<E>(&self, how: Dependent, db: &E) -> Result<u64>;
pub async fn first_or_create<E, N>(&self, new: N, db: &E) -> Result<(R::Target, bool)>;
pub async fn find_or_create_by<E, N, C, I>(&self, condition: C, new: N, db: &E) -> Result<(R::Target, bool)>; // new: the has_many one already exists

// ThroughOneOf<'_, R>
pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<R::Join>;
pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>;
pub async fn clear<E>(&self, db: &E) -> Result<bool>;

// HabtmOf<'_, R>   (C2b, D146)
pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>;
pub async fn push<E>(&self, target: &R::Target, db: &E) -> Result<()>;
pub async fn push_all<E>(&self, targets: &[R::Target], db: &E) -> Result<()>;
pub async fn delete<E>(&self, target: &R::Target, db: &E) -> Result<u64>;
pub async fn delete_all_of<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>;
pub async fn clear<E>(&self, db: &E) -> Result<u64>;
pub async fn replace<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>;
pub async fn set_ids<E, K>(&self, ids: impl IntoIterator<Item = K> + Send, db: &E) -> Result<u64>
    where K: Into<<R::Target as Keyed>::Key>;
pub async fn first_or_create<E, N>(&self, new: N, db: &E) -> Result<(R::Target, bool)>;
pub async fn find_or_create_by<E, N, C, I>(&self, condition: C, new: N, db: &E) -> Result<(R::Target, bool)>; // new

// collection_reads! (HasManyOf, ThroughManyOf, HabtmOf): only what needs the owner's key
pub async fn load<E: Executor>(&self, db: &E) -> Result<Collection<R>>;
pub async fn contains<E: Executor>(&self, child: &R::Target, db: &E) -> Result<bool>;
pub fn collection(&self) -> Collection<R>;                                                 // was unloaded()
// removed: query, count, exists, is_empty, many, one, first, last, first_n, last_n, ids,
// find_each, find_in_batches — write `owner.related(rel).<verb>(..)`.

// Loaded<R> renamed:
pub struct Collection<R: Relation> { /* unchanged */ }
```

`replace` and `set_ids` answer, on every proxy, how many links they added (rows retargeted on
a `has_many`, join rows inserted on a through/habtm). The guide says to read the collection
with `related` afterwards.

**Tests** — new `loco-orm/tests/b7p_features.rs`, both dialects:
`proxy_writers_take_db_last` (compile test calling every writer above, plus a trybuild
`ui/b7p_db_first.rs` that fails on the old order); `first_or_create_reports_created` (true
then false, same row, on has_many, through and habtm); `find_or_create_by_on_through_and_habtm`;
`replace_answers_links_added` (has_many, through, habtm with the same inputs);
`collection_is_the_loaded_type` (`load`, `collection().append`, `contains`); statement
snapshots of `set_ids` unchanged from today's. Port every conformance row that used a removed
reader to `related(rel)` without changing what it asserts (the ratchet must stay green).

### B7-W — writes: bulk on the pool, records as rows, upsert names (D157)

Closes audit F9, F11; G9; G4 first half. Friction rows: A5, B6, C7 (with B7-E and B7-V).

**Owns** `loco-orm/src/write.rs`, `upsert.rs`, `insert_select.rs`. SPEC §6.1–§6.3 (bulk and
upsert); guide basics §create, querying §upsert.

```rust
// write.rs — bulk inserts run on the pool; a run that needs more than one statement
// opens its own transaction there (the D87 rule hooked single writes already follow).
impl<M: Writable> InsertMany<M> {
    pub async fn run<E>(self, db: &E) -> Result<u64>
        where E: Executor + Suits<MultiStatement>;
    pub async fn returning<E>(self, db: &E) -> Result<Vec<M>>
        where E: Executor + Suits<MultiStatement>;
    pub async fn returning_keys<E>(self, db: &E) -> Result<Vec<M::Key>>
        where E: Executor + Suits<MultiStatement>;
}

// A whole record is a row to insert: every column as the record holds it, key and
// timestamps included (fixtures, seeds, copies). `User::insert_many(users).run(&db)`.
impl<M: Model> NewRow<M> for M;

// upsert.rs
impl<M: Writable, S: CanUpdate, R> UpsertOn<M, S, R> {
    pub fn update_all_columns(self) -> UpsertOn<M, Updating, R>;           // was update_all
    pub fn set<C, V, W, I>(self, column: C, value: V) -> UpsertOn<M, Updating, R>
        where C: Column<Model = M>, V: AssignExpr<C, W>, V::Out: Within<M, I>;   // takes NULL too
    // removed: set_nullable
}
impl<M: Writable> Upsert<M, Bulk> {
    pub async fn run<E>(self, db: &E) -> Result<u64> where E: Executor + Suits<MultiStatement>;
    pub async fn returning<E>(self, db: &E) -> Result<Vec<M>> where E: Executor + Suits<MultiStatement>;
}
```

The record row skips `#[column(generate)]` filling and STI defaults (the record already has
the values) and runs no validation, as `insert_many` today. `UpsertOn::update(columns)` is unchanged.

**Tests** — new `loco-orm/tests/b7w_features.rs`, both dialects: `insert_many_runs_on_the_pool`
(one chunk: one statement, no `BEGIN` in the statement log; three chunks via a small bind
limit: `BEGIN`…`COMMIT` around them; a failing third chunk leaves no row);
`insert_many_of_records_keeps_keys_and_timestamps`; `upsert_runs_on_the_pool`;
`upsert_set_takes_null` (one `set` with `None` and with a value); `update_all_columns_sql`
snapshot equal to today's `update_all` snapshot.

### B7-M — model macros and the model traits (D158)

Closes audit F5, F12, F13, F14, F15 (`find_many`); G1, G2 (`Hooks`), G5, G6, G7, G13 (loaded
wrappers). Friction rows: B1, B3, B4, B8, C1, C5, C6.

**Owns** `loco-orm-macros/src/lib.rs`, `loco-orm-macros/src/migration_list.rs`,
`loco-orm/src/model.rs`, `validate.rs`, `write/callbacks.rs`, `loco-orm/Cargo.toml`. SPEC
§2.2–§2.4, §6.9; guide basics (models, validations, callbacks).

```rust
// model.rs — the trait is renamed; the struct switch follows.
pub trait Callbacks: Record { /* the methods of today's Hooks, unchanged */ }
//   #[model(callbacks)]   (was #[model(hooks)]; `hooks` becomes a compile error naming the new word)

// Keyed
fn find_many<E: Executor, K: Into<Self::Key>>(keys: impl IntoIterator<Item = K>, db: &E)
    -> impl Future<Output = Result<Vec<Self>>> + Send;

// Crate path, default `::loco_orm`:
//   #[model(crate = loco_rs::orm)]  #[db_enum(crate = ..)]  #[sti_enum(crate = ..)]
//   migrations!(crate = loco_rs::orm; m20240101_create_posts, ..)

// Columns the create shape does not require:
//   #[column(generate = path)]  path: fn() -> T. Filled before validation when the caller
//                                left it unset (`#[column(generate = Uuid::new_v4)] pid`).
//   #[column(generate)]          no default: a `before_validation` / `before_create` callback
//                                fills it with `Draft::set`; still unset at the INSERT is
//                                `Error::Validation` (`ErrorKind::Blank`) and no statement runs.
// A value the caller sets wins in both forms. `insert_many` shapes fill `generate = path`
// columns the same way.

// PATCH setter, generated on every changeset `<Model>Changes<..>`:
pub fn set_some<C, V>(self, column: C, value: Option<V>) -> Self
    where C: Column<Model = Post>, V: Into<C::Field>;          // None leaves the column untouched

// Validation rules (validate.rs + macro):
pub fn email(value: Option<&str>) -> Option<ErrorKind>;       // #[validate(email)]
pub fn url(value: Option<&str>) -> Option<ErrorKind>;         // #[validate(url)]  (http/https, a host)
pub fn uuid(value: Option<&str>) -> Option<ErrorKind>;        // #[validate(uuid)]
pub fn format_str(value: Option<&str>, ok: fn(&str) -> bool) -> Option<ErrorKind>;
//   #[validate(format = f)] on a String column takes `fn(&str) -> bool` (no `&String`, no clippy allow).
//   `message = ".."` on every rule: length, range, inclusion, exclusion, format, email, url,
//   uuid, custom (presence/absence/unique already have it). The kind stays typed; only the
//   text changes (ValidationErrors::add_kind_with).

// Loaded wrappers: `#[model]` emits
impl<L> serde::Serialize for <generated loaded wrapper><L>
    where Post: serde::Serialize, /* each loaded value */: serde::Serialize;
// (flattened: the model's fields, then one field per loaded relation by its name)
```

`loco-orm/Cargo.toml` enables `uuid`'s `v4` feature, so `Uuid::new_v4()` needs no app
dependency (B1). The stale TODO at `model.rs:761` goes.

**Tests** — new `loco-orm/tests/b7m_features.rs`, both dialects: `callbacks_trait_runs`
(rename only; one `before_create`); `generate_path_fills_unset_column` and
`generate_keeps_given_value`; `generate_without_path_needs_a_callback` (Err `Blank`, no
statement in the log; a callback that sets it creates the row); `set_some_none_is_untouched`
(statement snapshot shows only the `Some` columns); `find_many_takes_raw_keys`
(`Post::find_many([1, 2], db)`); `validate_email_url_uuid`; `message_on_length_and_format`
(kind is `TooShort`, message is the custom text); `loaded_wrapper_serializes` (JSON snapshot).
trybuild: `ui/b7m_crate_path.rs` (a crate that reaches the ORM only as `my_reexport::orm` with
`#[model(crate = my_reexport::orm)]` compiles), `ui/b7m_hooks_keyword.rs` (old keyword: error
names `callbacks`).

### B7-E — reads, transactions, executors, errors (D159)

Closes audit F2 (`Query` part), F8, F10, F16, F21; G3 (seam wiring), G4 second half, G8, G10;
HANDOFF typed error kind. Friction rows: A1, A2, A3, A4, A7, A8, B2, B9, B10, C2, C3, C4,
C9, C10, C11.

**Owns** `loco-orm/src/query.rs`, `query/*.rs`, `exec.rs`, `exec/*.rs`, `error.rs`, `load.rs`;
loco-rs `src/validation.rs`, `src/orm/db.rs`, `src/controller/views/pagination.rs`; the
examples' `dtos/common.rs` and the `transaction_as` call in `examples/orm_saas`. SPEC §4.7,
§5.3, §7, §8; guide querying §pagination, §transactions, §calculations.

```rust
// exec.rs — one transaction verb, generic in the block's error type.
pub trait Transact: Primary {
    type Tx<'a>: InTransaction + Primary;
    fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = std::result::Result<T, Er>>
        where F: AsyncFnOnce(&Self::Tx<'_>) -> std::result::Result<T, Er>, Er: From<Error>;
}
impl Db          { pub async fn transaction<F, T, Er>(&self, f: F) -> std::result::Result<T, Er>
                       where F: AsyncFnOnce(&Transaction<'_>) -> std::result::Result<T, Er>, Er: From<Error>; }
impl Transaction<'_> { /* same, block gets &Savepoint<'_> */ }
impl Savepoint<'_>   { /* same */ }
// removed: transaction_as (Db, Transaction, Savepoint), transaction_boxed

/// An executor that may run a write of `M`: the pool (opening a transaction when `M`'s
/// write needs one), a connection, a transaction or a savepoint, as `M` requires.
pub trait Writes<M: Model>: Executor + Suits<M::Write> {}
impl<M: Model, E: Executor + Suits<M::Write>> Writes<M> for E {}

impl Db {
    /// `rails db:create`: true when created, false when it already existed. PostgreSQL
    /// connects to the server's `postgres` database; SQLite creates the file.
    pub async fn create_database(url: &str) -> Result<bool>;
    /// `rails db:drop`: true when dropped, false when there was none (SQLite removes the
    /// file and its `-wal`/`-shm`).
    pub async fn drop_database(url: &str) -> Result<bool>;
    /// After inserting rows with explicit keys: PostgreSQL `setval` of `M`'s key sequence
    /// to `MAX(key)`; SQLite does nothing.
    pub async fn reset_key_sequence<M: Keyed>(&self) -> Result<()>;
}
impl fmt::Debug for Db;          // dialect, pool status; never the URL's password

// query.rs
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u64,
    pub page_size: u64,      // was per_page
    pub total_items: u64,    // was total: i64
    pub total_pages: u64,
}
impl<T> Page<T> { pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U>; }
impl<M, S, L> Query<M, S, L> {
    /// page 0 is page 1, page_size 0 is 1 (kaminari, Loco's PaginationQuery); never an error.
    pub async fn paginate<E: Executor>(self, page: u64, page_size: u64, db: &E) -> Result<Page<L::Output>>;
    pub async fn sum<X, I, E>(self, expr: X, db: &E) -> Result<Option<<X::Type as Summable>::Sum>>
        where X: IntoExpr, X::Type: Summable, X::Scope: Within<S, I>, E: Executor;
    pub async fn minimum<X, I, E>(self, expr: X, db: &E) -> Result<Option<X::Type>> where /* same */;
    pub async fn maximum<X, I, E>(self, expr: X, db: &E) -> Result<Option<X::Type>> where /* same */;
    pub async fn average<X, I, E>(self, expr: X, db: &E) -> Result<Option<f64>> where /* same */;
}
impl<M: Writable, S, L> Query<M, S, L> {
    /// First row matching `condition`, else create from `new` (scope pinned by the query):
    /// `(row, true)` when created.
    pub async fn find_or_create_by<E, N, C, I>(self, condition: C, new: N, db: &E) -> Result<(M, bool)>
        where E: Writes<M>, C: IntoCond<M, I>, N: PartialRow<M>;
    /// Rails `create_or_find_by`: INSERT first (in a savepoint), on a unique violation read
    /// the row matching `condition`. Race-safe where `find_or_create_by` is not.
    pub async fn create_or_find_by<E, N, C, I>(self, condition: C, new: N, db: &E) -> Result<(M, bool)>
        where E: Writes<M>, C: IntoCond<M, I>, N: PartialRow<M>;
}
// select of one expression in a 1-tuple: projection_tuple!((P1, I1)) — `select((sum(x),))` decodes to `(T,)`.

// load.rs
pub type With<M, R> = <<R as LoadList<M>>::Set as LoadSet<M>>::Output;   // no longer #[doc(hidden)]
/// A relation loaded with relations of its own, in the flat form `With` takes:
/// `post::With<(post::author, Nested<post::comments, (comment::author,)>)>`.
pub type Nested<R, L> = Include<R, <L as LoadList<<R as Relation>::Target>>::Set>;

// error.rs
#[derive(Clone, Debug)] pub enum Error { /* unchanged variants */ }
impl Error {
    pub const fn is_not_found(&self) -> bool;          // NotFound
    pub const fn is_unique_violation(&self) -> bool;   // UniqueViolation
    pub fn validation(&self) -> Option<&ValidationErrors>;
}
impl ErrorKind {
    /// Rails' error type: "blank", "present", "too_short", "too_long", "wrong_length",
    /// "greater_than_or_equal_to", "less_than_or_equal_to", "inclusion", "exclusion",
    /// "invalid", "taken", "custom".
    pub const fn code(&self) -> &'static str;
}
impl ValidationErrors {
    /// Every failure: name, kind, message (Rails `errors.details` with messages).
    pub fn details(&self) -> impl Iterator<Item = (&str, &ErrorKind, &str)>;   // was pub(crate) entries
    pub fn has_kind<C: ErrorKey>(&self, column: C, kind: &ErrorKind) -> bool;
}
```

The `and`/`or` shape errors stay `Error::Configuration`; no `Misuse` variant (§1.1 F16). Each
`ErrorKind` variant keeps its payload; `code()` is the stable name loco-rs puts in the 422
body. The stale TODO at `query.rs:455` goes.

loco-rs edits in this unit: `src/validation.rs` builds each entry's `code` from
`kind.code()` and deletes `orm_error_code`; `src/orm/db.rs` passes `sqlite.pragmas` to
`ConnectOptions::pragma`, implements `create`/`drop` with `Db::create_database` /
`drop_database` (no SQLSTATE match), and bounds `truncate` on `M: Writable` with
`&Db: Writes<M>` (no `exec::Suits`); `pagination.rs` maps the renamed `Page` fields. Both
examples' `Page::from_orm` become `page.map(T::from)` plus a field copy; `orm_saas`'s
`transaction_as` becomes `transaction`.

**Tests** — new `loco-orm/tests/b7e_features.rs`, both dialects: `transaction_with_app_error`
(block returns `Result<_, AppError>`; `Err` rolls back; the inferred-`orm::Error` form still
compiles); `writes_bound_accepts_pool_and_tx` (one `async fn f(db: &impl Writes<Tag>)` called
with `&Db` and `&Transaction`, on a model with `#[validate(unique)]`); `paginate_clamps_zero`;
`page_fields_and_map`; `sum_min_max_avg` (and `None` on no rows); `select_one_tuple`;
`find_or_create_by_reports_created`; `create_or_find_by_under_unique_violation` (row exists:
`(row, false)`, no aborted PG transaction afterwards); `create_and_drop_database` (PG: a
scratch database name; SQLite: a temp file; second create answers false);
`reset_key_sequence_after_explicit_keys` (PG: next default insert does not collide);
`error_clone_and_predicates`; `validation_details_codes` (one row per kind: `code()`);
`db_debug_hides_password`; `nested_alias_names_the_loaded_type` (compile test with the blog's
`Detail` shape). loco-rs: `tests/orm_seam` gains `pragmas_are_applied` and
`validation_code_is_the_kind`.

### B7-S — one schema catalog reader; migration status names (D160)

Closes the HANDOFF follow-up (unify `render/reflect.rs` and `render/reflect_table.rs`) and
friction A10, A11. Moves S2's two MySQL-only reflection rows to `na` (`decision = "D160"`).

**Owns** `loco-orm/src/render/reflect.rs`, `render/reflect_table.rs` (deleted),
`migrate/reflect.rs`, `migrate/dump.rs`, `migrate/runner.rs`, `migrate/tasks.rs`. The one
edit outside: delete the line `pub mod reflect_table;` in `render/mod.rs` (tell the
sea-query architect; neither file names `sea_query`). SPEC §10.7, §10.9; guide migrations
§schema.

```rust
// render/reflect.rs: one enum, one SQL text per (dialect, read). Every whole-schema read
// takes an optional table filter as its first bind (`$1 IS NULL OR table = $1`), so the
// dump and `db.schema()` send the same statements.
pub enum Reflect {
    Tables, Views, Columns, Indexes, ForeignKeys, PrimaryKeys, Checks, Uniques, Exclusions,
    Extensions, Enums, CreateSql, Versions,
    HasTable, HasView, OneColumn, HasIndex, HasIndexOn,        // existence probes from reflect_table
}
pub const fn statement(dialect: Dialect, read: Reflect) -> Option<&'static str>;

// migrate/reflect.rs: one public type family for both callers.
pub struct DbTable {
    pub name: String, pub comment: Option<String>,
    pub columns: Vec<DbColumn>, pub indexes: Vec<DbIndex>, pub foreign_keys: Vec<DbForeignKey>,
    pub checks: Vec<DbCheck>, pub uniques: Vec<DbUnique>, pub exclusions: Vec<DbExclusion>,
}
impl DbTable { pub fn primary_key(&self) -> Vec<&str>; }
pub struct DbColumn { /* today's fields */ pub identity: bool, pub generated: Option<String> /* was bool */ }
pub struct DbIndex  { /* today's fields */ pub using: Option<String>, pub desc: Vec<String>, pub nulls_not_distinct: bool }
pub struct DbExclusion { pub name: String, pub table: String, pub expression: String, pub where_clause: Option<String>,
                         pub using: String, pub deferrable: bool, pub initially_deferred: bool }
pub struct DbEnum { pub name: String, pub values: Vec<String> }
impl<E: Executor> SchemaReader<'_, E> {
    pub async fn table(&self, name: &str) -> Result<Option<DbTable>>;
    pub async fn all_tables(&self) -> Result<Vec<DbTable>>;
    pub async fn enums(&self) -> Result<Vec<DbEnum>>;
    pub async fn extensions(&self) -> Result<Vec<String>>;
    // the per-object readers of today stay, now over `Reflect`
}

// migrate/dump.rs: the dump is built from `all_tables()`; its type mapping is private.
pub struct SchemaDump { pub tables: Vec<DbTable>, pub enums: Vec<DbEnum>, pub extensions: Vec<String>, /* .. */ }
// removed: DumpType, DumpDefault, DumpColumn, DumpIndex, DumpForeignKey, DumpCheck,
//          DumpUnique, DumpExclusion, DumpTable, DumpEnum

// migrate/runner.rs
pub enum MigrationState { Pending, Applied, Dirty, Missing }   // was State
impl fmt::Display for Status;          // one `db:migrate:status` line: " up     20240101  Create posts"
impl Migrator { pub async fn status_table(&self) -> Result<String>; }   // header + one line per Status
```

`DbForeignKey`'s `on_delete`/`on_update` stay `DbAction`; the dump renders them from it. The
dump text must not change: every existing dump snapshot is the regression test.

**Tests** — existing dump snapshots and S2/X1 reflection tests unchanged (byte for byte); new
`loco-orm/tests/b7s_features.rs`, both dialects: `schema_table_equals_dump_table` (for every
table of the X1 fixture schema, `schema().table(t)` equals the dump's `DbTable`);
`one_statement_per_kind` (statement log of `all_tables()` on a 5-table schema: one per kind,
not one per table); `status_display_and_table` (snapshot). The ratchet must report the two
MySQL-only rows as `na` with `D160`.

### B7-V — prelude, verb table, guide, seam follow-ups (D161; last)

Closes audit F3, F6, F17, F18 (SPEC, `raw.rs`), F19, F15 (guide); friction B5, B7 (testing
prelude part), B6, C7, A5, A11 (seam), C8, C13, C18 (guide); HANDOFF "examples create their
own PG database".

**Owns** `loco-orm/src/lib.rs` (prelude, `sql` module, guide modules), `raw.rs`,
`SPEC.md` §5.2 (strike `trait Attach`), §11, §12, §16; `loco-orm/docs/guide/*.md`;
new `scripts/orm/verb_table.py` (its DECISIONS **table row** is D161, as the ratchet requires);
loco-rs `src/prelude.rs`, `src/testing/prelude.rs`, `src/orm/db.rs` (`seed`, `status`), the
examples' seeds and test support.

```rust
pub mod prelude {
    pub use crate::{alias, db_enum, model, sti_enum};
    pub use crate::error::{Error, Result};
    pub use crate::exec::{Db, Executor, Transaction, Writes};
    pub use crate::expr::{Cond, Expr};
    pub use crate::load::Nested;
    pub use crate::model::{Callbacks, Draft, Op};
    pub use crate::query::{Page, Query};
    pub use crate::write::callbacks::Chain;
    pub use crate::write::Dependent;
    pub use crate::types::{Date, Decimal, Id, Json, NaiveDateTime, Time, Timestamp, Uuid};
    // method carriers, imported unnamed
    pub use crate::expr::{Alias as _, Array as _, Bits as _, Compare as _, JsonDoc as _, RawKey as _, Text as _};
    pub use crate::query::InQuery as _;
    pub use crate::load::RelationOps as _;
    pub use crate::model::{Keyed as _, Model as _, Record as _, Required as _, Writable as _};
    pub use crate::exec::Transact as _;
    pub use crate::migrate::reflect::Reflect as _;
}
/// SQL functions for select lists and subqueries: `use loco_orm::sql::*`.
pub mod sql {
    pub use crate::expr::{aliased, avg, avg_decimal, avg_distinct, case, case_of, coalesce, concat,
        count, count_distinct, count_of, dense_rank, lag, lead, length, lower, max, min, rank,
        row_number, sum, sum_distinct, upper, val, Bound, Frame, Window};
    pub use crate::query::{exists, not_exists, select};
    pub use crate::upsert::excluded;
}
#[cfg(doc)] #[doc = include_str!("../docs/guide/querying.md")] pub mod guide_querying {}
// and guide_basics, guide_associations, guide_migrations
#[cfg(any(test, doctest))] #[doc(hidden)] pub mod guide { pub mod bookstore; }
```

Every name leaving the prelude stays at the crate root (`CacheHit`, `Primary`, `Replica`,
`Savepoint`, `Dialect`, `RelationInfo`, `has_inverse`, `inverse_of`, `Graph`, `Destroy`,
`Collection`, `NestedMany`, `Column`, `StiWithin`, ...). The seam's `loco_rs::prelude`
re-exports `loco_orm::prelude::*` and `loco_orm::sql` and keeps its explicit shadows of
`Error`/`Result`/`Json`/`Query`; `loco_rs::testing::prelude` re-exports `loco_rs::prelude::*`
(C8, which brings `Required`, B5).

SPEC §11 gets a **Status** column (`shipped` / `planned (deferred: slug)` / `not provided —
why`) covering the verbs of B7-P…B7-S, `find_each`, `find_in_batches`, `nth`, `assoc`,
`create_saved`/`update_saved`, `insert`/`insert_only`, `returning_keys`, `merge_none`,
`create_with`, `becomes`, `to_sql`, HABTM, STI, nested attributes (F3, F17).
`scripts/orm/verb_table.py` diffs the table's Loco column against the rustdoc-JSON public
items (`cargo +nightly rustdoc -p loco-orm -- -Z unstable-options --output-format json`)
and exits 1 on a public method not in the table or a `shipped` row with no item.

Guide (F19): every non-`ignore` block compiles as a doctest against `guide::bookstore`;
querying.md re-ordered to the Rails guide's order with §§27–63 folded into the section they
extend; one `## Planned` section per chapter; `Post::find(7, db)` (no `Id::new`); `find_each`
instead of `batches`; renumbered.

Seam (needs B7-W and B7-E merged): `db::seed::<M>(db, path)` reads the yaml through `M`'s
own `Deserialize`, runs `M::insert_many(rows).run(db)` and `db.reset_key_sequence::<M>()`;
`db status` prints `Migrator::status_table`. `examples/orm_saas` seeds `fixtures/users.yaml`
through it (drops its `Fixture` struct and `serde_yaml`); `examples/orm_blog`'s `seed_blog`
task becomes yaml fixtures. Both examples' PostgreSQL tests create and drop their own
database (as `tests/orm_seam`).

**Tests**: `cargo test --doc -p loco-orm` green with the guide modules;
`python3 scripts/orm/verb_table.py` exits 0; `tests/orm_seam` `seed_with_keys` on both
dialects (a second default insert after the seed succeeds on PostgreSQL); the two examples'
suites green on both dialects with their seeds from yaml; a trybuild `ui/b7v_prelude.rs` that
globs `loco_rs::prelude::*` and `loco_orm::prelude::*` in one file and uses `Hooks` (Loco's),
`Callbacks`, `Error`, `Query`, `Json` without E0659.

---

## 3. Decisions

| D | Unit | One line |
|---|---|---|
| D156 | B7-P | proxies: `db` last, `(T, bool)` for `*_or_create`, `replace`/`set_ids` answer links added, readers through `related`, `Loaded` → `Collection` |
| D157 | B7-W | bulk insert/upsert on the pool (own transaction when chunked), a record is a `NewRow`, `update_all_columns`, one upsert `set` |
| D158 | B7-M | `Callbacks`, `crate =` on the macros, `#[column(generate [= f])]`, `set_some`, `email`/`url`/`uuid`, `message =` on every rule, `find_many` of raw keys, `Serialize` loaded wrappers, `uuid/v4` |
| D159 | B7-E | one generic `transaction`, `Writes<M>`, `Page { page_size, total_items }` with clamping, `sum`/`minimum`/`maximum`/`average`, `find_or_create_by`/`create_or_find_by`, `Nested`, `ErrorKind::code`/`details`/`has_kind`, `Error: Clone` + predicates, `Db::{create,drop}_database`, `reset_key_sequence`, `Db: Debug` |
| D160 | B7-S | one catalog reader and one `Db*` type family for `db.schema()` and the dump; `MigrationState`; `Display for Status`, `status_table` |
| D161 | B7-V | prelude of app names + `loco_orm::sql`, verb table with Status and its script, compiled re-ordered guide, seam seed/status, examples on yaml fixtures |

Next free decision after this brief: **D162**.

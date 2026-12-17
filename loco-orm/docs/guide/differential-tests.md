# Differential and cross-context checks

Sections that run one workload through several contexts, adapters or generators and compare the answers. They show what is tested; the API itself is in the other pages.

Sections keep the numbers they have always had; other pages and the SPEC cite them as `§N`.

**Contents**

- [300. Relation-chain differential generator (ST, D1402)](#300-relation-chain-differential-generator-st-d1402)
- [301. Bulk-write differential generator (ST, D1403)](#301-bulk-write-differential-generator-st-d1403)
- [302. Schema-migration differential generator (ST, D1404)](#302-schema-migration-differential-generator-st-d1404)
- [306. Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes (ST, D1411)](#306-corpus-app-newsdesk-multi-schema-collation-generated-columns-error-classes-st-d1411)
- [307. Concurrency stress on PostgreSQL (ST, D1412)](#307-concurrency-stress-on-postgresql-st-d1412)
- [331. Row locks and optimistic locking across contexts (CM, D928)](#331-row-locks-and-optimistic-locking-across-contexts-cm-d928)
- [332. Nested, filtered and counted preloads across contexts (CM, D929)](#332-nested-filtered-and-counted-preloads-across-contexts-cm-d929)
- [333. Migrations and the runner across contexts (CM, D930)](#333-migrations-and-the-runner-across-contexts-cm-d930)
- [334. Filters, ordering and paging across contexts (CM, D931)](#334-filters-ordering-and-paging-across-contexts-cm-d931)
- [335. Column types across contexts (CM, D932)](#335-column-types-across-contexts-cm-d932)
- [336. Joins across contexts (CM, D1700)](#336-joins-across-contexts-cm-d1700)
- [337. Validations and write helpers across contexts (CM, D1701)](#337-validations-and-write-helpers-across-contexts-cm-d1701)
- [338. CTEs, set operations, windows and bulk writes across contexts (CM, D1702)](#338-ctes-set-operations-windows-and-bulk-writes-across-contexts-cm-d1702)
- [339. Soft delete and write hooks across contexts (CM, D1703)](#339-soft-delete-and-write-hooks-across-contexts-cm-d1703)
- [453. A JSON, CTE, window and bulk-write workout (SX, D1116)](#453-a-json-cte-window-and-bulk-write-workout-sx-d1116)

## 300. Relation-chain differential generator (ST, D1402)

`loco-orm/tests/qgen_kpi14b.rs` extends the KPI 14 random-query rounds to relations. A parent
table and a child table (with a nullable column) are seeded; each random tree is a kid predicate
(comparisons, `IS NULL`, flags, `AND`/`OR`/`NOT`). The same tree is compared with a three-valued
Rust oracle for:

```rust,ignore
let guard = db.preventing_writes();
Note::new().body("a").create(&guard).await;                  // Err(Error::ReadOnly)
Note::new().body("b").create(guard.allowing_writes()).await?; // lands
```rust,ignore
Parent::id.in_query(Kid::query().filter(cond).select(Kid::parent_id))
exists(Kid::query().correlate::<Parent>().filter(Kid::parent_id.eq(Parent::id) & cond))
Parent::kids.any(cond)
Kid::query().distinct().select(Kid::a)         // distinct + count / count_distinct
Kid::query().filter(cond).select(Kid::b).all(db) // pluck; .first(db) is pick
Parent::query().includes(Parent::kids.order(Kid::id)) // preload; .eager_load(Parent::kids)
```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "cs_parents")]
# #[has_many(kids: Kid)]
# pub struct Parent { pub id: Id<Parent> }
# #[model(table_name = "cs_kids")]
# #[belongs_to(parent: Parent)]
# pub struct Kid { pub id: Id<Kid>, pub parent_id: Id<Parent>, pub a: i32, pub b: i32 }
# async fn run(db: &Db) -> Result<()> {
# use loco_orm::sql::exists;
# let cond: Cond<Kid> = any();
Parent::id.in_query(Kid::query().filter(cond.clone()).select(Kid::parent_id));
exists(Kid::query().correlate::<Parent>().filter(Kid::parent_id.eq(Parent::id) & cond.clone()));
Parent::kids.any(cond.clone());
Kid::query().distinct().select(Kid::a);         // distinct + count / count_distinct
Kid::query().filter(cond).select(Kid::b).all(db).await?; // pluck; .first(db) is pick
Parent::query().includes(Parent::kids.order(Kid::id)); // preload; .eager_load(Parent::kids)
# Ok(()) }
```

## 301. Bulk-write differential generator (ST, D1403)

`tests/qgen_kpi14c.rs` applies random bulk writes to two identical databases, SQLite and
PostgreSQL (`ORM_PG_URL`), and compares the returned count and a digest of the whole table after
every op. Ops: `update_all` (values, `hits + n`, `NULL`, `IN` subquery, joined `SET`),
`delete_all` (predicate, `IN` subquery, joined), `insert_all` (plain and `on_conflict_ignore`),
`upsert_all` (`update_all_columns`, `update(col)`, `set(col, expr / excluded)`, `.filter(..)`,
`ignore()`), `counters(..).add`, `touch_all` and `batch_size(n).in_batches().update_all`.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::sql::joined;
# #[model(table_name = "qgc_owners")]
# #[has_many(items: Item)]
# pub struct Owner { pub id: Id<Owner>, pub a: i64 }
# #[model(table_name = "qgc_items")]
# #[belongs_to(owner: Owner)]
# pub struct Item { pub id: Id<Item>, pub owner_id: Id<Owner>, pub code: String, pub hits: i64 }
# async fn run(db: &Db) -> Result<()> {
# let cond: Cond<Item> = any();
# let rows = vec![Item::new().set(Item::owner_id, Id::<Owner>::new(1i64)).set(Item::code, "a").set(Item::hits, 1i64)];
Item::filter(cond).change().set(Item::hits, Item::hits + 2).update_all(db).await?;
Item::query().joins(Item::owner).filter(Owner::a.lt(3))
    .change().set(Item::hits, joined::<Item, _>(Owner::a)).update_all(db).await?;
Item::upsert_all(rows).on_conflict(Item::code)
    .set(Item::hits, Item::hits + excluded(Item::hits)).run(db).await?;
# Ok(()) }
```

Surrogate ids are left out of the digest (a Postgres sequence skips on `DO NOTHING`, SQLite's
does not); rows are keyed by the unique `code`. `.target_where(..)` needs a partial unique index
and raises `Configuration` otherwise, which both dialects do alike.
Run: `QGEN_SEED=<n> QGEN_OPS=1500 cargo test -p loco-orm --test qgen_kpi14c -- --test-threads=1`.

## 302. Schema-migration differential generator (ST, D1404)

`tests/qgen_kpi14d.rs` generates random migration sequences and applies each step to SQLite and
PostgreSQL (`ORM_PG_URL`) with rows seeded in between (inserts that violate FK / CHECK /
NOT NULL must fail on both). Steps: create / drop / rename table; add / remove / rename column;
`change_column` int -> string with a default; `change_column_null`; `change_column_default`; add / remove index
(unique, partial); add / remove foreign key (`on_delete`); add / remove check. After every step
the reflected schema (tables, columns, indexes, FKs, checks; the primary key's integer width is
normalised, SQLite's rowid alias vs PostgreSQL `bigint`) must be equal across dialects, the data
must equal a model kept by the test, then `down(1)` must give back the previous schema and data
(minus what the step destroyed) and `up()` the new ones again.

```rust,no_run
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::migrate::{Change, Migrations, Schema};
# pub enum Step { AddCheck(&'static str, &'static str, &'static str, &'static str) }
# impl Change for Step {
#     fn change(&self, s: &mut Schema) {
#         match self { Step::AddCheck(t, n, _c, sql) => { s.add_check_constraint(t, n, sql); } }
#     }
# }
# async fn run(db: &Db) -> Result<()> {
# let table: &'static str = any();
Migrations::new().add(7, "s7", Step::AddCheck(table, "gk3", "c1", "c1 >= 0"));
// down(1) -> schema and rows as before; up() -> as after
# Ok(()) }
```

Rollback of `remove_column` on a NOT NULL column without a default cannot restore rows (Rails fails
the same way), so the generator only removes such a column from an empty table.
Run: `QGEN_SEED=<n> QGEN_STEPS=1500 cargo test -p loco-orm --test qgen_kpi14d -- --test-threads=1`.

## 306. Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes (ST, D1411)

`loco-orm-corpus/apps/newsdesk` runs ten steps against ActiveRecord with 0 diffs on SQLite and PostgreSQL. It uses only
the typed surface that already exists: `sql::collate(col, Collation::Binary)`, `#[column(generated)]` columns read back
after `create`/`update_all`, `#[model(table_name = "editorial.bylines")]` qualified models, `Error::label()` for the
`unique_violation`/`foreign_key_violation`/`not_null_violation`/`check_violation` classes, `deadlock` from two
transactions locking rows in opposite order, and `TxOptions::new().statement_timeout(d)` (label `statement_timeout`,
`is_retryable() == false`).

```rust,ignore
let r = db.transaction_with(TxOptions::new().statement_timeout(Duration::from_millis(150)), async |tx| {
    tx.execute_raw("SELECT pg_sleep(3)").await
}).await;
assert_eq!(r.unwrap_err().label(), "statement_timeout");
```

A `timestamp(6)` column (no zone) maps to `chrono::NaiveDateTime`; `Timestamp` is `timestamptz` and fails to decode a
zoneless column. No library change was needed.

## 307. Concurrency stress on PostgreSQL (ST, D1412)

`tests/st_stress_pg.rs` (needs `ORM_PG_URL`) drives the pool with futures joined by `futures::future::join_all` (no
`tokio::spawn`). Checked, all green: `eager_load` is one `SELECT` for 30 parents; `EXPLAIN` through `Query::explain`
shows `Seq Scan` on an unindexed foreign key and an index scan after `CREATE INDEX` (`t.references` adds the index,
`t.foreign_key` alone does not, as in Rails); opposite-order transfers deadlock and `TxOptions::retry(Retry::times(n))`
re-runs them with the total conserved; `with_lock` and `update_counters` lose no increment; `create_or_find_by` under a
24-way unique race creates once; racing `#[lock_version]` writers are one winner and the rest `stale`;
`SERIALIZABLE` + retry prevents write skew; a transaction future dropped mid-block releases its row lock and leaves
no `idle in transaction` session; a server-cancelled statement does not leak its timeout to the pool; a two-connection
pool queues twelve transactions. No library bug was found.
### 339.3 Value shapes across dialects (CM, D1709)

`kpi12_sval` runs 33 value-shape cells on SQLite and PostgreSQL: integer bounds and overflow, NaN and
infinity, decimal precision, booleans, empty and padded strings, `LIKE` metacharacters, quoting, 1 MB
strings, astral and bidi Unicode, blobs, JSON null versus SQL NULL, time precision, range and offsets,
odd and reserved identifiers, NULL-heavy rows, `IN` with empty, single and NULL members, NULL ordering,
tie-stable paging, duplicate values, arrays and database defaults. Known differences: PostgreSQL raises
`ValueOutOfRange` on `i64` overflow in `update_all` and `sum`, SQLite clamps both; SQLite does not
enforce `varchar(n)` (`#[validate(length(maximum = n))]` works on both); SQLite refuses NaN as a NOT NULL
violation; a U+0000 character is rejected on PostgreSQL only; default NULL ordering differs, so use
`nulls_first` / `nulls_last` to be portable.

### 339.4 Sizes and structures across dialects (CM, D1710)

`kpi12_sshape` runs 27 tests on SQLite and PostgreSQL: empty, single, 1e5 and 1e6 rows (streamed), bulk
sizes and duplicates in a batch, `IN` lists past the bind limit (single keys chunk; composite keys do
not yet), integer, string, uuid, composite and keyless tables, page boundaries, preload fan-out, an
unknown polymorphic type, a 50-deep self-referencing tree (recursive CTE and preload agree), eager
depth (statements are 1 + relations x depths, not one per node), soft-deleted rows under aggregates,
paging, joins and unique indexes, a 119-column model, schema drift under `check_schema`, and DDL on
populated tables. The SQLite migrator refuses to rebuild a table that a raw `execute()` changed
(`Error::Unsupported`), so order raw triggers after column rebuilds.

## 331. Row locks and optimistic locking across contexts (CM, D928)

`lock()`, `for_share()`, `.skip_locked()` and `.nowait()` run the same on a `Db`, a transaction, a savepoint and a
pool of one connection. On PostgreSQL a second session that meets a held row gets `Error::LockTimeout` from
`nowait`, steps over it with `skip_locked`, and two claimers using `skip_locked` never take the same row. SQLite has
no row locks: it renders no lock clause (as Rails does), so the same reads answer the same rows, and the write
transaction itself serialises writers. `#[lock_version]` behaves alike on both dialects: the loser of a race on one
row gets `Error::Stale` from `update` and from `delete`.

## 332. Nested, filtered and counted preloads across contexts (CM, D929)

`.includes(Shop::items.order(Item::name).includes(Item::notes))` loads two levels in one batch per level, and the same
call gives the same rows on a `Db`, a transaction, a savepoint, a pool of one connection and a current-thread runtime.
`Shop::items.filter(..)` and `.order(..)` shape the loaded rows of each parent; a parent with no match gets an
empty list, and a missing `has_one` gives `None`. A soft-deleted target is left out unless the preload says
`with_deleted()` or `only_deleted()`. When the parents are paged with `limit`, the preload follows that page.
A count per parent is `Shop::items.related_count()` in a filter: it counts live rows only, as the preload does.

## 333. Migrations and the runner across contexts (CM, D930)

A `Migrations` set of reversible steps (create/drop table, add/rename/remove column, add/remove index and reference,
enum create/drop, `execute_with_down`) runs the same way on SQLite and PG: `up`, `up_to`, `down`, `down_to`, `redo`
and `reset` return the steps they applied, `status()` shows each step Pending or Applied, and `down_to(0)` leaves no
table behind. `Migrations::check_reversible()` fails before anything runs when a step cannot invert; plain
`remove_column`, `drop_table` and `execute` are irreversible, the `_with` forms are not. A failing step stops the run,
leaves the version where it was and applies nothing of itself. A NOT NULL column without a default over rows, a
unique index over duplicates and a drop of a referenced table all fail with a typed error and a schema unchanged.
Two runners started together apply every step once between them; on PG a runner that cannot take the advisory lock
within `lock_timeout` returns `Error::MigrationLocked`.

## 334. Filters, ordering and paging across contexts (CM, D931)

The comparison filters (`eq`, `ne`, `gt`, `ge`, `lt`, `le`, `between`), the set filters (`in_list`, `not_in_list`, with
an empty list matching nothing and everything), `is_null` / `is_not_null`, the pattern filters (`like`, `not_like`,
`ilike`, `starts_with`, `ends_with`, `contains`) and the boolean operators `&`, `|`, `!` return the same rows on a `Db`,
a transaction, any savepoint depth, a one-connection pool, a current-thread runtime, a reader, in-memory and WAL SQLite
and a non-default PG schema. A comparison never matches a NULL column, and `starts_with("%")` matches a literal percent
sign, not a wildcard. Ordering by `asc()` / `desc()` with `nulls_first()` / `nulls_last()`, `reverse_order()`, `limit`,
`offset`, `paginate(page, size, ex)` (a page past the end is empty and keeps the total) and `select(..).distinct()`
agree on both dialects.

## 335. Column types across contexts (CM, D932)

A row of every scalar type (`i16`, `i32`, `i64`, `f32`, `f64`, `bool`, `String` in `varchar` and in `text`, `Vec<u8>`,
`Date`, `Time`, `Timestamp`, `Decimal`, `Uuid`, `serde_json::Value`, a `#[db_enum]`, `Option<_>` of each, and the `Id<M>`
key) is written and read back equal on a `Db`, a transaction, a savepoint and a one-connection pool, on SQLite and PG:
integer extremes, a leap day, a time with microseconds, a timestamp with microseconds, a decimal with six places that
never goes through a float, quotes, backslashes and non-ASCII text, bytes containing 0 and 255, nested JSON, and an
absent optional. An equality filter on a uuid, decimal, timestamp, enum or date column finds the row. A `#[db_enum]`
binds as text, so on PG the column is `text` with a `CHECK`; a native PG enum type is not bound by the model yet.

## 336. Joins across contexts (CM, D1700)

`joins` and `left_joins` along a declared `belongs_to` or `has_many`, and `join_alias` / `left_join_alias` for a self-join
(a player and their coach), return the same rows on a `Db`, a transaction, a savepoint, a one-connection pool, a
current-thread runtime, a reader and a non-default PG schema. An inner join drops a parent with no children, a left join
keeps it with an absent (`Option`) right side, a filter on the joined table narrows the join, and an aliased left join
keeps the root with no coach.

## 337. Validations and write helpers across contexts (CM, D1701)

`presence`, `length(min, max)`, `format`, `numericality`, `custom` and `unique` validations return the same typed
`ErrorKind` (`Blank`, `TooShort`, `TooLong`, `Invalid`, `NotANumber`, `Custom`, `Taken`) on a `Db`, a transaction, a
savepoint and a one-connection pool, on both dialects; a duplicate is refused by `create` and `validate_with` and only one
row is stored. Timestamps set `created_at` and `updated_at` equal on create and move only `updated_at` on update, `touch`
moves only `updated_at`, and `counters(..).add(col, n)` increments a NULL counter without moving `updated_at` unless
`.touch()` is chained.

## 338. CTEs, set operations, windows and bulk writes across contexts (CM, D1702)

`cte` and `recursive_cte` (attached with `with_cte`), `union` and `union_all`, `rank()` / `sum()` with `.over(Window)`,
`insert_all`, `upsert` and `upsert_all`, expression selects and orderings (`score + 1`, `upper`, `case()`),
`Query::none()`, `in_order_of` and a `Keyset` walk in pages return the same rows on a `Db`, a transaction, a savepoint, a
one-connection pool and a PG schema. The bulk writes may send several statements, so they take a transaction (a savepoint
inside one). There is no typed `DISTINCT ON`; `page.distinct_on` stays uncovered.

## 339. Soft delete and write hooks across contexts (CM, D1703)

`delete` on a soft-delete model marks the row (`find` then returns `NotFound`), `with_deleted` counts marked rows again,
`only_deleted` returns just them, `restore` clears the marker and `force_destroy` removes a live or marked row, on a `Db`,
a transaction, a savepoint, a one-connection pool and a PG schema. `before_write` sees Create and Update and aborts with
`Error::aborted`, leaving no row and no `after_write`; `after_write` sees Create, Update and Delete (a restore reports as
Update); `after_commit` runs once per row for its last state after the outermost commit and never after a rollback. A model
with callbacks writes only inside a transaction.

### 339.1 Relations, transactions, connections and raw filters across contexts (CM, D1704)

Polymorphic `has_many`, `belongs_to` (`includes(..)`, `is_a::<T>()`) and `has_one`, a self-referencing relation through an alias,
`touch` of a parent on a child write (flushed at commit inside a transaction), `column_cmp`, correlated `exists`, `in_query`,
tuple `in_list`, `raw::condition(..).bind(..)` and JSON `text_at` / `number_at` filters agree on both dialects. A failed
block rolls back, a nested failed block undoes only itself, a named savepoint goes through `rollback_to` and `release`,
`transaction_with(TxOptions::isolation(..))` applies on PG and is `Error::TransactionIsolation` on SQLite, a PG
statement timeout is `Error::StatementTimeout`, `raw::execute` returns the affected count, a `Connection` from `acquire`
returns to the pool, and `check_schema` reports `DriftKind::MissingTable` for a model without a table. A bulk
`delete_all` needs `.all_rows()`, and an update to the value a record already holds sends nothing, so it touches nothing.

### 339.2 Typed faults, lock errors and native enums across contexts (CM, D1705-D1708)

The error a caller sees is a typed `Error` variant, never a message to match on. Measured on
PostgreSQL and SQLite (tests `kpi12_elock`, `kpi12_efault`): a deadlock is `Deadlock`, a failed
serialisable transaction `SerializationFailure` (both retryable), a lock wait over the limit
`LockTimeout`, a statement over `statement_timeout` `StatementTimeout` (not retryable), an
exhausted pool `PoolTimeout`, a closed pool `PoolClosed`, a write on a read-only session
`ReadOnly`, and a cut connection `ConnectionLost { phase }` where `BeforeSend` and `InTransaction`
are safe to retry and `AutocommitWrite` and `Commit` leave the outcome unknown. SQLite maps both
`SQLITE_BUSY` and `SQLITE_BUSY_SNAPSHOT` to `LockTimeout`; only the first is helped by a longer
`busy_timeout`. `#[db_enum(native = "type")]` and `Vec<T>` columns round-trip on PostgreSQL
(`kpi12_types`), and `distinct_on` is `Unsupported` on SQLite (`kpi12_distinct`).

## 453. A JSON, CTE, window and bulk-write workout (SX, D1116)

The `stockroom` corpus app (locations tree, items with an enum kind, a decimal price and JSON attributes, moves with a JSON meta) runs ten steps against ActiveRecord with no difference on SQLite and PostgreSQL. What it uses, all from this guide: `json_text`, `number_at`, `bool_at` for key reads; `Query::recursive_cte` with a depth column and `join_on` for the location tree; a grouped `Query::cte` joined back to its table; `sum`, `lag`, `row_number`, `ntile` and `first_value` over partitioned windows, with `Frame::rows` for the moving sum; `insert_all(..).returning(tx)` and `upsert_all(..).set(col, excluded(col))` with `.returning(db)`; a joined `update_all` copying a column and a joined `delete_all`; nested `tx.transaction` savepoints and `tx.set_rollback_only()`; `#[db_enum(text)]` columns in filters, `in_list`, `group` and `change()`; `cast::<Decimal, _>`, `avg_decimal` and `round_dp_with_strategy` for money.

Return types to remember: `ntile` and `first_value` are `i32`, `sum` is `Option` (a CTE column that holds it is `Option<i64>`), `avg` is `f64` while `avg_decimal` is `Decimal`, and `Decimal * i32` needs the `cast::<Decimal, _>(qty)` first. Rails' `insert_all` stamps `created_at` with the database clock, so a test that fixes the time passes the stamps itself.

**`insert_all` with rows that set different columns (D1117).** The rows of one call need not set the same columns. A column a row leaves unset takes the database `DEFAULT` for that row alone (`NotSet` becomes `DEFAULT`, not NULL and not the neighbour's value); a column a row sets to `None` is NULL. So `[new().code("a"), new().code("b").note("x"), new().code("d").note(None)]` stores the column default, `"x"` and NULL. `.returning(tx)` hands back the stored rows in input order with the defaults filled in. ActiveRecord's `insert_all` refuses such a list ("All objects being inserted must have the same keys"), so a Ruby twin gives every row every key. The behaviour is tested on SQLite and PostgreSQL in `tests/sx_insert_many_default.rs`.

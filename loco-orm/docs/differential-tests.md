# Differential and cross-context checks

Sections that run one workload through several contexts, adapters or generators and compare the answers. They show what is tested; the API itself is in the other pages.

Section numbers run across the topic pages; [the index](guide/index.md#numbered-sections) finds the page of a number.

**Contents**

- [300. Relation-chain differential generator](#300-relation-chain-differential-generator)
- [301. Bulk-write differential generator](#301-bulk-write-differential-generator)
- [302. Schema-migration differential generator](#302-schema-migration-differential-generator)
- [306. Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes](#306-corpus-app-newsdesk-multi-schema-collation-generated-columns-error-classes)
- [307. Concurrency stress on PostgreSQL](#307-concurrency-stress-on-postgresql)
- [331. Row locks and optimistic locking across contexts](#331-row-locks-and-optimistic-locking-across-contexts)
- [332. Nested, filtered and counted preloads across contexts](#332-nested-filtered-and-counted-preloads-across-contexts)
- [333. Migrations and the runner across contexts](#333-migrations-and-the-runner-across-contexts)
- [334. Filters, ordering and paging across contexts](#334-filters-ordering-and-paging-across-contexts)
- [335. Column types across contexts](#335-column-types-across-contexts)
- [336. Joins across contexts](#336-joins-across-contexts)
- [337. Validations and write helpers across contexts](#337-validations-and-write-helpers-across-contexts)
- [338. CTEs, set operations, windows and bulk writes across contexts](#338-ctes-set-operations-windows-and-bulk-writes-across-contexts)
- [339. Soft delete and write hooks across contexts](#339-soft-delete-and-write-hooks-across-contexts)
- [453. A JSON, CTE, window and bulk-write workout](#453-a-json-cte-window-and-bulk-write-workout)

## 300. Relation-chain differential generator

`loco-orm/tests/suite_a/grp_qgen_sr/qgen_kpi14b.rs` extends the random-query comparisons to relations. A parent
table and a child table (with a nullable column) are seeded; each random tree is a kid predicate
(comparisons, `IS NULL`, flags, `AND`/`OR`/`NOT`). The answers are compared with a three-valued
Rust oracle, and between SQLite and PostgreSQL (`ORM_PG_URL`), for the reads below.
Run: `QGEN_SEED=<n> QGEN_TREES=1500 cargo test -p loco-orm --test suite_a qgen_kpi14b -- --test-threads=1`.

```rust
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
Kid::query().filter(cond).select(Kid::b).all().on(db).await?; // pluck; .first().on(db) is pick
Parent::query().includes(Parent::kids.order(Kid::id)); // preload; .eager_load(Parent::kids)
# Ok(()) }
```

## 301. Bulk-write differential generator

`loco-orm/tests/suite_a/grp_qgen_sr/qgen_kpi14c.rs` applies random bulk writes to two identical databases, SQLite and
PostgreSQL (`ORM_PG_URL`), and compares the returned count and a digest of the whole table after
every op. Ops: `update_all` (values, `hits + n`, `NULL`, `IN` subquery, joined `SET`),
`delete_all` (predicate, `IN` subquery, joined), `insert_all` (plain and `on_conflict_ignore`),
`upsert_all` (`update_all_columns`, `update(col)`, `set(col, expr / excluded)`, `.filter(..)`,
`ignore()`), `counters(..).add`, `touch_all` and `batch_size(n).in_batches().update_all`.

```rust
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
Item::filter(cond).change().set(Item::hits, Item::hits + 2).update_all().on(db).await?;
Item::query().joins(Item::owner).filter(Owner::a.lt(3))
    .change().set(Item::hits, joined::<Item, _>(Owner::a)).update_all().on(db).await?;
Item::upsert_all(rows).on_conflict(Item::code)
    .set(Item::hits, Item::hits + excluded(Item::hits)).run().on(db).await?;
# Ok(()) }
```

Surrogate ids are left out of the digest (a Postgres sequence skips on `DO NOTHING`, SQLite's
does not); rows are keyed by the unique `code`. `.target_where(..)` needs a partial unique index
and raises `Configuration` otherwise, which both dialects do alike.
Run: `QGEN_SEED=<n> QGEN_OPS=1500 cargo test -p loco-orm --test suite_a qgen_kpi14c -- --test-threads=1`.

## 302. Schema-migration differential generator

`loco-orm/tests/suite_a/grp_qgen_sr/qgen_kpi14d.rs` generates random migration sequences and applies each step to SQLite and
PostgreSQL (`ORM_PG_URL`) with rows seeded in between (inserts that violate FK / CHECK /
NOT NULL must fail on both). Steps: create / drop / rename table; add / remove / rename column;
`change_column` int -> string with a default; `change_column_null`; `change_column_default`; add / remove index
(unique, partial, two columns); add / remove foreign key (`on_delete`); add / remove check. After every step
the reflected schema (tables, columns, indexes, FKs, checks; the primary key's integer width is
normalised, SQLite's rowid alias vs PostgreSQL `bigint`) must be equal across dialects, the data
must equal a model kept by the test, then `down(1)` must give back the previous schema and data
(minus what the step destroyed) and `up()` the new ones again.

```rust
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
Run: `QGEN_SEED=<n> QGEN_STEPS=1500 cargo test -p loco-orm --test suite_a qgen_kpi14d -- --test-threads=1`.

## 306. Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes

`loco-orm-corpus/apps/newsdesk` runs ten steps on SQLite and PostgreSQL, and `loco-orm-corpus/scripts/corpus_diff.py newsdesk`
(with `--pg <url>` for PostgreSQL) finds no difference from its ActiveRecord twin. Four of the steps need PostgreSQL and
are skipped on SQLite. It uses only the typed surface: `sql::collate(col, Collation::Binary)`, `#[column(generated)]` columns read back
after `create`/`update_all`, `#[model(table_name = "editorial.bylines")]` qualified models, `Error::label()` for the
`unique_violation`/`foreign_key_violation`/`not_null_violation`/`check_violation` classes, `deadlock` from two
transactions locking rows in opposite order, and `TxOptions::new().statement_timeout(d)` (label `statement_timeout`,
`is_retryable() == false`).

```rust,no_run
# // no_run: needs PostgreSQL (pg_sleep, statement_timeout)
# use std::time::Duration;
# use loco_orm::{prelude::*, raw, TxOptions};
# async fn run(db: &Db) -> Result<()> {
let r = db.transaction_with(TxOptions::new().statement_timeout(Duration::from_millis(150)), async |tx| {
    raw::execute("SELECT pg_sleep(3)").run().on(tx).await
}).await;
assert_eq!(r.unwrap_err().label(), "statement_timeout");
# Ok(()) }
```

A `timestamp(6)` column (no zone) maps to `chrono::NaiveDateTime`. A `Timestamp` field reads one too, as UTC.

## 307. Concurrency stress on PostgreSQL

`tests/suite_l/st_stress_pg.rs` (needs `ORM_PG_URL`) drives the pool with futures joined by `futures::future::join_all` (no
`tokio::spawn`). Checked, all green: `eager_load` is one `SELECT` for 30 parents; `EXPLAIN` through `Query::explain`
shows `Seq Scan` on an unindexed foreign key and an index scan after `CREATE INDEX` (`t.references` adds the index,
`t.foreign_key` alone does not, as in Rails); opposite-order transfers deadlock and `TxOptions::retry(Retry::times(n))`
re-runs them with the total conserved; `with_lock` and `update_counters` lose no increment; `create_or_find_by` under a
24-way unique race creates once; racing `#[lock_version]` writers are one winner and the rest `stale`;
`SERIALIZABLE` + retry prevents write skew; a transaction future dropped mid-block releases its row lock and leaves
no `idle in transaction` session; a server-cancelled statement does not leak its timeout to the pool; a two-connection
pool queues twelve transactions.

### 339.3 Value shapes across dialects

`kpi12_sval` runs 33 value-shape cells on SQLite and PostgreSQL: integer bounds and overflow, NaN and
infinity, decimal precision, booleans, empty and padded strings, `LIKE` metacharacters, quoting, 1 MB
strings, astral and bidi Unicode, blobs, JSON null versus SQL NULL, time precision, range and offsets,
odd and reserved identifiers, NULL-heavy rows, `IN` with empty, single and NULL members, NULL ordering,
tie-stable paging, duplicate values, arrays and database defaults. Known differences: PostgreSQL raises
`ValueOutOfRange` on `i64` overflow in `update_all` and `sum`, SQLite clamps both; SQLite does not
enforce `varchar(n)` (`#[validate(length(maximum = n))]` works on both); SQLite refuses NaN as a NOT NULL
violation, in a nullable column too; a U+0000 character is `UnstorableValue` on PostgreSQL only; default NULL ordering differs, so use
`nulls_first` / `nulls_last` to be portable.

### 339.4 Sizes and structures across dialects

`kpi12_sshape` runs 27 tests on SQLite and PostgreSQL: empty, single, 1e5 and 1e6 rows (streamed), bulk
sizes and duplicates in a batch, `IN` lists past the bind limit (`find_many` sends single and composite keys in
chunks; `filter_keys` stays one statement and writes its keys as literals), integer, string, uuid, composite and keyless tables, page boundaries, preload fan-out, an
unknown polymorphic type, a 50-deep self-referencing tree (recursive CTE and preload agree), eager
depth (statements are 1 + relations x depths, not one per node), soft-deleted rows under aggregates,
paging, joins and unique indexes, a 120-column model, schema drift under `check_schema`, and DDL on
populated tables. The SQLite migrator reads a table that a raw `execute()` changed from the
database before it rebuilds it, and puts its triggers back.

## 331. Row locks and optimistic locking across contexts

`lock()`, `for_share()`, `.skip_locked()` and `.nowait()` run the same on a `Db`, a transaction, a savepoint and a
pool of one connection. On PostgreSQL a second session that meets a held row gets `Error::LockTimeout` from
`nowait`, steps over it with `skip_locked`, and two claimers using `skip_locked` never take the same row. SQLite has
no row locks: it renders no lock clause (as Rails does), so the same reads answer the same rows, and the write
transaction itself serialises writers. `#[lock_version]` behaves alike on both dialects: the loser of a race on one
row gets `Error::Stale` from `update` and from `destroy`. `delete` leaves the row and says nothing.

## 332. Nested, filtered and counted preloads across contexts

`.includes(Shop::items.order(Item::name).includes(Item::notes))` loads two levels in one batch per level, and the same
call gives the same rows on a `Db`, a transaction, a savepoint, a pool of one connection and a current-thread runtime.
`Shop::items.filter(..)` and `.order(..)` shape the loaded rows of each parent; a parent with no match gets an
empty list, and a missing `has_one` gives `None`. A soft-deleted target is left out unless the preload says
`with_deleted()` or `only_deleted()`. When the parents are paged with `limit`, the preload follows that page.
A count per parent is `Shop::items.related_count()` in a filter: it counts live rows only, as the preload does.

## 333. Migrations and the runner across contexts

A `Migrations` set of reversible steps (create/drop table, add/rename/remove column, add/remove index and reference,
enum create/drop, `execute_with_down`) runs the same way on SQLite and PG: `up`, `up_to`, `down`, `down_to`, `redo`
and `reset` return the steps they applied, `status()` shows each step Pending or Applied, and `down_to(0)` leaves no
table behind. `Migrations::check_reversible()` fails before anything runs when a step cannot invert; plain
`remove_column`, `drop_table` and `execute` are irreversible, the `_with` forms are not. A failing step stops the run,
leaves the version where it was and applies nothing of itself. A NOT NULL column without a default over rows, a
unique index over duplicates and a drop of a referenced table all fail with a typed error and a schema unchanged.
Two runners started together apply every step once between them; on PG a runner that cannot take the advisory lock
within `lock_timeout` returns `Error::MigrationLocked`.

## 334. Filters, ordering and paging across contexts

The comparison filters (`eq`, `ne`, `gt`, `ge`, `lt`, `le`, `between`), the set filters (`in_list`, `not_in_list`, with
an empty list matching nothing and everything), `is_null` / `is_not_null`, the pattern filters (`like`, `not_like`,
`ilike`, `starts_with`, `ends_with`, `contains`) and the boolean operators `&`, `|`, `!` return the same rows on a `Db`,
a transaction, any savepoint depth, a one-connection pool, a current-thread runtime, a reader, in-memory and WAL SQLite
and a non-default PG schema. A comparison never matches a NULL column, and `starts_with("%")` matches a literal percent
sign, not a wildcard. Ordering by `asc()` / `desc()` with `nulls_first()` / `nulls_last()`, `reverse_order()`, `limit`,
`offset`, `paginate(page, size)` (a page past the end is empty and keeps the total) and `select(..).distinct()`
agree on both dialects.

## 335. Column types across contexts

A row of every scalar type (`i16`, `i32`, `i64`, `f32`, `f64`, `bool`, `String` in `varchar` and in `text`, `Vec<u8>`,
`Date`, `Time`, `Timestamp`, `Decimal`, `Uuid`, `serde_json::Value`, a `#[db_enum]`, `Option<_>` of each, and the `Id<M>`
key) is written and read back equal on a `Db`, a transaction, a savepoint and a one-connection pool, on SQLite and PG:
integer extremes, a leap day, a time with microseconds, a timestamp with microseconds, a decimal with six places that
never goes through a float, quotes, backslashes and non-ASCII text, bytes containing 0 and 255, nested JSON, and an
absent optional. An equality filter on a uuid, decimal, timestamp, enum or date column finds the row. A `#[db_enum]`
binds as text, so on PG the column is `text` with a `CHECK`; `#[db_enum(native = "type")]` binds a native PG enum type
([section 339.2](#3392-typed-faults-lock-errors-and-native-enums-across-contexts)).

## 336. Joins across contexts

`joins` and `left_joins` along a declared `belongs_to` or `has_many`, and `join_alias` / `left_join_alias` for a self-join
(a player and their coach), return the same rows on a `Db`, a transaction, a savepoint, a one-connection pool, a
current-thread runtime, a reader and a non-default PG schema. An inner join drops a parent with no children, a left join
keeps it with an absent (`Option`) right side, a filter on the joined table narrows the join, and an aliased left join
keeps the root with no coach.

## 337. Validations and write helpers across contexts

`presence`, `length(min, max)`, `format`, `numericality`, `custom` and `unique` validations return the same typed
`ErrorKind` (`Blank`, `TooShort`, `TooLong`, `Invalid`, `NotANumber`, `Custom`, `Taken`) on a `Db`, a transaction, a
savepoint and a one-connection pool, on both dialects; a duplicate is refused by `create` and `validate_with` and only one
row is stored. Timestamps set `created_at` and `updated_at` equal on create and move only `updated_at` on update, `touch`
moves only `updated_at`, and `counters(..).add(col, n)` increments a NULL counter without moving `updated_at` unless
`.touch()` is chained.

## 338. CTEs, set operations, windows and bulk writes across contexts

`cte` and `recursive_cte` (attached with `with_cte`), `union` and `union_all`, `rank()` / `sum()` with `.over(Window)`,
`insert_all`, `upsert` and `upsert_all`, expression selects and orderings (`score + 1`, `upper`, `case()`),
`Query::none()`, `in_order_of` and a `Keyset` walk in pages return the same rows on a `Db`, a transaction, a savepoint, a
one-connection pool and a PG schema. A bulk write whose list needs several statements opens a transaction on the pool (a
savepoint inside one); one statement is sent as it is. `Query::distinct_on` is covered by `kpi12_distinct`
([section 339.2](#3392-typed-faults-lock-errors-and-native-enums-across-contexts)).

## 339. Soft delete and write hooks across contexts

`destroy` on a soft-delete model marks the row (`find` then returns `NotFound`), `with_deleted` counts marked rows again,
`only_deleted` returns just them, `restore` clears the marker and `force_destroy` removes a live or marked row, on a `Db`,
a transaction, a savepoint, a one-connection pool and a PG schema. `before_save_in` sees Create and Update and aborts with
`Error::aborted`, leaving no row and no `after_write`; `after_write` sees Create, Update and Delete (a restore reports as
Update); `after_commit` runs once per row for its last state after the outermost commit and never after a rollback. A write
of a model with callbacks runs in a transaction: its own on the pool, else the one that is open.

### 339.1 Relations, transactions, connections and raw filters across contexts

Polymorphic `has_many`, `belongs_to` (`includes(..)`, `is_a::<T>()`) and `has_one`, a self-referencing relation through an alias,
`touch` of a parent on a child write (flushed at commit inside a transaction), `column_cmp`, correlated `exists`, `in_query`,
tuple `in_list`, `raw::condition(..).bind(..)` and JSON `text_at` / `number_at` filters agree on both dialects. A failed
block rolls back, a nested failed block undoes only itself, a named savepoint goes through `rollback_to` and `release`,
`transaction_with(TxOptions::isolation(..))` applies on PG and is `Error::TransactionIsolation` on SQLite, a PG
statement timeout is `Error::StatementTimeout`, `raw::execute` returns the affected count, a `Connection` from `acquire`
returns to the pool, and `check_schema` reports `DriftKind::MissingTable` for a model without a table. A bulk
`delete_all` needs `.all_rows()`, and an update to the value a record already holds sends nothing, so it touches nothing.

### 339.2 Typed faults, lock errors and native enums across contexts

The error a caller sees is a typed `Error` variant, never a message to match on. Measured on
PostgreSQL and SQLite (tests `kpi12_elock`, `kpi12_efault`): a deadlock is `Deadlock`, a failed
serialisable transaction `SerializationFailure` (both retryable), a lock wait over the limit
`LockTimeout`, a statement over `statement_timeout` `StatementTimeout` (not retryable), an
exhausted pool `PoolTimeout`, a closed pool `PoolClosed`, a write on a read-only session
`ReadOnly`, and a cut connection `ConnectionLost { phase }` where `BeforeSend` and `InTransaction`
are safe to retry and `AutocommitWrite` and `Commit` leave the outcome unknown. SQLite maps both
`SQLITE_BUSY` and `SQLITE_BUSY_SNAPSHOT` to `StatementTimeout { by: DatabaseLocked { .. } }`, as Rails maps them; only the
first is helped by a longer `busy_timeout`. `#[db_enum(native = "type")]` and `Vec<T>` columns round-trip on PostgreSQL
(`kpi12_types`), and `distinct_on` is `Unsupported` on SQLite (`kpi12_distinct`).

## 453. A JSON, CTE, window and bulk-write workout

The `stockroom` corpus app (locations tree, items with an enum kind, a decimal price and JSON attributes, moves with a JSON meta) runs ten steps against ActiveRecord with no difference on SQLite and PostgreSQL. What it uses, all from this guide: `json_text`, `number_at`, `bool_at` for key reads; `Query::recursive_cte` with a depth column and `join_on` for the location tree; a grouped `Query::cte` joined back to its table; `sum`, `lag`, `row_number`, `ntile` and `first_value` over partitioned windows, with `Frame::rows` for the moving sum; `insert_all(..).returning().on(tx)` and `upsert_all(..).set(col, excluded(col))` with `.returning().on(db)`; a joined `update_all` copying a column and a joined `delete_all`; nested `tx.transaction` savepoints and `tx.set_rollback_only()`; `#[db_enum(text)]` columns in filters, `in_list`, `group` and `change()`; `cast::<Decimal, _>`, `avg_decimal` and `round_dp_with_strategy` for money.

Return types to remember: `ntile` is `i32`, `first_value` has the type of its column, `sum` is `Option` (a CTE column that holds the sum of an `i32` is `Option<i64>`), `avg` is `Option<f64>` while `avg_decimal` is `Option<Decimal>`, and `Decimal * i32` needs the `cast::<Decimal, _>(qty)` first. Rails' `insert_all` stamps `created_at` with the database clock, so a test that fixes the time passes the stamps itself.

**`insert_all` with rows that set different columns.** The rows of one call must set the same columns, as in ActiveRecord: another list is `Error::Configuration` ("All objects being inserted must have the same keys") and nothing is sent. A column that no row sets takes the database `DEFAULT` in every row; a column a row sets to `None` is NULL. `.returning().on(tx)` hands back the stored rows in input order with the defaults filled in. The behaviour is tested on SQLite and PostgreSQL in `tests/suite_d/grp_st_w4/sx_insert_many_default.rs`.

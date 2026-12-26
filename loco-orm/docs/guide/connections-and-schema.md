# Connections, pools, schema and logging

Connection options and URLs, pools and roles, schema reflection and dump, migrations from files, database tasks, transaction options and isolation, the SQL log and statement events.

Section numbers run across the topic pages; [the index](index.md#numbered-sections) finds the page of a number.

**Contents**

- [47. Stamps, quiet writes, returned keys and schema tables](#47-stamps-quiet-writes-returned-keys-and-schema-tables)
- [56. Looking at the schema: `db.schema()`](#56-looking-at-the-schema-dbschema)
- [64. Schema dump and database tasks](#64-schema-dump-and-database-tasks)
- [67. Bulk writes on the pool, records as rows, one upsert `set`](#67-bulk-writes-on-the-pool-records-as-rows-one-upsert-set)
- [116. Transaction options, timeouts, lazy transactions](#116-transaction-options-timeouts-lazy-transactions)
- [118. Reflection is a value, and an extension is a trait](#118-reflection-is-a-value-and-an-extension-is-a-trait)
- [125. Conditional DDL, constraints, comments, bulk alters and table names in migrations](#125-conditional-ddl-constraints-comments-bulk-alters-and-table-names-in-migrations)
- [126. Query logs, annotate, the statement cache and index-aware uniqueness](#126-query-logs-annotate-the-statement-cache-and-index-aware-uniqueness)
- [130. Index and enum renames, timestamp checks, extensions, virtual tables and more migration DDL](#130-index-and-enum-renames-timestamp-checks-extensions-virtual-tables-and-more-migration-ddl)
- [131. Dirty-tracking remainders, raw connections, optimizer hints and `LIKE` escapes](#131-dirty-tracking-remainders-raw-connections-optimizer-hints-and-like-escapes)
- [138. Migration files on disk: `from_dir` and `copy_migrations`](#138-migration-files-on-disk-from_dir-and-copy_migrations)
- [153. Statement names, cache events and the SQL log](#153-statement-names-cache-events-and-the-sql-log)
- [155. Protected environments](#155-protected-environments)
- [172. Refusing writes, `preventing_writes()`](#172-refusing-writes-preventing_writes)
- [173. Connection URLs as values, `DatabaseUrl`](#173-connection-urls-as-values-databaseurl)
- [174. Pool keys as values, `PoolSettings`](#174-pool-keys-as-values-poolsettings)
- [183. Pool counters, flush, prepopulate and keepalive](#183-pool-counters-flush-prepopulate-and-keepalive)
- [187. A table with an optimizer hint, `from_raw`](#187-a-table-with-an-optimizer-hint-from_raw)
- [191. A deadlock victim retried, `TxOptions::retry`](#191-a-deadlock-victim-retried-txoptionsretry)
- [192. Generated columns, `#[column(generated)]`](#192-generated-columns-columngenerated)
- [193. Collation inside a query, `sql::collate`](#193-collation-inside-a-query-sqlcollate)
- [195. SQLite connection options: directories, `database_exists`, shared cache](#195-sqlite-connection-options-directories-database_exists-shared-cache)
- [196. Filtered binds in the SQL log](#196-filtered-binds-in-the-sql-log)
- [198. `Isolation::ReadUncommitted` on SQLite](#198-isolationreaduncommitted-on-sqlite)
- [200. Connection and driver settings](#200-connection-and-driver-settings)
- [202. Structure dump, load and purge](#202-structure-dump-load-and-purge)
- [203. SQLite connection config](#203-sqlite-connection-config)
- [204. Truncate a timestamp](#204-truncate-a-timestamp)
- [213. Database tasks, create and drop](#213-database-tasks-create-and-drop)
- [214. Generated columns, stored and virtual](#214-generated-columns-stored-and-virtual)
- [216. `strict_strings`: SQLite without double-quoted string literals](#216-strict_strings-sqlite-without-double-quoted-string-literals)
- [237. Portable date parts, SQLite extract](#237-portable-date-parts-sqlite-extract)
- [303. Data steps in migrations: `run` and `run_with_down`](#303-data-steps-in-migrations-run-and-run_with_down)
- [304. Database tasks: typed `CREATE DATABASE`, task messages, SQLite root, forced purge](#304-database-tasks-typed-create-database-task-messages-sqlite-root-forced-purge)
- [305. Schema-qualified models with quoted parts](#305-schema-qualified-models-with-quoted-parts)
- [308. Roles and shards](#308-roles-and-shards)
- [309. Structure dump: schema selection and per-driver flags](#309-structure-dump-schema-selection-and-per-driver-flags)
- [370. Typed `CREATE DATABASE` options](#370-typed-create-database-options)
- [439. `allow_retry` on statement events](#439-allow_retry-on-statement-events)
- [451. Connection URL corners](#451-connection-url-corners)
- [452. Structure dump and load](#452-structure-dump-and-load)
- [480. Nested `while_preventing_writes(false)`](#480-nested-while_preventing_writesfalse)
- [481. Pool preconnect and max_age jitter](#481-pool-preconnect-and-max_age-jitter)
- [482. connected_to(role)](#482-connected_torole)
- [483. Per-role pool sizes](#483-per-role-pool-sizes)
- [490. Locale switching for validation and error messages](#490-locale-switching-for-validation-and-error-messages)
- [500. Adapter odds and ends](#500-adapter-odds-and-ends)
- [511. Truncating tables](#511-truncating-tables)
- [516. SQLite connection settings](#516-sqlite-connection-settings)
- [519. Reflection round trip](#519-reflection-round-trip)
- [528. Query-log tags on COMMIT and ROLLBACK](#528-query-log-tags-on-commit-and-rollback)
- [532. Roles: `Routed::transaction` and `DatabaseSelector`](#532-roles-routedtransaction-and-databaseselector)
- [601. A migration under a running app](#601-a-migration-under-a-running-app)
- [536. `default_timezone`: local wall time](#536-default_timezone-local-wall-time)
- [523. A ledger of text versions](#523-a-ledger-of-text-versions)
- [526. The column cache: `columns_hash`, `reset_column_information`, dump](#526-the-column-cache-columns_hash-reset_column_information-dump)
- [582. Copying a SQLite table: `copy_table`](#582-copying-a-sqlite-table-copy_table)
- [589. `unprepared_statement`: one scope without prepared statements](#589-unprepared_statement-one-scope-without-prepared-statements)
- [590. A held connection verifies itself before a statement it cannot retry](#590-a-held-connection-verifies-itself-before-a-statement-it-cannot-retry)
- [593. Reference: the remaining public names](#593-reference-the-remaining-public-names)

## 47. Stamps, quiet writes, returned keys and schema tables

A model may carry several managed stamps (`updated_at` and `updated_on`, a `Date` is fine);
an upsert moves them only when a written value changed. `.no_touch()` is Rails'
`save(touch: false)`, `returning_keys` answers the keys an `insert_all` stored, and a
table named `schema.t` is quoted one part at a time.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g43_gadgets")]
# pub struct Gadget {
#     pub id: Id<Gadget, i32>,
#     pub name: String,
#     #[timestamp(created)]
#     pub created_at: Option<NaiveDateTime>,
#     #[timestamp(updated)]
#     pub updated_at: Option<NaiveDateTime>,
#     #[timestamp(updated)]
#     pub updated_on: Option<Date>,
# }
# #[model(table_name = "public.g43_ledgers")]
# pub struct Ledger { pub id: Id<Ledger, i32>, pub name: String }
# async fn guide_stamps(gadget: Gadget, tx: &Transaction<'_>) -> Result<()> {
// Both `updated` stamps are left as they are.
let quiet = gadget.change().set(Gadget::name, "fan").no_touch().update().on(tx).await?;
// The keys, and nothing else, come back: `INSERT … RETURNING "id"`.
let keys = Gadget::insert_all([Gadget::new().set(Gadget::name, "a"), Gadget::new().set(Gadget::name, "b")])
    .returning_keys().on(tx)
    .await?;
// `FROM "public"."g43_ledgers"`.
let ledgers = Ledger::query().all().on(tx).await?;
# let _ = (quiet, keys, ledgers);
# Ok(()) }
```

## 56. Looking at the schema: `db.schema()`

`db.schema()` (any executor: a pool, a transaction, a connection; the `Reflect` trait is in
the prelude) reads what the database says about a table: Rails' `connection.columns`,
`indexes`, `foreign_keys`, `table_exists?` and friends, returned as typed values. It is for
migrations, tests and tooling that look at a table the program did not declare; a model's
structure still comes from its `#[model]` struct, and table and column names are plain
strings in the `&str` forms because such a table is, by definition, not in the program; for a
table you declared, `columns_of::<Post>()`, `indexes_of::<Post>()`, `column_exists_of(Post::title)`
and the other `*_of` forms take the model and typed columns.

```rust
# use loco_orm::{prelude::*, migrate::reflect::*};
# async fn run(db: &Db) -> Result<()> {
let schema = db.schema();
if schema.table_exists("authors").await? {
    let name = schema.column("authors", "name").await?.unwrap();
    assert_eq!(name.ty, DbColumnType::Varchar);     // varchar / character varying
    assert_eq!(name.limit, Some(40));
    assert!(!name.null);
    assert_eq!(name.default_text(), Some("anon"));  // the literal, no quotes or cast
    assert_eq!(schema.primary_key("authors").await?, ["id"]);
}
let books = schema.indexes("books").await?;        // name, columns, unique, where_clause
let keys = schema.foreign_keys("books").await?;    // columns, primary_keys, on_delete, deferrable
let checks = schema.check_constraints("books").await?;
# let _ = (books, keys, checks);
# Ok(()) }
```

`columns` returns `DbColumn { name, sql_type, ty, null, default, limit, precision, scale,
primary_key, auto_increment, comment, .. }` in table order. A default is a
`DbDefault::Literal` (`'hello'`, `7`, `true`) or a `DbDefault::Expression` (`now()`,
`nextval(..)`). `tables`, `views`, `view_exists`, `data_source_exists`, `column_exists`,
`index_exists(table, &[cols])`, `index_named`, `foreign_key_exists`,
`foreign_key_exists_on(table, column)`, `foreign_key_name_exists`, `check_constraint_name_exists` and
`unique_constraints` (PostgreSQL) answer the `..exists?` questions. SQLite has no catalog for
unique constraints (they are indexes) and reports a foreign key's name only when the table was
created with one. `unique_constraints` also reports `nulls_not_distinct` (PostgreSQL 15+) and a
check's `validated`; a check added with `add_check_constraint_not_valid` is validated later by
`validate_check_constraint` (PostgreSQL). A binary column's default reads back as the bytes' text.

`table(name)` reads everything about one table in one value, a `DbTable { name, comment,
columns, indexes, foreign_keys, checks, uniques, exclusions }`, and `all_tables()` reads every
table with one statement per kind of object. The schema dump ([section 64](#64-schema-dump-and-database-tasks)) is made of the same
`DbTable`s, so what `db.schema().table("books")` returns is what the dump writes for `books`.
`enums()` and `extensions()` list the PostgreSQL enum types and extensions.

```rust
# use loco_orm::{prelude::*, migrate::{*, reflect::*}};
# async fn run(db: &Db) -> Result<()> {
let books: DbTable = db.schema().table("books").await?.expect("books exists");
assert_eq!(books.primary_key(), ["id"]);
assert!(books.indexes.iter().any(|i| i.columns == ["author_id", "title"] && i.desc == ["title"]));
let dump = db.dump_schema(&DumpOptions::new()).await?;
assert_eq!(dump.tables.iter().find(|t| t.name == "books"), Some(&books));
# Ok(()) }
```

## 64. Schema dump and database tasks

`Db::dump_schema` reads the database back as migration source. The same call works on SQLite
and PostgreSQL, and the text is the same for the same schema, so it can be committed and diffed:

```rust
# use loco_orm::{prelude::*, migrate::*};
# async fn run(db: &Db) -> Result<()> {
let dump = db.dump_schema(&DumpOptions::new().ignore("audit_log")).await?;
std::fs::write("db/schema.rs", dump.render()).expect("write schema");    // pub fn schema(s: &mut Schema) { s.create_table(..) .. }

let one = db.dump_schema(&DumpOptions::new().only(&["authors"])).await?;   // Rails' dump_table_schema
let no_fk = DumpOptions::new().without_foreign_keys();
let versions = db.dump_schema_versions().await?;    // INSERT INTO "schema_migrations" (version) VALUES ..
# let _ = (one, no_fk, versions);
# Ok(()) }
```

The file imports the DSL from `loco_orm`; `DumpOptions::crate_path("loco_rs::orm")` names another
path, and `DumpOptions::versions()` writes the migrations the database has as `s.versions([..])`.
The first line, `s.compat(Compat::V8_1)`, names the release whose defaults the dump leaves out, as Rails'
`ActiveRecord::Schema[8.1]` does, so a later loco-orm builds the same schema from it.
Objects with no word in the DSL (sequences, functions, triggers, composite types, domains, range
types) are written as `s.execute(..)`; `dump.not_dumped` names what cannot be written at all.

`Migrator::load_schema(schema)` drops everything and builds the database from the dump.
`Migrator::prepare(Some(schema), &[])` drops nothing: it loads the dump into an empty database, then
runs the migrations the dump does not hold. A database that has tables but no recorded migration is
`Error::UnrecordedDatabase`, and is left as it was.

`DatabaseTasks` is Rails' `db:*` without the environment: what a task would read from `ENV` is an
argument, and what it would print is returned.

```rust
# use loco_orm::{prelude::*, migrate::*};
# async fn run(db: &Db, migrations: &Migrations) -> Result<()> {
let tasks = DatabaseTasks::new("db");
DatabaseTasks::check_target_version(Some("20240101_01"))?;           // Err for "1__1"
let outcome = tasks
    .migrate(db, migrations, &MigrateOptions { version: Some("2".into()), verbose: true, ..Default::default() })
    .await?;                                            // goes down when 2 is below the current version
print!("{}", outcome.output);                           // == 2 AddIndex: migrating ====
print!("{}", DatabaseTasks::migrate_status(db, migrations).await?);
DatabaseTasks::create(&DbConfig::primary("sqlite://db/dev.sqlite3?mode=rwc")).await?;
# Ok(()) }
```

The tested version is `guide_dump` and `tasks` in `loco-orm/tests/suite_d/grp_x1_xb/x1_features.rs`.

## 67. Bulk writes on the pool, records as rows, one upsert `set`

`insert_all`, `returning`, `returning_keys` and a bulk `upsert_all` take the pool. One
statement is atomic by itself; a list that needs several (more rows than the bind limit
allows, or rows that set different optional columns) opens a transaction of its own on a
pool and joins yours inside one, so it is all or nothing either way. A `Connection` does not
compile. The examples use this model; `guide_67` in `loco-orm/tests/suite_i/grp_aw_correlate/b7w_features.rs` is the
tested version, verbatim.

```rust
# fn main() {}
# use loco_orm::prelude::*;
#[model(table_name = "b7w_parts")]
pub struct Part {
    pub id: Id<Part, i32>,
    pub code: String,        // unique
    pub note: Option<String>,
    pub hits: i32,
    #[timestamp(created)] pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)] pub updated_at: Option<NaiveDateTime>,
}
```

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "b7w_parts")]
# pub struct Part {
#     pub id: Id<Part, i32>,
#     pub code: String,
#     pub note: Option<String>,
#     pub hits: i32,
#     #[timestamp(created)] pub created_at: Option<NaiveDateTime>,
#     #[timestamp(updated)] pub updated_at: Option<NaiveDateTime>,
# }
# async fn run(db: &Db) -> Result<()> {
// No `db.transaction(..)` needed: any chunking is wrapped for you.
Part::insert_all([Part::new().set(Part::code, "g1").set(Part::hits, 0), Part::new().set(Part::code, "g2").set(Part::hits, 0)])
    .run().on(db)
    .await?;
# Ok(()) }
```

A whole record is a row to insert: every column as the record holds it, key and timestamps
included, with no `generate` fill, no STI default and no validation. That is what fixtures,
seeds and copies need:

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "b7w_parts")]
# pub struct Part {
#     pub id: Id<Part, i32>,
#     pub code: String,
#     pub note: Option<String>,
#     pub hits: i32,
#     #[timestamp(created)] pub created_at: Option<NaiveDateTime>,
#     #[timestamp(updated)] pub updated_at: Option<NaiveDateTime>,
# }
# async fn run(db: &Db) -> Result<()> {
let snapshot: Vec<Part> = Part::filter(Part::code.like("g_")).all().on(db).await?;
Part::filter(Part::code.like("g_")).delete_all().on(db).await?;
Part::insert_all(snapshot).run().on(db).await?;   // the same ids and timestamps
# Ok(()) }
```

An upsert's `update_all_columns()` writes every column the row sets (except the target, the
key and `created_at`). `set(column, value)` is one method for every column: a value, or an
expression over the stored and proposed row; a nullable column also takes `Some(v)` and
`None` (NULL). `None` on a NOT NULL column does not compile.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "b7w_parts")]
# pub struct Part {
#     pub id: Id<Part, i32>,
#     pub code: String,
#     pub note: Option<String>,
#     pub hits: i32,
#     #[timestamp(created)] pub created_at: Option<NaiveDateTime>,
#     #[timestamp(updated)] pub updated_at: Option<NaiveDateTime>,
# }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::excluded;
Part::upsert(Part::new().set(Part::code, "g1").set(Part::hits, 5))
    .on_conflict(Part::code)
    .set(Part::hits, Part::hits + excluded(Part::hits))
    .set(Part::note, None::<String>)
    .run().on(db)
    .await?;
# Ok(()) }
```

## 116. Transaction options, timeouts, lazy transactions

`Db::transaction_with(options, block)` and `Db::begin_with(options)` take a `TxOptions`. The
isolation level is the closed enum `Isolation` (`ReadUncommitted`, `ReadCommitted`,
`RepeatableRead`, `Serializable`), so Rails' `isolation: :unknown_level` does not compile.

```rust,no_run
# // no_run: needs PostgreSQL (isolation levels, SET LOCAL timeouts)
# use loco_orm::prelude::*;
# async fn run(db: &Db) -> Result<()> {
use std::time::Duration;
use loco_orm::{Isolation, Retry, TxOptions};

db.transaction_with(
    TxOptions::new()
        .isolation(Isolation::RepeatableRead)
        .lock_timeout(Duration::from_millis(250))     // SET LOCAL lock_timeout
        .statement_timeout(Duration::from_secs(2))    // SET LOCAL statement_timeout
        .retry(Retry::times(3)),                      // the whole block again on a retryable error
    async |tx| {
        assert_eq!(tx.isolation(), Some(Isolation::RepeatableRead));
        Ok::<_, Error>(())
    },
).await?;
# Ok(()) }
```

- **PostgreSQL** sends `BEGIN ISOLATION LEVEL .. [READ ONLY] [DEFERRABLE]`. `read_only` makes a
  write fail with `Error::ReadOnly`. A statement that outwaits `lock_timeout` is
  `Error::LockTimeout`; one that outruns `statement_timeout` is `Error::StatementTimeout`.
  `ConnectOptions::lock_timeout` (default 5 s) and `statement_timeout` (default 30 s) are set on every
  connection; a transaction narrows them with `SET LOCAL`, which ends with it.
- **SQLite** is serializable: any `isolation(..)` is `Error::TransactionIsolation` (Rails raises
  `TransactionIsolationError` too), but for `ReadUncommitted` on a shared-cache pool
  ([section 198](#198-isolationreaduncommitted-on-sqlite)); `read_only`, `deferrable` and the timeouts are `Error::Unsupported`. `immediate()` is what SQLite does anyway.
- **Inside a transaction** a block cannot change the level: `tx.transaction_with(isolation(x), ..)`
  is `Error::TransactionIsolation` unless `x` is the level the transaction already has.
  `tx.isolation()` / `savepoint.isolation()` answer `Option<Isolation>`.
- **A default level** lives on a handle, never in ambient state: `ConnectOptions::default_isolation`,
  or `db.with_default_isolation(level)?`, a clone of the pool that begins every transaction
  at `level` unless the options name another. A transaction has no method that sets one, so
  "a default set inside an open transaction" does not compile.
  A write on such a handle (`Item::new().create(&scoped)`) runs in a transaction at that level, as Rails
  wraps `create!`. `db.with_lock(&row, TxOptions::new().isolation(..), async |tx, locked| ..)` re-reads
  the row `FOR UPDATE` in a transaction with those options (`record.with_lock(isolation:)`).
  `TxOptions::lock_for_share()` reads it `FOR SHARE` (`record.with_lock("FOR SHARE")`) and `lock_nowait()` fails with
  `Error::LockTimeout` in place of waiting for a held row; SQLite has no row locks. Where writes are
  prevented (`preventing_writes`, a reading role) a locking read is `Error::ReadOnly`, as in Rails.
- **Joinable** (`TxOptions::new().joinable(false)`, Rails `joinable: false`): `tx.is_joinable()` /
  `sp.is_joinable()` answer `true` unless the transaction or block was begun with `joinable(false)`
  (a harness's fixture transaction is not joinable either). A `transaction(..)` or
  `db.transaction(..)` inside a joinable one joins it; inside one that is not, it is a savepoint.
  `tx.with_lock(&row, TxOptions::new().joinable(false), async |sp, locked| ..)` is the nested form of
  `db.with_lock`: a savepoint that re-reads the row `FOR UPDATE`, rolled back alone on `Err`.
- **Retry** re-runs the block in a new transaction on `Error::is_retryable()` (a deadlock, a
  serialization failure, a lock timeout), up to `Retry::times(n)` more attempts with jittered backoff, never
  after an outcome-unknown error. The block must be repeatable.

### Lazy transactions

A `transaction` block sends its `BEGIN` with its first statement: a block that runs none sends
nothing, and neither does a savepoint block inside it. A nested block opened while its parent has
written nothing takes no savepoint; if it rolls back, the parent restarts (Rails'
`RestartParentTransaction`). `begin()` and `TxOptions::eager()` send the `BEGIN` at once
(`disable_lazy_transactions!`), `TxOptions::lazy()` makes a guard wait, and `tx.materialize()`
sends it now. A block that joins its parent in Rails is the parent's handle here; a block you
want undone separately is `tx.transaction(..)`.

`tests/suite_d/grp_st_w4/to_features.rs` runs this page on SQLite and PostgreSQL (`guide_options_page`).

## 118. Reflection is a value, and an extension is a trait

Rails' `reflect_on_association(:posts)` returns an object. Here the same question is asked of the
relation marker and answered with a plain value: `RelationInfo::describe(Author::posts)`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Author>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Comment>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Tag>(&db).await?; loco_orm::guide::bookstore::worlds::create_table::<Essay>(&db).await?; run(&db).await }
# #[model(table_name = "hb_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# #[has_many(comments: Comment, through = posts, source = comments)]
# #[has_one(essay: Essay, foreign_key = writer_name, primary_key = name)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "hb_posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment)]
# #[has_and_belongs_to_many(tags: Tag, join_table = "hb_posts_tags")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# #[model(table_name = "hb_comments")]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Option<Id<Post>>, pub body: String }
# #[model(table_name = "hb_tags")]
# #[has_and_belongs_to_many(posts: Post, join_table = "hb_posts_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table_name = "hb_essays")]
# #[belongs_to(writer: Author, foreign_key = writer_name, primary_key = name)]
# pub struct Essay { pub id: Id<Essay>, pub writer_name: Option<String> }
# use loco_orm::load::chain_of;
# use loco_orm::habtm_join_table;
# async fn run(db: &Db) -> Result<()> {
let posts = RelationInfo::describe(Author::posts);
posts.kind;                        // "has_many"        (reflection.macro)
posts.target;                      // "Post"            (reflection.klass)
posts.target_table;                // "hb_posts"        (reflection.table_name)
posts.foreign_key;                 // Some("author_id") (reflection.foreign_key)
posts.association_primary_key;     // Some("id")
posts.active_record_primary_key;   // Some("id")
posts.collection;                  // true              (reflection.collection?)
posts.scoped;                      // false: declared without a `scope` (reflection.scope)

let comments = RelationInfo::describe(Author::comments);   // has_many :comments, through: :posts
comments.through;                  // true              (a ThroughReflection)
comments.foreign_key;              // None: a through has one per link
chain_of(Author::comments);        // [comments, posts]  (reflection.chain)

RelationInfo::describe(Post::tags).join_table;      // Some("hb_posts_tags")
habtm_join_table("catalog_categories", "catalog_products");  // "catalog_categories_products"
# Ok(()) }
```

`has_and_belongs_to_many(posts: Post)` without `join_table` takes the name Rails derives from the
two table names (`habtm_join_table`: lexical order, a shared `prefix_` or `prefix.` written once);
`join_table = ".."` names it. `foreign_key` and `association_foreign_key` of a reflection are
`RelColumn` values (`.table()`, `.name()`), `counter_cache` on a `has_many` defaults to
`<assoc>_count`, and `post.assoc(Post::comments).size().on(db)` reads that counter column when it holds
a number. `RelationInfo::nested` is a `through` over more than two links, a habtm counting two. A row that builds a
reflection from a hash of options (`Reflection.create(:has_many, :x, nil, { class_name: .. })`),
passes a class where a string belongs, or asks a model without a key for its primary key has no
Rust form: a target is a type, a relation is a marker and a link needs a key.

An association extension (`has_many :comments do def find_most_recent .. end`, `extend: Mod`,
`-> { extending(Mod) }`) is a trait implemented for the proxy of that one relation. The proxy gives
the collection as a query:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "hb_authors")]
# #[has_many(posts: Post, foreign_key = author_id)]
# #[has_many(comments: Comment, through = posts, source = comments)]
# #[has_one(essay: Essay, foreign_key = writer_name, primary_key = name)]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "hb_posts")]
# #[belongs_to(author: Author)]
# #[has_many(comments: Comment)]
# #[has_and_belongs_to_many(tags: Tag, join_table = "hb_posts_tags")]
# pub struct Post { pub id: Id<Post>, pub author_id: Option<Id<Author>>, pub title: String }
# #[model(table_name = "hb_comments")]
# pub struct Comment { pub id: Id<Comment>, pub post_id: Option<Id<Post>>, pub body: String }
# #[model(table_name = "hb_tags")]
# #[has_and_belongs_to_many(posts: Post, join_table = "hb_posts_tags")]
# pub struct Tag { pub id: Id<Tag>, pub name: String }
# #[model(table_name = "hb_essays")]
# #[belongs_to(writer: Author, foreign_key = writer_name, primary_key = name)]
# pub struct Essay { pub id: Id<Essay>, pub writer_name: Option<String> }
# use loco_orm::write::HasManyOf;
# async fn run(db: &Db) -> Result<()> {
# let post: Post = any();
trait CommentsExtension {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Comment>>;
}
impl CommentsExtension for HasManyOf<'_, post::comments> {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Comment>> {
        self.query().order(Comment::id.desc()).first().on(db).await
    }
}

post.assoc(Post::comments).find_most_recent(db).await?;   // another relation's proxy has no such method
# Ok(()) }
```

`tests/suite_j/grp_fixtures_ij/hb_features.rs` runs this page on SQLite and Postgres (`guide_reflection_page`).

## 125. Conditional DDL, constraints, comments, bulk alters and table names in migrations

**`if_exists` / `if_not_exists`.** An index, a foreign key and a check already took them ([migrations, section 3.6](migrations.md#36-indexes-checks-and-foreign-keys)). The
rest of the migration DSL has a sibling method each, so a call that does nothing when the object is
already (or not) there reads as it does in Rails:

```rust
# use loco_orm::migrate::*;
# fn run(s: &mut Schema) {
s.create_table_if_not_exists("tags", |t| { t.id(); });   // CREATE TABLE IF NOT EXISTS
s.create_table_force("tags", |t| { t.id(); });           // DROP TABLE IF EXISTS, then create (force: true)
s.drop_table_if_exists("tags");
s.drop_tables_if_exists(["tags", "taggings"]);
s.add_column_if_not_exists("posts", "slug", |c| { c.string().null(); });
s.remove_column_if_exists("posts", "slug");
s.add_check_constraint_if_not_exists("posts", "positive", "votes >= 0");
s.add_reference("posts", "author_id", "users").if_not_exists();
s.join_table("artists", "musics").if_exists().drop(|_| {});
# }
```

The inverse of a conditional call does only what the call did: going down never drops a table or
column the migration did not make. `create_table_if_not_exists` inverts to a plain `drop_table`,
`add_column_if_not_exists` to a `remove_column` that skips when the call skipped. On SQLite the
column forms read the migrations' catalog (SQLite has no `ADD COLUMN IF NOT EXISTS`). Rails'
`t.remove :c, if_exists: true` and `t.string :c, if_not_exists: true` inside `change_table` raise
`ArgumentError`; here `remove` returns nothing and `ColumnBuilder` has no `if_not_exists`, so they do
not compile.

**Unique and exclusion constraints** (PostgreSQL; SQLite answers `Unsupported`):

```rust,no_run
# // no_run: needs PostgreSQL (unique and exclusion constraints)
# use loco_orm::migrate::*;
# fn run(s: &mut Schema) {
s.add_unique_constraint("sections", ["position"]).deferrable_immediate().name("unique_position");
s.add_unique_constraint_using_index("sections", "unique_index");   // promote an index
s.remove_unique_constraint("sections", ["position"]);              // inverse: adds it back
s.remove_unique_constraint_named("sections", "unique_position");   // no columns, no inverse
s.add_exclusion_constraint("invoices", "daterange(start_date, end_date) WITH &&")
    .using("gist").where_("start_date IS NOT NULL").deferrable();
s.change_table("sections", |t| { t.unique_constraint(["position"]).deferrable(); });
# }
```

The default names are Rails': `uniq_rails_<hash>` and `excl_rails_<hash>`. `deferrable()` takes no
value (`deferrable: true` does not compile), and `using_index` is its own call (columns and
`using_index` together does not compile).

**Comments** (PostgreSQL; ignored on SQLite): `t.comment("..")` inside `create_table`,
`.comment("..")` on an index, `s.change_table_comment("t", Some("old"), Some("new"))` and
`s.change_column_comment("t", "c", from, to)` (`None` is no comment). Both name both sides, so they
reverse; Rails' one-value form has no inverse and does not exist. `c.no_comment()` in `change_column`
removes a column's comment. The dump writes them back (`t.comment(..)`, `.comment(..)` on columns and
indexes, a primary key's comment on `t.id()`), and writes a check added `NOT VALID` as
`s.add_check_constraint_not_valid(..)` after the table.

**Validating a foreign key** added with `.validate(false)`: `s.validate_foreign_key("astronauts",
"rockets")` (columns inferred; `.column(..)` / `.name(..)` pick another),
`s.validate_foreign_key_named("astronauts", "fancy_fk")`, `s.validate_constraint("t", "name")`. A key
the table does not have is `Error::Configuration`; SQLite has no unvalidated keys and sends nothing.

**Bulk `change_table`.** `s.change_table_bulk("people", |t| { .. })` is Rails' `bulk: true`: on
PostgreSQL the neighbouring column additions, removals and changes are one `ALTER TABLE` (an index, a
rename or a backfill ends the group; comments follow it); SQLite has no bulk alter and runs them one
by one. It records as one `change_table` operation and its inverse reverses the block. `add_timestamps`
is one statement on PostgreSQL.

**Table name affixes and the bookkeeping tables.** `Migrations::new().table_names(&TableNames::new("p_",
"_s"))` (or `Migrator::table_names`) puts a prefix and suffix around every table the migrations name,
foreign key targets included; an index or key named by default follows its table, a name you gave
stays. `Migrator::ledger_table("changed")` renames `schema_migrations`. `Migrator::environment("test")`
stores the environment in `ar_internal_metadata` (key `environment`) before any migration runs, so it
is there when one fails; `InternalMetadata` reads and writes the table (`get`, `set`, `delete_all_entries`,
`create_table`, `drop_table`), `.enabled(false)` keeps none, and `Migrator::internal_metadata(..)` says
where it lives. The tasks that take only the `Db` (`truncate_all`, `dump_schema`, `dump_schema_versions`,
`check_protected_environments`, `migrate_status`) use the names a migrator on that `Db` used. A process that
runs no migrator first gives them once, affixes included, and its migrators start from them too:
`ConnectOptions::new(url).ledger_table("p_schema_migrations").internal_metadata(InternalMetadata::new().table("p_ar_internal_metadata"))`,
or `DbConfig::ledger_table` and `DbConfig::internal_metadata_table`. `truncate_all` empties nothing and
returns `Error::Configuration` when it finds such a table under a name nothing gave. Messages about the ledger name
the table that is in use. A table you write yourself through `SchemaMigration` or `InternalMetadata` is left alone too.

`loco-orm/tests/suite_i/grp_misc_4/mg_features.rs` runs this page on SQLite and PostgreSQL
(`guide_conditional_ddl`, `guide_constraints`, `guide_comments`, `guide_validate_foreign_key`,
`guide_bulk_change_table`, `guide_table_names_and_metadata`).

## 126. Query logs, annotate, the statement cache and index-aware uniqueness

**Query logs** are Rails' `ActiveRecord::QueryLogs`: a `/*key:value,..*/` comment on every statement of
a pool. They are configured on the `Db`, not globally, and the tags are a closed enum plus typed custom
tags (a `TagName` constant and one of four sources), never a string map. Tags are written in name
order, a tag whose value is `None` is dropped, and a comment with no tag is not written.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagFormat, TagName, TagValue};
# const PID: TagName = TagName::new("pid");
# async fn run(db: &Db) -> Result<()> {
# let id: Id<Post> = any();
const REQUEST_ID: TagName = TagName::new("request_id");

db.set_query_logs(
    QueryLogs::new()
        .application("blog")
        .tag(Tag::Application)                       // application:blog
        .tag(Tag::Controller)                        // from the context
        .tag(Tag::Action)
        .tag(Tag::context(REQUEST_ID))               // the context's value under that name
        .tag(Tag::call(PID, || Some(TagValue::Int(std::process::id() as i64))))
        .format(TagFormat::Legacy)                   // or SqlCommenter: key='url%20encoded'
        .prepend(false)                              // true: the comment goes first
        .cache(true),                                // build once per handle
);
let request = db.with_query_context(QueryContext::request("posts", "show").with(REQUEST_ID, "9f2"));
Post::find(id).on(&request).await?;   // ... /*action:show,application:blog,controller:posts,request_id:9f2*/
# Ok(()) }
```

A Loco app's **context** is the controller and action of the request, or the job: a `QueryContext`
value carried by a `Db` handle (`with_query_context`). There is no thread-local; a transaction,
connection or replica taken from the handle keeps the context. Build one per request (or job) at the
top of the handler and pass that handle down. With `cache(true)` the comment is built once per
handle and again after `set_query_logs`. `clear_query_logs()` turns it off.
A tag that needs to know *which* connection runs the statement reads `context.connection()`, which a
dedicated connection (`db.acquire()`) fills with its own `conn.id()`:
`Tag::from_context(SAME, move |context| Some(TagValue::Bool(context.connection() == Some(conn.id()))))`.
A context built with `with_connection(id)` keeps that id.
`BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`, `ROLLBACK TO SAVEPOINT` and `RELEASE SAVEPOINT` carry the
comment too, as in Rails.

**annotate** writes the comment Arel writes: after the clauses of a select and before `ORDER BY`, at
the end of an `UPDATE` or `DELETE` (`Post::query().annotate("foo").delete_all().on(db)` ends `/* foo */`).
`*/` and `/*` inside a note are spaced apart; a note's own delimiters are stripped; repeats drop.

**The statement cache** renders a query once. `StatementCache::<Book, (String,)>::new(|(name,)|
Book::filter(Book::name.eq(name)))` builds it with typed slots; `cache.execute(("my book".into(),),
&db)` sends the same SQL text with that value, and the next call's value never reaches this one.
`cache.renders()` is how many times the SQL was rendered (once per dialect used). A slot the query
never uses is `Error::Configuration`. A slot can be a `String`, `i16`/`i32`/`i64`, `Uuid` or an `Id`.

**Index-aware uniqueness.** `#[validate(uniqueness)]` on an unchanged, stored record sends no query only
when a unique, non-partial index over the column and its scope already guards the table, as Rails 7.1+
decides from `schema_cache.indexes`. The index list is read once per pool through schema reflection
(an internal read, not reported to `on_statement`) and forgotten by `db.clear_schema_cache()`. A
`conditions = f`, a `case_insensitive` or an explicit `case_sensitive` always asks.

`tests/suite_a/grp_qgen_sr/ql_features.rs` runs this page on SQLite and Postgres (`guide_query_logs`,
`guide_statement_cache`, `guide_unique_index`).

## 130. Index and enum renames, timestamp checks, extensions, virtual tables and more migration DDL

**Renaming an index.** `s.rename_index("posts", "old_idx", "new_idx")` (or `t.rename_index(..)` in
`change_table`) is `ALTER INDEX` on PostgreSQL and a drop and create on SQLite, so the columns and the
`WHERE` clause stay. It inverts by swapping the names; an index the table does not have, or a name over
the dialect's limit, is `Error::Configuration`.

```rust
# use loco_orm::migrate::*;
# fn run(s: &mut Schema) {
s.add_index("posts", "title").name("old_idx").where_("published");
s.rename_index("posts", "old_idx", "new_idx");
# }
```

**Renaming enum types and values** (PostgreSQL; nothing on SQLite): `s.rename_enum("dog_breed", "breed")`
and `s.rename_enum_value("breed", "retriever", "lab")`. Both values are required (Rails' "without
`from:`" and "without `to:`" are `IrreversibleMigration`; here they do not compile). On SQLite a column of
the enum keeps the old text, so renaming a value that a column uses is `Error::Unsupported`.

**Timestamp checks.** A `Migrator` refuses a migration whose version is not below tomorrow's
`YYYYMMDDHHMMSS` with `Error::InvalidMigrationTimestamp` (a version at or past that bound: 18 digits is, and so is one a month ahead);
a small number such as `1` is fine. `Migrator::validate_migration_timestamps(false)` and
`timestamped_migrations(false)` are Rails' options of the same names.

**Extensions and schemas** (PostgreSQL; `Unsupported` on SQLite): `s.enable_extension("hstore")`,
`s.disable_extension("hstore")` (`disable_extension_cascade` is `force: :cascade`),
`s.create_schema("my_schema")`, `s.drop_schema("my_schema")`; each inverts to its pair. A table in a schema is
named `my_schema.values`, and so is a constraint added to it (`s.add_check_constraint("my_schema.values", ..)`); its indexes live in that schema. Reflection (`check_constraints("values")`, `unique_constraints`, `exclusion_constraints`) reads the current schema only, so a same-named table in `my_schema` is not listed. The dump writes `s.enable_extension(..)`.

```rust,no_run
# // no_run: needs PostgreSQL (extensions and schemas)
# use loco_orm::migrate::*;
# fn run(s: &mut Schema) {
s.enable_extension("citext");
s.create_schema("my_schema");
s.create_table("my_schema.values", |t| { t.id(); t.integer("value").null(); });
s.add_index("my_schema.values", "value");
# }
```

**Checks added `NOT VALID`** in `change_table`: `t.check_constraint_not_valid("quantity_check", "quantity > 0")`,
then `t.validate_check_constraint("quantity_check")` or `t.validate_constraint("name")`.

**Virtual tables** (SQLite): `s.create_virtual_table("searchables", "fts5", ["content", "meta UNINDEXED"])`;
`s.drop_virtual_table_with("searchables", "fts5", [..])` reverses it. A bare `s.drop_virtual_table("t")` has
no definition and is irreversible.

**`INCLUDE` indexes** (PostgreSQL): `s.add_index("t", "last_name").include(["foo", "bar"])`;
`schema().indexes("t")` returns them as `DbIndex::include`.

**Typed references.** `s.add_reference("taggings", "user_id", "users").key(|c| { c.string(); })` is Rails'
`type: :string`; `t.morph("taggable").key(|c| { c.small_integer(); })` (Rails `limit: 2`) types the polymorphic id.

**Tables from a query.** `s.create_table_as("first_person", "SELECT id FROM people WHERE id = 1")` (raw SQL, as in Rails; the same goes for the module and values of `create_virtual_table`) or
`s.create_table_as_query("first_person", &Person::query().filter(..).select(Person::id))` for a typed query, which writes the
query with its values inline (DDL takes no binds). It inverts to `drop_table`. `s.create_table_force_cascade(..)`
is `force: :cascade`: PostgreSQL `DROP TABLE IF EXISTS .. CASCADE` (a table that a foreign key points at can
then be re-created); SQLite has no `CASCADE`.

**Other.** `t.xml("body")` (PostgreSQL `xml`). `s.primary_key_prefix(PrimaryKeyPrefix::TableNameWithUnderscore)`
names the key `t.id()` makes for the tables after it (`testing_id`; `TableName` is `testingid`); the ledger's
key stays `version`. `migrator.up_matching(|version, name| name == "add_last_name")` and `down_matching(..)`
run only the migrations the closure accepts.

`loco-orm/tests/suite_c/grp_m2_q5/m2_features.rs` runs this page on SQLite and PostgreSQL (`guide_rename_index`,
`guide_rename_enum`, `migration_versions_are_checked_as_timestamps`, `guide_extensions_and_schemas`,
`guide_validate_check_in_change_table`, `guide_virtual_tables`, `guide_include_index_reflects`,
`guide_reference_key_type`, `guide_create_table_as`, `guide_force_cascade`, `guide_primary_key_prefix`,
`guide_migration_filter`).

## 131. Dirty-tracking remainders, raw connections, optimizer hints and `LIKE` escapes

A record is a stored row; what Rails keeps in the record, loco-orm keeps in the changeset (`change()`)
or in the `Saved` a write answers. These are the remaining readers.

**Assigning a key.** `person.id = 42; person.save!` is `person.change().rekey(Id::new(42)).update().on(db)`:
`UPDATE people SET id = 42 .. WHERE id = <stored>`, still guarded by the lock version. A composite key
takes its tuple (`book.change().rekey((42, 42))`). Before the write `attribute_was(Person::id)` answers
the stored key and `attribute(Person::id)` the assigned one. Another row's key is `Error::UniqueViolation`.
`delete` of the record deletes the stored row: the assignment lives in the changeset, which `delete` never reads.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let person: Person = any();
# let db: Db = any();
let moved = person.change().rekey(Id::new(42)).update().on(&db).await?;
# Ok(()) }
```

**A rolled-back write.** Rails' record is dirty again after `raise ActiveRecord::Rollback`. Take the
`Saved` out of the block and ask it: `saved.rolled_back(original)` is the changeset over the row as it was,
holding each column the write changed (the managed `updated_at` and the lock version are left to the retry);
`first.and_then(second)` takes two saves of one transaction together (each column keeps the earlier `was`
and the later `now`). A changeset and a create shape can also be cloned before the write (`Clone`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let topic: Topic = any();
# let db: Db = any();
let saved = db.transaction(async |tx| {
    let saved = topic.clone().change().set(Topic::title, "Ruby on Rails").update_saved().on(tx).await?;
    tx.set_rollback_only();
    Ok::<_, Error>(saved)
}).await?;
let dirty = saved.rolled_back(topic);                  // topic.changes["title"] == [was, now]
let retried = dirty.update_saved().on(&db).await?;          // topic.save; topic.saved_changes
# Ok(()) }
```

**A new record's changes.** `Topic::new().set(Topic::title, "x")` answers `changes()`, `will_save_change_to(col)` and
`attribute_change(col)` (`(None, Some("x"))`: a new record's `was` is NULL).

**A belongs_to's changes.** `change.association_changed(Book::order)` is `book.order_changed?` (its foreign key
columns, and a polymorphic one's type, differ); `saved.association_previously_changed(Book::order)` is
`order_previously_changed?`. `book.assoc(Book::order).set_saved(&order).on(db)` assigns and saves, answering the `Saved`.
`record.touch_saved().on(db)` is `touch` with `saved_changes` (the stamps and a bumped lock version).

**Raw connection.** `db.raw_connection()` takes the connection: lazy transactions are switched off for the pool
(`disable_lazy_transactions!`), so an empty `transaction` block sends `BEGIN` and `COMMIT`; `db.enable_lazy_transactions()`
switches them back. `conn.raw_connection().await?` on a connection from `db.acquire()` does it for that connection alone,
until it is given back, as in Rails. `tx.raw_connection().await?` first sends the `BEGIN` and every `SAVEPOINT`; `.execute(sql)` runs a statement.

**Optimizer hints.** `Post::query().optimizer_hints("NO_INDEX(posts)")` renders `SELECT /*+ NO_INDEX(posts) */ ..`
right after `SELECT` (before `DISTINCT`), joined by a space, deduplicated across `merge` (a blank hint is dropped), and sanitised as `annotate` is
(`**//X//**` becomes `** //X// **`, a leading `/*+` and trailing `*/` are stripped).

**`LIKE` escapes.** `sanitize_like(text, escape)` puts `escape` before `%`, `_` and itself;
`LikePattern::literal(text, escape)` is that text with `ESCAPE 'escape'`, so `Post::title.like(LikePattern::literal(term, '!'))`
matches the term literally (Rails `sanitize_sql_like(term, "!")`).

**Timestamps and indexes.** `t.timestamps().null().index()` is `t.timestamps null: true, index: true`: an index on
`created_at` and one on `updated_at` (`index_<table>_on_created_at`, `..._on_updated_at`).

**Refused at compile time.** `#[has_many(.., query_constraints = (a, b))]` and `#[has_one(..)]` with it are errors,
with Rails' sentence: use `foreign_key = (a, b)` instead. `RelationInfo::describe(rel).foreign_key` names the one column of
an ordinary link, and `foreign_key_columns(rel)` every column of a composite one.

`tests/suite_f/grp_d1838_dy/dy_features.rs` runs this page on SQLite and Postgres (`guide_rekey`, `guide_rolled_back`,
`guide_raw_connection`, `guide_hints_and_like`).

## 138. Migration files on disk: `from_dir` and `copy_migrations`

A migration is a Rust type ([migrations, section 3](migrations.md#3-writing-a-migration)), so a file that Rails would `load` is known here by its name only:
`<version>_<name>[.<scope>].rb|rs`. `Migrations::from_dir` lists a directory (subdirectories
included) the way Rails' `MigrationContext#migrations` does; the migrations it makes do nothing
when run, so status, `up_to`, `current_version` and pending checks work over them, which is what
copying between apps needs.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use std::path::{Path, PathBuf};
# use loco_orm::migrate::{copy_migrations, CopyOptions, Migrations, Migrator};
# async fn run(db: &Db) -> Result<()> {
# let a: PathBuf = any();
# let b: PathBuf = any();
let migrations = Migrations::from_dir("db/migrate")?;                       // one directory
let migrations = Migrations::from_dirs(&[a.as_path(), b.as_path()])?;      // merged by version
Migrator::new(db, migrations).status().await?;

// ActiveRecord::Migration.copy(dest, bukkits: "engine/db/migrate")
let copied = copy_migrations(
    Path::new("db/migrate"),
    &[("bukkits", Path::new("engine/db/migrate"))],
    CopyOptions::default().on_skip(|scope, m| println!("skipped {scope} {}", m.class_name())),
)?;
# Ok(()) }
```

A copy is numbered after the last migration of the destination: at least the current UTC
timestamp, and one more than the last version when that is later (`.at(t)` sets "now"; `.sequential()`
is `timestamped_migrations = false`). Its file is `<version>_<name>.<scope>.<ext>` with a
`# This migration comes from <scope> (originally <version>)` comment after any `frozen_string_literal` /
`coding` magic comment. A name the destination has already is left out; `on_skip` runs when that name
came from another scope. Two files with one version or one name are `Error::Configuration`.

`tests/suite_c/grp_m2_q5/mi_features.rs` runs this page (`guide_migration_files`).

## 153. Statement names, cache events and the SQL log

A statement a model sends carries a name, as Rails' `payload[:name]` does: `StatementEvent::name()` is
`Book Load`, `Book Eager Load`, `Book Exists?`, `Book Count` (also a grouped `count`), `Book Sum`, `Book Average`, `Book Minimum`,
`Book Maximum`, `Book Pluck`, `Book Ids`, `Book Create`, `Book Update`, `Book Destroy`, `Book Update All`, `Book Delete All`,
`Book Insert`, `Book Bulk Insert`, `Book Upsert` or `Book Bulk Upsert`; catalog reads are `SCHEMA`, `EXPLAIN` runs are `EXPLAIN` and
`BEGIN`, `COMMIT`, `ROLLBACK` and savepoints are `TRANSACTION`; raw SQL has no name. `kind()` is the same fact as a `StatementKind`. A read the query cache answers
(`Cached::new(&db)`) is reported too, with `cached()` true, zero `elapsed()` and the cached row count.

`Db::log_statements()` writes Rails' log line for each statement to the `tracing` target `loco_orm::sql` at `DEBUG`:

```text
Developer Load (0.3ms)  SELECT "developers".* FROM "developers" WHERE "developers"."id" IN (?, ?)  [["id", 1], ["id", 2]]
CACHE Developer Load (0.0ms)  SELECT "developers".* FROM "developers"
```

Level gating is `tracing`'s: a subscriber at `INFO` sees nothing. Bind columns are named from the SQL text
(`"id" = ?`, `IN (?, ?)`, `INSERT (cols) VALUES`, `LIMIT ?`; an unnamed bind prints `nil`), a binary bind prints
`<16 bytes of binary data>` and never its bytes, and `SCHEMA` / `EXPLAIN` statements write nothing (`log_line()` is
`None`). `StatementEvent::log_line()`, `loggable_binds()` and `bind_names()` give the pieces without `tracing`;
`type_casted_binds()` is Rails' `payload[:type_casted_binds]`, the binds as JSON values.

The SQL of a line is the text as it was sent, line breaks included, as in Rails. `format_sql_log(&entry, true)` writes the
line in Rails' colours.

Addendum to [section 153](#153-statement-names-cache-events-and-the-sql-log): query-cache answers reach only hooks registered with `Db::on_statement_with_cached` (and `Db::log_statements`). Plain `on_statement` hooks never see `cached()` events, so existing statement counters are unchanged (Rails' own `assert_queries_count` likewise ignores `payload[:cached]`).
### Composite keys from strings, readonly relations, module table names

A string id is parsed at the caller boundary into the key's Rust type, then handed to the writer:
`author.assoc(CrAuthor::books).set_ids(parsed).on(&tx)` and `CrOrder::counters([parsed]).reset(CrOrder::books)` take
`(Id<CrAuthor>, i32)`, not `["1", "2"]`. A `readonly` relation yields `Readonly<T>` rows with no write API. A module's
table prefix or suffix is written on the model: `#[model(table_prefix = "global_")]`, `#[model(table_suffix = "_global")]`;
an explicit `table_name = ".."` is used as written.

Addendum to [section 153](#153-statement-names-cache-events-and-the-sql-log): `Error::statement()` returns the SQL text of the statement that failed (`Option<&str>`) and `Error::binds()` the values sent with it (Rails `StatementInvalid#binds`; on SQLite `None` past 100 values or a text of 4 KiB). They are the values as they were, those of filtered columns too: neither `Display`, `Debug` nor the log shows them, so do not print them yourself. `loco_orm::sql::null::<T>()` is a typed `NULL` for a select list. A raw read that Rails would run through `exec_query` clears the query cache with `raw::select_all(..).dirties_cache()`; plain `raw::select_all` stays cached.

## 155. Protected environments

`DatabaseTasks::protected_environments(&["staging", "production"])` sets the environments a destructive task refuses
(default `["production"]`); `protected_environment_names()` reads them.

A database remembers which environment it belongs to. `ConnectOptions::environment("staging")` gives the name to
every `Migrator` of that `Db`, which stores it in `ar_internal_metadata`; `Migrator::environment(..)` gives it to one.
`EnvConfigs::connect(env)` opens a configured database with its name.

`drop_current`, `purge_current`, `truncate_current`, `drop_all` and `purge_all` do what they are told. The same names
with `_checked` first read the stored environment of the databases they are about to change, and change none unless
all pass. A database of the current environment does not pass when

- its stored environment is protected: `Error::ProtectedEnvironment`;
- its stored environment is another one: `Error::EnvironmentMismatch`;
- it has migrations and no stored environment: `Error::NoEnvironmentInSchema`. Run `Migrator::up` on it once.

One that does not exist, or has no migrations, passes. A database of another environment that the task takes along
(`test` beside `development`, every one for `_all`) is refused only when it is protected. Rails does not look at
those. `check_protected_databases` is the check of the current environment alone.

`create_current`, `drop_current` and `purge_current` act on the configuration they are given wherever its host is, as
in Rails; only the `_all` forms leave a remote host alone, with a warning. The host is read from the URL's
`host=` / `hostaddr=` too.

## 172. Refusing writes, `preventing_writes()`

Rails' `while_preventing_writes { .. }` is a thread-local switch. Here it is a value: wrap an
executor and a write through the wrapper is `Error::ReadOnly` before it reaches the database.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Subscriber>(&db).await?; run(&db).await }
# #[model(table_name = "qc_subscribers")]
# pub struct Subscriber { pub id: Id<Subscriber>, pub nick: String }
# async fn run(db: &Db) -> Result<()> {
let ro = db.preventing_writes();
assert!(ro.is_preventing_writes());
Subscriber::query().count().on(&ro).await?;                       // reads go through
let err = Subscriber::new().set(Subscriber::nick, "a").create().on(&ro).await;     // Err(Error::ReadOnly)
# Ok(()) }
```

A statement is a read when its first keyword (after whitespace, `(` and `--` / `/* */`
comments) is `SELECT`, `WITH`, `EXPLAIN`, `SHOW`, `PRAGMA`, a transaction word (`BEGIN`,
`COMMIT`, `ROLLBACK`, `SAVEPOINT`, `RELEASE`), a cursor word (`DECLARE`, `FETCH`, `MOVE`, `CLOSE`) or `SET`; anything else is refused.
`is_read_statement(sql)` is public. The guard composes with `no_touch()` and `suppress()`. It is a
value, so a task that holds `db` still writes; hand `&ro` to code that must not.

## 173. Connection URLs as values, `DatabaseUrl`

`DATABASE_URL` and `url:` keys are parsed into typed parts. The adapter is an enum, so an
unknown scheme is an `Error::Configuration` at parse time; nothing reads the environment.

```rust
# use loco_orm::Result;
# fn run() -> Result<()> {
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};

let u = DatabaseUrl::parse("postgres://app:p%40ss@db:5433/shop?sslmode=require")?;
assert_eq!(u.password.as_deref(), Some("p@ss"));           // percent-decoded
assert_eq!(u.param("sslmode"), Some("require"));

// The URL beats explicit keys part by part; what it leaves out keeps the explicit value.
let configs = DatabaseConfigs::new().env("production", DatabaseUrl::parse("postgres://prod/app")?);
let found = std::env::var("DATABASE_URL").ok();             // the caller reads it, once
let effective = configs.resolve("production", found.as_deref())?;
# let _ = effective;
# Ok(()) }
```

SQLite forms: `sqlite3:///abs` and `sqlite3:/abs` are absolute, `sqlite3:rel` is relative,
`sqlite3::memory:` is in memory. `user`, `password` and `dbname` query keys set those fields.

A `jdbc:` or `http(s)://` URL is not interpreted: it stays as given in `DatabaseUrl::verbatim` (Rails keeps it under `url`) and every other part is empty. Any other unknown scheme is an `Error::Configuration`.

A bracketed IPv6 host (`postgres://[::1]:5432/db`, with or without a port) is read as host `::1`, brackets dropped. A hyphenated scheme is read as a scheme, then refused as an unknown adapter named with underscores (`postgres-extended://` is the `postgres_extended` adapter). `sqlite3://localhost/foo.db` has host `localhost` and database `/foo.db`. `u.param_as::<u32>("pool")?` reads a query parameter as a typed value: `Ok(None)` when absent, an `Error::Configuration` naming the key when it does not parse.

A custom scheme can be an alias of a built-in adapter: `let adapters = Adapters::new().alias("postgres-extended", Dialect::Postgres);` then `DatabaseUrl::parse_with(url, &adapters)?` reads `postgres-extended://…` as PostgreSQL (`DatabaseUrl::parse` uses an empty registry).

An environment given as a URL (Rails `url:` sub-key) is `DatabaseConfigs::new().env_url("production", "postgres://prod/app")?`. Such an entry is already the whole answer: a `DATABASE_URL` passed to `resolve` is not laid over it, whereas over an `env(..)` entry it is. `configs.resolve_all("production", found.as_deref())?` returns every environment's settings with `DATABASE_URL` applied to the current one only, so another environment (including a `url:` one) is never trampled.

An environment with several databases takes one URL for each, as in Rails: `<NAME>_DATABASE_URL`, and `DATABASE_URL` for `primary` when `PRIMARY_DATABASE_URL` is not set. The settings beside the URL, such as `max_connections`, stay. You pass the lookup; nothing reads the environment, and an empty value counts as unset.

```rust
# use loco_orm::Result;
# fn run() -> Result<()> {
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};

let configs = DatabaseConfigs::new()
    .named("production", "primary", DatabaseUrl::parse("postgres://h/app?max_connections=20")?)
    .named("production", "animals", DatabaseUrl::parse("postgres://h/animals")?)
    .with_urls("production", |name| std::env::var(name).ok())?;
let animals = configs.find_db_config("animals", "production");
# let _ = animals;
# Ok(()) }
```

`named_url(env, name, url)` is an entry given as a URL: no variable is laid over it.

## 174. Pool keys as values, `PoolSettings`

A configuration's pool keys become a typed struct with Rails' defaults. `nil`, `false`, `0` and
`-1` keep their per-key meaning; an absent key takes its default.

```rust
# use loco_orm::{prelude::*, ConnectOptions};
# #[tokio::main] async fn main() -> Result<()> { run("sqlite::memory:").await }
# async fn run(url: &str) -> Result<()> {
use loco_orm::pool_settings::PoolSettings;

let pool = PoolSettings::from_pairs(&[("max_connections", Some("10")), ("keepalive", Some("false"))])?;
assert_eq!(pool.keepalive, None);                      // false or 0 disables it
let db = Db::connect_with(pool.apply(ConnectOptions::new(url))).await?;
# let _ = db;
# Ok(()) }
```

`max_connections` default 5 (`nil` / `-1` unlimited); `min_connections` 0; `max_age` forever, as is `0` or less;
`keepalive` 600 s; `checkout_timeout` 5 s; `reaping_frequency` 20 s, lowered to `keepalive`;
`idle_timeout` 300 s (`<= 0` is none). `pool` is the legacy name of `max_connections`; setting it to
a different value, or beside `min_connections`, is an `Error::Configuration`. `max_threads()` and
`max_queue()` (four per thread) are derived: without a `max_threads` key it is `max_connections`, but no more than 5. Each `reaping_frequency` the pool pings
the idle connections that have been silent longer than `keepalive` and closes the dead ones. These are the defaults of
`PoolSettings`; a bare `ConnectOptions` allows 10 connections, idle for 10 minutes and alive for 30.

## 183. Pool counters, flush, prepopulate and keepalive

`db.pool_status()` reports `size`, `idle`, `busy()` and `waiting`: the callers blocked in
`Db::acquire` or a transaction's `BEGIN` for a free connection (Rails `pool.stat`; an autocommit
statement queued behind a saturated pool is not counted). `db.flush_idle(keep).await` closes idle
connections down to `keep` open ones and `db.prepopulate().await?` opens connections up to
`min_connections`. `PoolSettings` maps `max_age`, `idle_timeout`, `checkout_timeout` and
`min_connections`; its `keepalive` pings the connections silent that long
([section 174](#174-pool-keys-as-values-poolsettings)). `ConnectOptions::keepalive_interval(Some(every))` starts a timer that
pings every idle connection each `every` and closes the dead ones, so a connection a firewall or
`pg_terminate_backend` dropped is replaced before a statement meets it. The task ends with the pool.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let url: &str = any();
let db = Db::connect_with(ConnectOptions::new(url)
    .keepalive_interval(Some(Duration::from_secs(20)))).await?;
let queued = db.pool_status().waiting;
db.flush_idle(1).await; // keep one
# Ok(()) }
```

## 187. A table with an optimizer hint, `from_raw`

`from_raw(text)` writes `text` after `FROM` as it is (Rails `Model.from("edges /*! USE INDEX (..) */")`). Use it for a
hint after the table name. The text is a literal of the program, never request data, and it must read the model's own
table, because conditions and columns still name that table. A `DELETE` or `UPDATE` has no `FROM` to hint, so it leaves
the text out and still applies the filter. `from_table` is the quoted-name form (`FROM "name" AS "table"`).

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g172_edges")]
# pub struct Edge { pub id: Id<Edge>, pub sink_id: i32 }
# async fn run(tx: &Transaction<'_>) -> Result<()> {
// SELECT COUNT(*) FROM g172_edges /*! USE INDEX (PRIMARY) */ WHERE g172_edges.sink_id < ?
let n = Edge::query()
    .from_raw("g172_edges /*! USE INDEX (PRIMARY) */")
    .filter(Edge::sink_id.lt(5))
    .count().on(tx)
    .await?;
# let _ = n;
# Ok(()) }
```

## 191. A deadlock victim retried, `TxOptions::retry`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "qc_stocks")]
# pub struct Stock { pub id: Id<Stock>, pub qty: i64 }
# async fn run(db: &Db) -> Result<()> {
# let from: Id<Stock> = any();
# let to: Id<Stock> = any();
let retry = Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(20));
db.transaction_with(TxOptions::new().retry(retry), async |tx| {
    Stock::filter(Stock::id.eq(from)).change().set(Stock::qty, Stock::qty - 1).update_all().on(tx).await?;
    Stock::filter(Stock::id.eq(to)).change().set(Stock::qty, Stock::qty + 1).update_all().on(tx).await?;
    Ok::<_, Error>(())
})
.await?;
# Ok(()) }
```

Rails writes `rescue ActiveRecord::Deadlocked; retry`. Two transfers that touch the same two rows in opposite order
deadlock on PostgreSQL: the server aborts one, the driver reports it as `Error::Deadlock` (`is_retryable()`), and
`TxOptions::retry` runs the whole closure again in a new transaction, so both transfers commit and the totals are
unchanged. The closure may run more than once; keep side effects outside it.

Nothing is retried unless you ask. Without `retry`, or when the last attempt fails too, the block returns
`Error::Deadlock` or `Error::SerializationFailure`, and a Loco handler that passes it on with `?` answers
HTTP 500, as Rails does for an unrescued `ActiveRecord::Deadlocked` or `ActiveRecord::SerializationFailure`.

SQLite takes one database-wide write
lock, so opposite-order writers queue and never deadlock: the SQLite run of the test is a dialect skip.
Test: `tests/suite_a/grp_qgen_sr/sr_deadlock.rs` (`guide_stock_transfer`).

## 192. Generated columns, `#[column(generated)]`

<!-- no_run: needs rows or schema the fence does not set up (a seeded table, a unique index or other models) -->
```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# fn migrate(t: &mut loco_orm::migrate::TableBuilder) {
// migration: price * qty is computed by the database
t.bigint("total").generated("price * qty");      // STORED, both dialects
t.bigint("tax").virtual_as("price * qty / 5");   // VIRTUAL, SQLite and PostgreSQL 18
# }

#[model(table_name = "lines")]
pub struct Line {
    pub id: i32,
    pub price: i64,
    pub qty: i64,
    #[column(generated)]
    pub total: i64,
}
# async fn run(db: &Db) -> Result<()> {
let line = Line::new().set(Line::id, 1).set(Line::price, 3).set(Line::qty, 4).create().on(db).await?;
assert_eq!(line.total, 12);
Line::filter(Line::id.eq(1)).change().set(Line::qty, 10).update_all().on(db).await?;
assert_eq!(Line::find(1).on(db).await?.total, 30);
# Ok(()) }
```

A generated column is read, never written. `#[column(generated)]` gives the field no setter on the create shape
or the changeset (so `Line::new().set(Line::total, ..)` does not compile), leaves it out of every INSERT and UPDATE, and
`new_from` does not copy it; the row a create returns carries the computed value (on SQLite only when the field is not an `Option`: a nullable one is `None` until the row is read again, as in Rails).
`generated` is a stored column on both databases; `virtual_as` is computed on read and needs SQLite or PostgreSQL 18,
so a migration that asks for it on an older PostgreSQL fails with `Error::Unsupported` instead of storing it silently.
Test: `tests/suite_a/grp_qgen_sr/sr_generated.rs` (`guide_generated`).

## 193. Collation inside a query, `sql::collate`

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Name>(&db).await?; run(&db).await }
# use loco_orm::sql;
# #[model(table_name = "qc_names")]
# pub struct Name { pub id: Id<Name>, pub word: String }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::migrate::Collation;

let words = Name::query()
    .order(sql::collate(Name::word, Collation::NoCase).asc())
    .all().on(db)
    .await?;
let one = Name::query()
    .filter(sql::collate(Name::word, Collation::NoCase).eq("a"))
    .count().on(db)
    .await?;
# Ok(()) }
```

`sql::collate(expr, collation)` is `expr COLLATE ..` for one statement, in a filter, an order or a group. The column
form is the migration's `.collation(Collation)`. `Binary` is `BINARY` on SQLite and `"C"` on PostgreSQL, `Named` is the
quoted collation name on both. PostgreSQL has no `NOCASE`, so `Collation::NoCase` there is `Error::Unsupported`
(compare `lower(col)` instead), the same answer the column form gives.
Test: `tests/suite_a/grp_qgen_sr/sr_generated.rs` (`guide_collate`).

## 195. SQLite connection options: directories, `database_exists`, shared cache

A file database whose parent directories are missing is still opened: they are created first
(`Error::Configuration` if that fails), as Rails does for `sqlite3_create_folder`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let opts = ConnectOptions::new("sqlite://tmp/data/app.sqlite3");
assert!(!opts.database_exists()?);          // true for sqlite::memory:, Unsupported on PostgreSQL
let db = Db::connect_with(opts.shared_cache(true)).await?;
assert!(db.shared_cache());
# Ok(()) }
```

Pragmas stay `.pragma("cache_size", "1000")`, `.journal_mode(..)`, `.synchronous(..)`; a file database starts
from Rails 8's defaults and each option overrides one. A name or value that is not a plain word is an
`Error::Configuration`. `shared_cache` and `database_exists` are `Error::Unsupported` on PostgreSQL.

## 196. Filtered binds in the SQL log

The SQL log line (`loco_orm::sql=debug`, `StatementEvent::log_line`) shows each bind under the column it
feeds, `[["id", 10]]`, or under `nil` when no column owns it, `[[nil, "abcd"]]`. A bind whose column the
process-wide default filter hides is shown as `[FILTERED]`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let _filters = loco_orm::filter::set_default([AttrFilter::name_contains("auth")]);
// select id from users where "auth_token" = ?   [["auth_token", "[FILTERED]"]]
# Ok(()) }
```

Only name-based entries (`name_contains`, `name_where`) apply; a log bind knows its column, not its model.

## 198. `Isolation::ReadUncommitted` on SQLite

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let url: &str = any();
# let tx: Db = any();
let db = Db::connect_with(ConnectOptions::new(url).shared_cache(true).max_connections(2)).await?;
db.transaction_with(TxOptions::new().isolation(Isolation::ReadUncommitted), async |tx| {
    // sees rows another connection has written but not committed
    Ok(())
}).await?;
# Ok(()) }
```

SQLite offers only this level, as Rails' `transaction_isolation_levels` does; it sets `PRAGMA read_uncommitted = 1`
for the transaction and resets it to 0 before the `COMMIT` or `ROLLBACK`, so the pooled connection is clean afterwards.
Without `shared_cache(true)` the call is `Error::TransactionIsolation` ("You need to enable the shared-cache mode .."), and any other level
is `Error::TransactionIsolation` too. `default_isolation` stays PostgreSQL only.

## 200. Connection and driver settings

`ConnectOptions` carries the pool and driver settings. The defaults suit most apps; these
are the ones worth knowing.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let mut s: loco_orm::migrate::Schema = any();
let db = Db::connect_with(
    ConnectOptions::new("sqlite://db/app.sqlite3")
        .synchronous(Synchronous::Full)       // durability of every commit, not just the WAL's
        .pragma("cache_size", "10000")        // any other pragma, run last on every connection
        .test_before_acquire(true)            // see below
        .statement_cache_capacity(200),
).await?;
// ... on shutdown:
db.close().await;                             // waits for borrowed connections, then closes the pool
# Ok(()) }
```

- **`test_before_acquire` (default `false`).** sqlx pings a pooled connection before every
  acquire, one extra round trip per query on a pool. loco-orm instead pings only a connection that sat
  idle for more than a second (Rails' `verify!`), so a busy pool pays nothing and a
  connection that died while the app was quiet is replaced before use. What remains: a
  connection that dies within that second of idleness, or mid-use, fails its statement with
  `Error::ConnectionLost` (`BeforeSend`, safe to retry, for a read or a server shutdown;
  `AutocommitWrite` for a write whose outcome is unknown). `idle_timeout` (10 minutes) and
  `max_lifetime` (30 minutes) bound how long a dead connection can sit in the pool. Set
  `test_before_acquire(true)` to ping on every acquire.
- **When the caller goes away.** A web server drops the handler when the visitor closes the page, and with
  it the query the handler was waiting for. On PostgreSQL the query is then cancelled on the server and its
  connection is closed; an open transaction is rolled back. Nobody waits for that, and the next request gets
  a clean connection. Until the server has stopped the query, its connection still counts towards
  `max_connections`. A write that was running may or may not have been applied: put writes that belong
  together in a transaction, and give work that must finish to a background job. On SQLite the statement
  is interrupted when the database is a file; in an in-memory database it runs to its end.
- **When no connection can be opened** the error is `Error::ConnectionNotEstablished`, with the server, the
  database and the reason:
  `could not connect to database "shop" at db.internal:5432: Connection refused (os error 111). Check that the
  server is running and that the host and port in the database URL are right.` `Error::PoolTimeout` means only
  that every connection was in use for the whole `acquire_timeout`. A server that refuses, or whose
  host is not found, fails the statement at once. One that is starting up, has no connection left or cuts the
  login is tried again within `acquire_timeout`. `Db::connect` also waits for a server that is not there yet
  (`acquire_timeout`, at least 5 s), so an app can start before its database.
- **SQLite file databases** follow Rails 8: `journal_mode = WAL`, `synchronous = NORMAL`
  (with WAL a power loss can lose the last commits but never corrupts the file; a crash of the
  process loses nothing), `busy_timeout = lock_timeout` (5 s), `mmap_size`, `journal_size_limit`
  and `cache_size`. WAL leaves `-wal` and `-shm` files beside the database. In-memory databases
  keep SQLite's own defaults. **WAL is unsafe on a network filesystem** (it needs shared
  memory between processes on one host); and the `-wal` and `-shm` files are part of the
  database: copy or move them with the `.sqlite3` file, or run `PRAGMA wal_checkpoint(TRUNCATE)`
  first.
- **`statement_cache_capacity` (default 100)** is per connection. Every statement is prepared
  once and reused; a query shape that varies (an `IN` list of changing length) takes a slot per
  shape, so raise it if the app has more distinct statements than that.
- **`row_buffer_size`** (SQLite, default 50) is how many rows a connection's worker thread may
  run ahead of the caller. A larger buffer holds more rows in memory for each query.
- **`copy_threshold`** (PostgreSQL, default 5000 rows). `insert_all(..).run().on(tx)` of that many
  rows, with no `RETURNING` and no `on_conflict_ignore`, is sent with `COPY FROM STDIN`, with
  the same stored rows, row count and constraint errors. `COPY` is refused
  by tables with row-level security and does not run `INSERT` rules; pass `None` for such tables.
  It is used only when every value's type matches its column's (an `f64` into a `numeric` or
  `integer` column, a `json` value, anything the server would cast, falls back to `INSERT`),
  and it runs to its end even if the calling future is dropped, so the connection is never
  left half way through a `COPY`.
- **Options of the other dialect** (`journal_mode`, `synchronous`, `pragma`, `row_buffer_size`
  on PostgreSQL; `copy_threshold` on SQLite) are `Error::Unsupported` at connect time.

## 202. Structure dump, load and purge

`structure::dump(url, path, &StructureDump::default())` writes the schema as SQL (`db:structure:dump`),
`structure::load(url, path)` replays it, and `structure::purge(url)` drops and recreates the database.
`StructureDump` takes `ignore_tables` (`IgnoreTable::Named` / `IgnoreTable::Prefix`), `schemas` and
`extra_flags`. PostgreSQL shells out to `pg_dump -s -x -O` / `psql --set ON_ERROR_STOP=1`; the dump has
the header comments and `\restrict` lines stripped (`clean_pg_dump`). SQLite reads `sqlite_master`.
`db.charset()` and `db.collation()` report the database's encoding and collation. The URL is always an
argument: nothing reads `DATABASE_URL` from the environment.

Rails' `schema_search_path` / `dump_schemas` strings are `StructureDump::default().schemas_from("foo,bar")`
(`"all"` or an empty string dumps every schema, which is also what an empty `schemas` does), and the
per-driver `structure_dump_flags` hash is `.flags_by_driver(url, [("postgresql", flags), ("mysql2", other)])`:
only the entry for the URL's driver is used (`StructureLoad` has the same method).
`Db::create_database_options(url, &CreateOptions { encoding, collation, ctype, locale_provider, locale, template, owner })`
is `create_database` with typed options; a collation, ctype or locale makes the template `template0`
unless you set one.

## 203. SQLite connection config

A file database gets its missing parent directories on connect (`sqlite3_create_folder_test`).
`ConnectOptions::journal_mode`, `synchronous` and `pragma(name, value)` override the Rails 8 defaults
(WAL, `synchronous=NORMAL`, `mmap_size`, `journal_size_limit`, `cache_size`); a pragma that is not
plain words is `Error::Configuration`. `ConnectOptions::read_only(true)` opens the file read only (no
create, no WAL switch), so any write fails inside SQLite; PostgreSQL gets `Error::Unsupported`, use
`preventing_writes()` there. `Db::database_exists(url)` answers without creating anything.

## 204. Truncate a timestamp

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Event>(&db).await?; run(&db).await }
# #[model(table_name = "hour_events")]
# pub struct Event { pub id: Id<Event>, pub occurred_at: Timestamp }
# async fn run(db: &Db) -> Result<()> {
// Event.group("date_trunc('hour', occurred_at)").count   # per-hour buckets
use loco_orm::sql::{count, date_trunc, TruncUnit};

let buckets: Vec<(Timestamp, i64)> = Event::query()
    .group(date_trunc(TruncUnit::Hour, Event::occurred_at))
    .select((date_trunc(TruncUnit::Hour, Event::occurred_at), count()))
    .order(date_trunc(TruncUnit::Hour, Event::occurred_at))
    .all().on(db)
    .await?;
# Ok(()) }
```

`date_trunc(unit, expr)` cuts a timestamp to the start of its `Hour`, `Day`, `Month` or `Year` and reads back as a
`Timestamp`. It renders `date_trunc('hour', x)` on PostgreSQL and `strftime('%Y-%m-%d %H:00:00', x)` on SQLite. The
cut is made on the stored (UTC) value, so a local-time bucket needs the bounds computed in the application. NULL in,
NULL out. (`extract` reads one part as an integer on both dialects; see "Portable date parts, SQLite extract".)

## 213. Database tasks, create and drop

`Db::create_database(url, options)` / `Db::drop_database(url)` answer `true` when they acted and
`false` when the database was already there / already gone. On Postgres `options` is the
`CREATE DATABASE .. WITH` clause, e.g. `ENCODING='UTF8' TEMPLATE=template0 LC_COLLATE='C' LC_CTYPE='C'`
(default `ENCODING='UTF8'`); read the result back with `db.charset()` and `db.collation()`. With
`Db::database_exists(url)` this is the `db:create`/`db:drop`/`db:exists` set; the URL is always an argument.
On SQLite `create_database` creates the file (and its directory) and ignores the options.

## 214. Generated columns, stored and virtual

`t.integer("total").generated("qty * price")` is a stored generated column; `t.string("lower_name").virtual_as("LOWER(name)")` is a virtual one (Rails `t.virtual .., as: .., stored: false`), computed when read. Both work in `create_table` and `change_table`. SQLite has both; PostgreSQL has stored columns, and virtual ones from PostgreSQL 18.

`db.schema().table(..)` reports each generated column's expression (read back from the table's SQL on SQLite, where the pragma gives none) and whether it is virtual (`DbColumn::generated_virtual`), and `dump_schema` writes it back as `.generated(..)` or `.virtual_as(..)`.

Mark the model field `#[column(generated)]`: it is read, but the create shape, the changeset and `new_from` have no way to write it, and it never counts as a required column. A raw write to it is refused by the database.

```rust
# fn main() {}
# use loco_orm::prelude::*;
#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub qty: i32,
    #[column(generated)]
    pub total: Option<i32>, // qty * price, filled by the database
}
```

## 216. `strict_strings`: SQLite without double-quoted string literals

```rust
# use loco_orm::{prelude::*, raw, ConnectOptions};
# #[tokio::main] async fn main() -> Result<()> {
let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").strict_strings(true)).await?;
// no such column, not the string 'nosuchcolumn'
assert!(raw::select_all(r#"SELECT "nosuchcolumn""#).run().on(&db).await.is_err());
# Ok(()) }
```

Rails' `strict: true` for SQLite. It turns off `SQLITE_DBCONFIG_DQS_DML` and `_DDL` on every pooled connection as it
is opened, so a misspelt double-quoted identifier is an error instead of a silent string. Quoted identifiers that name a
real column and single-quoted literals are untouched. The default is off, as in Rails. On PostgreSQL the option is a
documented no-op. The call into SQLite is in the `loco-orm-sqlite-ffi` crate, which holds the `unsafe` code of the ORM; `loco-orm`
itself keeps `forbid(unsafe_code)`.
SQLite has no row locks or serializable conflicts; a busy database is `LockTimeout`.

## 237. Portable date parts, SQLite extract

`extract(DatePart::Month, Loan::due_on)` runs on both dialects. PostgreSQL gets `EXTRACT(MONTH FROM x)`. SQLite has no
`EXTRACT`, so it gets `CAST(strftime('%m', x) AS INTEGER)`; `Year`, `Day`, `Hour`, `Minute`, `Second`, `DayOfWeek`
(`%w`, Sunday 0, as PostgreSQL's `dow`), `DayOfYear` (`%j`) and `Epoch` (`%s`) map the same way. The calendar date is not a
field: it is `date(x)`, on both dialects (`DatePart::Date`, Arel's `extract("date")`, is deprecated, because PostgreSQL refuses it).
The value stays `Option<i64>` (NULL in, NULL out). `tests/suite_e/grp_correlated_d176/cw_extract.rs` runs the same
values on both dialects.

`Model::find(key).on(db)` answers `NotFound` as an error; when absence is expected, `Model::find_by(cond, db)` answers an `Option`.

## 303. Data steps in migrations: `run` and `run_with_down`

Rails does a data migration with `execute` or `reversible { |dir| dir.up { Model.update_all(..) } }`.
`Schema::run` is the typed form: a Rust closure that gets the migration's own `Connection`, so models,
`raw` and the query builder all work, and it runs **inside the migration's transaction** (on a
non-transactional migration it counts as one operation of the dirty-state progress, [migrations, section 6.2](migrations.md#62-non-transactional-migrations)). If it
fails, the whole migration rolls back, schema changes included.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Post>(&db).await?; run(&db).await }
# use loco_orm::migrate::{Change, Schema};
# pub struct Backfill;
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String, pub slug: Option<String> }
# impl Post {
#     pub async fn set_slug_from_title<E: Executor>(&self, db: &E) -> Result<()> { Ok(()) }
# }
# async fn run(db: &Db) -> Result<()> {
impl Change for Backfill {
    fn change(&self, s: &mut Schema) {
        s.add_column("posts", "slug", |c| { c.string().null(); });
        s.run_with_down(
            |db| Box::pin(async move {
                for p in Post::all().on(db).await? { p.set_slug_from_title(db).await?; }
                Ok(())
            }),
            |db| Box::pin(async move { raw::execute("UPDATE posts SET slug = NULL").run().on(db).await?; Ok(()) }),
        );
    }
}
# Ok(()) }
```

`run(up)` has no down: going down (or `revert_migration`) fails with `Error::Irreversible` **before any
statement runs**, as `execute` does; wrap it in `up_only(|s| s.run(..))` for a backfill that needs no undo.
`run_with_down(up, down)` is reversible and swaps when reverted. Closures return a boxed `Send` future
(`Box::pin(async move { .. })`) because the migration is stored type-erased; `plan()` prints
`-- run <closure type>` where a step runs. A data step is opaque to the schema catalog: do DDL with
`execute`/the schema methods, not inside `run`.

## 304. Database tasks: typed `CREATE DATABASE`, task messages, SQLite root, forced purge

Rails' `sqlite_rake_test`, `postgresql_rake_test`, `postgresql/active_schema_test` and the two
`database_exists?` tests have no Rails recording, so their behaviour is
tested in `tests/suite_l/st_db_task_rows.rs` (SQLite always, PostgreSQL with `ORM_PG_URL`).

- **`CreateDatabase`** is the typed form of `create_database(name, encoding:, collation:, ctype:, locale_provider:,
  locale:, owner:, template:, tablespace:, connection_limit:)`. The encoding defaults to `utf8`; `.sql(name)` is the
  statement Rails would run, `Db::create_database_with(url, &options)` runs it (SQLite ignores the options).
  `Db::create_database(url, Option<&str>)` still takes a raw clause.
- **`DatabaseTasks::create_reported` / `drop_reported`** are the tasks as Rails prints them. They return a
  `TaskMessage`: `Created database 'x'` and `Dropped database 'x'` (stdout), `Database 'x' already exists`
  (`is_error()`, stderr; the existing database is left alone). An unreachable server or an unwritable path is
  `Couldn't create 'x' database. Please check your configuration.`
- **`DbConfig::root(dir)`** is Rails' `root` argument: a relative SQLite file is under it, an absolute one is used as
  written (`DbConfig::sqlite_path()`). `create`, `drop`, `purge` and the reported forms all use it; `drop` removes the
  `-shm` and `-wal` files with the file.
- **Purge clears active connections.** `structure::purge` and `DatabaseTasks::purge` end the other sessions on a
  PostgreSQL database (`DROP DATABASE .. WITH (FORCE)`) before they drop it, so a pool the app still holds cannot block
  the purge. `Db::drop_database` stays strict.

```rust,no_run
# // no_run: connects to postgres://localhost/app_test and creates db/test.sqlite3
# use loco_orm::{prelude::*, CreateDatabase, migrate::*};
# async fn run(app_root: &std::path::Path) -> Result<()> {
let url = "postgres://localhost/app_test";
Db::create_database_with(url, &CreateDatabase::new().template("template0").collation("C").ctype("C")).await?;
let config = DbConfig::primary("sqlite://db/test.sqlite3").root(app_root);
println!("{}", DatabaseTasks::create_reported(&config).await?); // Created database 'db/test.sqlite3'
# Ok(()) }
```

## 305. Schema-qualified models with quoted parts

`#[model(table_name = "schema.t")]` has always rendered `"schema"."t"`. A part you quote yourself now stays whole in every
query too, as Rails' `extract_schema_qualified_name` keeps it: `table_name = "app.\"Ünï.table\""` is `"app"."Ünï.table"`
(a dot or a capital inside the quotes is part of the name). The migration side already did this. Qualified
`has_and_belongs_to_many(.., join_table = "app.devs_projects")` joins work through the same path. `tests/suite_d/grp_st_w4/st_pg_schema_rows.rs` (PostgreSQL)
covers the model side and the `m2_features` tests cover the migration side.

## 308. Roles and shards

Rails' `connects_to` + `connected_to(role:, shard:)` as values. A `Registry` maps a `Base` (the family of models
that share a `connects_to`) and a `ShardKey` to a `Db`; the `Db` already owns the writing pool and, with
`replica_url`, the reading pool, so there is no extra pool layer. A `Scope` is an immutable stack of swaps; each
call returns a new scope, so nesting is just building on an outer value and nothing needs restoring.

```rust
# use loco_orm::{prelude::*, guide::bookstore::worlds::User};
# use loco_orm::{Base, Registry, Role, Scope, ShardKey};
# async fn run(primary_db: Db, primary_one_db: Db, secondary_db: Db) -> Result<()> {
const PRIMARY: Base = Base("primary");
const SECONDARY: Base = Base("secondary");
let registry = Registry::new()
    .connect(PRIMARY, ShardKey::DEFAULT, primary_db)
    .connect(PRIMARY, ShardKey("one"), primary_one_db)
    .connect(SECONDARY, ShardKey::DEFAULT, secondary_db);

let scope = Scope::new().role(Role::Writing);                     // everything
let scope = scope.on(&[PRIMARY]).connected_to(Role::Reading, ShardKey("one")); // one base
let users = registry.route(PRIMARY, &scope)?;     // Routed: reads the shard-one replica
User::query().all().on(&users).await?;                 // fine
let _ = User::new().set(User::name, "x").create().on(&users).await; // Err(Error::ReadOnly): reading implies preventing_writes
let audit = registry.route(SECONDARY, &scope)?;   // still writing on its default shard
# let _ = audit;
# Ok(()) }
```

`on(&[A, B])` is `connected_to_many`; it does not take `Base::ROOT`, as in Rails: `route` then answers
`Error::Configuration`, and `scope.connected_to(role, shard)`, without `on`, switches every base. `role_preventing(role, bool)` is `connected_to(prevent_writes:)`;
`prohibit_shard_swapping()` makes a later shard swap on those bases `Error::Configuration("cannot swap ..")`.
Per-model swapping is choosing which `Routed` you pass to a call. `tests/suite_d/grp_st_w4/st_roles.rs` runs the
`connection_swapping_nested_test` scenarios on SQLite and PostgreSQL.

**Renamed roles.** `Registry::with_default_roles(writing, reading)` names the two roles, and `connect_named` gives a
database to a role by name. A role that has a database of its own on some base is looked up by name everywhere: on a
base or shard where nothing is connected to it, `route` answers `Error::ConnectionNotDefined` and does not read from
the writing database. A renamed reading role that nothing is connected to by name stays the replica of each `Db`.

**Closing a connection.** `Connection::disconnect()` closes the connection on SQLite too, and what was private to it
(a `TEMP` table, an attached file, an open transaction) is gone. The next statement opens it again; when that fails
the statement fails, and the one after it tries again.

## 309. Structure dump: schema selection and per-driver flags

`structure::dump` / `load_with` take typed options instead of Rails' `ENV` and hashes. Rails' `schema_search_path`
and `dump_schemas` are `search_path` and `all_schemas`; the hash form of `structure_dump_flags` is `driver_flags`,
keyed by `Dialect`, where only the entry for the database in use is passed on and another driver's is ignored.

```rust,no_run
# // no_run: runs pg_dump against `url` and writes `path`
# use loco_orm::{prelude::*, structure::{self, StructureDump}};
# use loco_orm::error::Dialect;
# async fn run(url: &str, path: &std::path::Path) -> Result<()> {
let options = StructureDump {
    search_path: vec!["public".into(), "audit".into()], // pg_dump -n public -n audit
    driver_flags: vec![
        (Dialect::Postgres, vec!["--no-comments".into()]),
        (Dialect::Sqlite, vec![]),                         // ignored on PostgreSQL
    ],
    ..StructureDump::default()
};
structure::dump(&url, &path, &options).await?;
// `schemas: vec![..]` wins over `search_path`; `all_schemas: true` ignores both.
# Ok(()) }
```

`tests/suite_d/grp_st_w4/st_structure_flags.rs` runs the `postgresql_rake_test` flag rows on both dialects; SQLite ignores every
PostgreSQL-only option.

## 370. Typed `CREATE DATABASE` options

`Db::create_database(url, options)` takes the raw clause. `Db::create_database_with(url, &CreateDatabase)` takes
Rails' `create_database(name, options)` keys as a builder: `owner`, `template`, `encoding` (default `utf8`),
`locale_provider(LocaleProvider::{Libc, Icu, Builtin})`, `locale`, `collation` (`LC_COLLATE`), `ctype`
(`LC_CTYPE`), `tablespace` and `connection_limit`. It answers `true` when it created the database and `false`
when it was there. `CreateDatabase::sql(name)` shows the statement. SQLite ignores the options. An ICU `LOCALE`
needs PostgreSQL 17; on 16 use `locale_provider(Libc)`.

```rust
use loco_orm::{CreateDatabase, LocaleProvider};

let opts = CreateDatabase::new().template("template0").collation("C").ctype("C");
assert_eq!(
    opts.sql("app"),
    r#"CREATE DATABASE "app" ENCODING = 'utf8' TEMPLATE = "template0" LC_COLLATE = 'C' LC_CTYPE = 'C'"#
);
let _ = LocaleProvider::Icu;

```

## 439. `allow_retry` on statement events

`StatementEvent::allow_retry()` is Rails' `payload[:allow_retry]`: `true` for reads (including the
`SCHEMA` lookups), `false` for writes and transaction control.

```rust
# use loco_orm::prelude::*;
# fn run(db: &Db) {
db.on_statement(|e| println!("{} retry={}", e.sql(), e.allow_retry()));
# }
```

## 451. Connection URL corners

`DatabaseUrl::parse` reads an IPv6 host in brackets (`postgres://[::1]:5454/foo` gives host `::1`, port
5454), accepts a hyphenated scheme (an unknown one such as `ibm-db://` is a configuration error naming
`ibm_db`), and `DatabaseConfigs::resolve("test", Some("foo"))` over an existing entry treats a URL with no
scheme as the database name; with no entry it is an invalid URL.

## 452. Structure dump and load

`structure::dump` and `structure::load_with` already cover the Rails structure rake rows: `StructureDump`
takes `ignore_tables` (named or prefix), `schemas` (empty is all), `extra_flags` and `env` (`PGSSLMODE` and
the other SSL variables); `StructureLoad` takes `extra_flags` and `env`. A failing `pg_dump`
reports the command line it ran (`failed to execute:` ..), as Rails does, a failing `psql` reports `failed to load the structure`
with the tool's stderr, and paths with spaces work. As in Rails, the connection goes to the tool in its environment
(`PGHOST`, `PGPORT`, `PGUSER`, `PGPASSWORD`, and `PGSSLMODE`, `PGSSLCERT`, `PGSSLKEY`, `PGSSLROOTCERT` from the
`ssl..` keys of the URL), and only the name of the database is an argument: every user of a machine can read the
arguments of a process.

## 480. Nested `while_preventing_writes(false)`

Inside a `preventing_writes()` guard, Rails lets a nested `while_preventing_writes(false)` write again.
Here the guard hands back the executor it wraps:

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn guide_prevent_nested(db: &Db) -> Result<()> {
let guard = db.preventing_writes();
let _ = Note::new().set(Note::title, "a").set(Note::archived, false).set(Note::score, 1).set(Note::body, "a").create().on(&guard).await; // Err(Error::ReadOnly)
Note::new().set(Note::title, "b").set(Note::archived, false).set(Note::score, 1).set(Note::body, "b").create().on(guard.allowing_writes()).await?; // lands
# Ok(())
# }
```

```rust
# use loco_orm::{prelude::*, guide::bookstore::worlds::Note};
# async fn run(db: &Db) -> Result<()> {
let guard = db.preventing_writes();
let _ = Note::new().set(Note::body, "a").create().on(&guard).await;                  // Err(Error::ReadOnly)
Note::new().set(Note::body, "b").create().on(guard.allowing_writes()).await?; // lands
# Ok(()) }
```

`allowing_writes()` returns `&E`, the executor under the guard, so the guard itself still refuses
everything sent through it. Test: `loco-orm/tests/suite_a/grp_qgen_sr/sr_prevent_writes_nested.rs` (SQLite, Postgres).

## 481. Pool preconnect and max_age jitter

`preconnect` opens `min_connections` while connecting, so the first requests find ready connections
(Rails `preconnect: true`). `max_age_jitter` shortens `max_lifetime` by a random share, so pools
started together do not retire all their connections at once.

```rust
# use loco_orm::{prelude::*, ConnectOptions, pool_settings::PoolSettings};
# async fn run(url: &str) -> Result<()> {
let settings = PoolSettings::from_pairs(&[
    ("min_connections", Some("3")),
    ("preconnect", Some("true")),
])?;
let db = Db::connect_with(
    settings.apply(ConnectOptions::new(url)).max_age_jitter(0.1),
).await?;
assert!(db.pool_status().size >= 3);
# Ok(())
# }
```

Each connection draws its own share. The default is up to 0.2 (Rails `pool_jitter`). Test: `loco-orm/tests/suite_l/sr_pool_preconnect.rs`.

## 482. connected_to(role)

Rails `connected_to(role: :reading)` as a value: `db.connected_to(Role::Reading)` is an executor
that reads from the replica pool (the primary when none is configured) and refuses writes.
`Role::Writing` is the primary. Neither is `Primary`, so typed writes go through the plain `Db`.

<!-- no_run: needs rows or schema the fence does not set up (a seeded table, a unique index or other models) -->
```rust
# use loco_orm::{prelude::*, Role, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
let reading = db.connected_to(Role::Reading);
let n = Post::query().count().on(&reading).await?; // answered by the replica
# let _ = n;
# Ok(())
# }
```

Test: `loco-orm/tests/suite_a/grp_qgen_sr/sr_connected_to.rs`.

## 483. Per-role pool sizes

The replica pool can be sized separately from the primary:

```rust
# use loco_orm::{prelude::*, ConnectOptions};
# async fn run(primary: &str, replica: &str) -> Result<()> {
let db = Db::connect_with(
    ConnectOptions::new(primary).max_connections(10)
        .replica_url(replica).replica_max_connections(4),
).await?;
let stat = db.replica_pool_status(); // Some(PoolStatus { size, idle, .. })
# let _ = stat;
# Ok(())
# }
```

Test: `loco-orm/tests/suite_l/sr_role_pool_size.rs`.

## 490. Locale switching for validation and error messages

Rails reads the locale from `I18n.locale` and swaps it with `I18n.with_locale(:es) { .. }`. Here a
`Locales` holds one `Messages` catalogue per tag, and the locale is either an argument (per call) or a
task-scoped value (per scope). Nothing is process-global.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::error::{ErrorKind, ValidationErrors};
# use loco_orm::messages::Messages;
# async fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
# let errors = ValidationErrors::default();
use loco_orm::locale::{with_locale, Locales};

let locales = Locales::new()
    .locale("en", Messages::new())
    .locale("es", Messages::new().default_message(&ErrorKind::Taken, "ya está en uso"))
    .locale("es-MX", Messages::new().default_message(&ErrorKind::Taken, "ya existe"))
    .fallback("es-MX", "es")        // I18n::Backend::Fallbacks: es-MX asks es for what it lacks
    .default_locale("en");

// Per call: the tag is an argument.
let es = locales.translate_in::<Post>("es", &errors)?;

// Per scope: `with_locale` holds across `.await` and is the task's own (a spawned task sees the default).
let text = with_locale("es", async { locales.translate::<Post>(&errors) }).await?;
# let _ = (es, text);
# Ok(())
# }
```

* `Locales::in_locale(tag)` is the catalogue with its parent chain attached; use it for
  `generate_message`, `full_messages_in` and the rest of `Messages`.
* `Locales::current()` is the innermost `with_locale` tag, else the default. `with_locale_sync` is the
  same for code that does not `.await`; nesting shadows and restores.
* An unregistered tag is `UnknownLocale` (Rails `I18n::InvalidLocale`), never a silent fallback to the
  default. A fallback cycle ends where it closes.

`be_locale` (`tests/suite_i/grp_aw_correlate/be_locale.rs`) runs it against validation errors that come from a real `create` on
SQLite and PostgreSQL.

## 500. Adapter odds and ends

- `t.text("body").limit(n)` and `t.binary("blob").limit(n)` are accepted. PostgreSQL columns are
  limitless up to 1 GB - 1 byte; a larger limit is an error (Rails' `ArgumentError`). SQLite ignores it.
- `raw::quoting::table_alias_for(name, length)` and `table_alias_length(dialect)` (63 on PostgreSQL,
  64 on SQLite) expose Rails' alias cutting: `posts_comments` at 10 is `posts_comm`, `dbo.posts` is `dbo_posts`.
- Assigning `NaN` (or an infinity) over the value just read is not a change: `has_changes_to_save()` stays false.
  The integer-first order, `on_hand * unit_cost`, is [querying, section 412](querying.md#412-the-three-limits-closed-integer--decimal-eqne-across-widths-decimal-against-f64).
- **Ordering comparisons.** `gt`, `ge`, `lt` and `le` between integer columns or expressions of different widths
  (`sum(..)` is an `i64`, a counter column an `i32`), in either direction. `eq` and `ne` across widths are [querying, section 412](querying.md#412-the-three-limits-closed-integer--decimal-eqne-across-widths-decimal-against-f64).

The promotion is lossless and one-way. An integer *expression* is also accepted where a decimal or `f64` one is (a
stored `set(unit_cost, expr)`), and never the reverse: a decimal or `f64` is never assigned to an integer column. Everything else keeps its
strictness: a `String` against an integer still does not compile.
`tests/suite_e/grp_correlated_d176/d1156_promotion.rs` runs the arithmetic and both comparison directions on SQLite and PostgreSQL and pins the SQL.

## 511. Truncating tables

```rust
# use loco_orm::migrate::DatabaseTasks;
# use loco_orm::{prelude::*, guide::bookstore::*};
# async fn run(db: &Db) -> Result<()> {
DatabaseTasks::truncate_model::<Book>(db).await?;                // one model's table
DatabaseTasks::truncate_tables(db, &["books", "reviews"]).await?; // several at once
# Ok(()) }
```

PostgreSQL truncates in one statement with `RESTART IDENTITY CASCADE`; SQLite deletes the rows and clears the
`AUTOINCREMENT` counters. A table with a text primary key just empties.

## 516. SQLite connection settings

`ConnectOptions` carries the SQLite settings Rails' `database.yml` has: `shared_cache`, `read_only`,
`journal_mode`, `synchronous`, `pragma`, `lock_timeout` (SQLite `busy_timeout`) and `strict_strings`
(see "Connection and driver settings", section 200). The pool always uses UTF-8. `Isolation::ReadUncommitted` runs only on a
shared-cache pool. On PostgreSQL `shared_cache`, `read_only`, `journal_mode`, `synchronous` and `pragma` are
`Error::Unsupported`, `strict_strings` does nothing, and `lock_timeout` is the server's setting of that name.

## 519. Reflection round trip

A schema dump is a program: load it into an empty database and dumping again gives the same dump. `tests/suite_h/rf_reflect_roundtrip.rs`
builds `rf_all_types`, one column of every type a dialect has, reads it with `db.dump_schema(&DumpOptions::new().only(&["rf_all_types"]))`,
checks `dump.render()` is the committed `tests/rf_reflect_roundtrip/schema_<dialect>.rs`, then runs that file's `schema` as a
migration on a second database and compares the two `SchemaDump`s and their text. `xml`, `tsvector`, `oid` and `citext` columns now
dump as `t.xml(..)`, `t.tsvector(..)`, `t.oid(..)` and `t.citext(..)` instead of a raw `ALTER TABLE`. `BLESS_RF_DUMP=1` rewrites the
committed files.

## 528. Query-log tags on COMMIT and ROLLBACK

A transaction's `COMMIT` and `ROLLBACK` carry the query-log comment like every other statement of it (`COMMIT /*application:blog*/`), as Rails writes it. The driver sends `BEGIN`, `COMMIT` and `ROLLBACK` itself (no sqlx `Transaction`), and a transaction dropped before it ended rolls back on a task of its own. `loco-orm-corpus/apps/querylogs` QL16 matches ActiveRecord on SQLite and PostgreSQL.

## 532. Roles: `Routed::transaction` and `DatabaseSelector`

`Registry::route(base, &scope)` answers a `Routed` executor. `routed.transaction(async |tx| { .. })` is
Rails `connected_to(role: :reading) { Model.transaction { .. } }`: it opens the transaction on the role's pool
(the replica pool for a reading role) and hands the block an executor that refuses writes when the role is
reading or the scope prevents them: a write is `Error::ReadOnly` and the block rolls back.
`Db::connected_to(role)` (`RoleDb`) and `Routed` share one refusal rule; `RoleDb` is not `Primary`, so it
turns a typed write into a compile error, `Routed` into a run-time `ReadOnly`.

`DatabaseSelector::new(delay)` is Rails' `ActiveRecord::Middleware::DatabaseSelector` session as a value you
keep (Rails keeps it in a cookie): `after_write(now)` after a write request, then `scope(now, read_request)`
is the `Scope` to route with: a read within `delay` of the last write goes to the primary, any other read to
the replica, a write request to the primary. `DatabaseSelector::is_reading_method("GET")` says which verbs read. In a Loco app `loco_rs::db::SelectDatabase` does this for each request
([connect a second database](https://loco.rs/docs/how-to/multi-database)). `routed.scope(fut)` runs `fut` with the
routed executor as the one a statement uses when it names none.

## 601. A migration under a running app

PostgreSQL refuses a prepared statement whose table has changed since ("cached plan must not change result type").
Outside a transaction the statement is prepared and sent again, and nothing is seen of it. Inside one the
transaction is over: the error is `Error::PreparedStatementCacheExpired` (Rails has the same class), the statements are
forgotten, and `is_retryable()` is true, so `transaction_with` a `Retry` runs the block again.

## 536. `default_timezone`: local wall time

Rails' `ActiveRecord.default_timezone = :local` stores and reads `timestamp` values as local wall time instead of UTC. Rails keeps
the setting in a process global; here it is an option of one connection, `Utc` unless asked:

```rust
# use loco_orm::{prelude::*, ConnectOptions, DefaultTimezone};
# #[tokio::main] async fn main() -> Result<()> { run("sqlite::memory:").await }
# async fn run(url: &str) -> Result<()> {
let db = Db::connect_with(
    ConnectOptions::new(url).default_timezone(DefaultTimezone::Local),
).await?;
assert_eq!(db.default_timezone(), DefaultTimezone::Local); // a transaction taken from `db` inherits it
# Ok(()) }
```

`Timestamp` stays a UTC instant in Rust on both settings: only the stored spelling changes. The process zone is the one `TZ` (or
`/etc/localtime`) names.

| path | under `Local` |
|---|---|
| SQLite write | a `Timestamp` is written as `YYYY-MM-DD HH:MM:SS.ffffff` in the process zone (a winter instant in New York is `07:00` for `12:00Z`) |
| SQLite read | a text with no offset is wall time in the process zone, read as Ruby's `Time.local` does: a time that happens twice (clocks back) is the later one, a time that does not exist (clocks forward) is read with the offset before the change; a text with an offset (`Z`, `-05:00`) keeps its meaning |
| a literal written into the SQL (`prepared_statements(false)`, `to_sql_inline`'s value form) | local wall time |
| PostgreSQL | the session `TimeZone` is the process zone instead of `UTC`; a `timestamptz` carries its own offset, so every instant is the same on both settings |
| `Date`, `time`, `timestamptz`, arrays and ranges of `timestamptz`, `COPY` | unchanged: Rails does not zone-convert them, and an instant has one spelling |

Differences from Rails: the setting is per connection (no ambient state); on PostgreSQL Rails keeps the *server's* zone as the
session zone and Loco sets the *process* zone, so a wall-time literal means the same instant in the database and in the process.

`loco-orm/tests/suite_j/xf_default_timezone.rs` runs each row on SQLite and PostgreSQL with `TZ=America/New_York`, summer and winter
instants and both daylight-saving edges.

## 523. A ledger of text versions

`SchemaMigration` is Rails' `ActiveRecord::SchemaMigration`: the `schema_migrations` table as
`version varchar NOT NULL PRIMARY KEY`. It is a value; every call takes the executor, so a caller can create the
table and write a version inside its own transaction and have both roll back with it. The `Migrator` keeps its own
numeric ledger; use this one for tools that read or write versions as text.

```rust
# use loco_orm::prelude::*;
# async fn run(db: Db) -> Result<()> {
use loco_orm::migrate::SchemaMigration;

let ledger = SchemaMigration::new();
let tx = db.begin().await?;
ledger.create_table(&tx).await?;
assert_eq!(ledger.create_version(&tx, "foo").await?, "foo");
tx.rollback().await?;                        // the table goes with it
assert!(!ledger.table_exists(&db).await?);
# Ok(()) }
```

## 526. The column cache: `columns_hash`, `reset_column_information`, dump

`db.columns_hash("items")` (Rails `schema_cache.columns_hash`) reads a table's columns once and keeps them: name, SQL type, nullability, default text, primary-key flag. `db.column_names("items")` is the names. A column added behind the cache's back (`ALTER TABLE .. ADD COLUMN` through `raw::execute`) does not show until `db.reset_column_information("items")` (Rails `Model.reset_column_information`) or `db.clear_schema_cache()`. A migration run through `Migrator::up` clears the whole cache, as `db:migrate` does.

`db.add_all_to_schema_cache().await?` reads every table (what Rails' `dump_to` does first); `db.dump_schema_cache().await?` then holds the columns beside the indexes and defaults, and `load_schema_cache(&text).await?` on a fresh pool answers `column_names` for those tables without a statement. Keep the text in a file and `ConnectOptions::schema_cache_path` loads it, when a table's schema is first needed.

A dump holds the schema version the database was at. When the database is at another one, the dump is ignored and the log has a warning, as in Rails: `load_schema_cache` answers `false`, and the pool reads the database. That costs one or two small statements per pool. `ConnectOptions::check_schema_cache_dump_version(false)` uses the dump without comparing. A dump without a version, written by an earlier release, counts as current: write it again.

`#[model(ignored_columns = ["secret"])]` leaves `secret` out of `Model::COLUMNS`, of the read SQL (columns are listed, not `*`) and of an INSERT, as in Rails; `Model::IGNORED_COLUMN_NAMES` lists them.

`loco-orm-corpus/apps/schemacache` runs all of it against ActiveRecord on SQLite and Postgres (0 differences); `loco-orm/tests/suite_f/grp_d1838_dy/d1906_columns_hash.rs` pins the API.

## 582. Copying a SQLite table: `copy_table`

`db.schema().copy_table("customers", "customers2", &CopyTable::default())` (Rails' SQLite `copy_table`, the method its table rebuild is made of) creates `customers2` with the columns, defaults, primary key, foreign keys and indexes of `customers`, then copies the rows. A generated column is copied with its expression and is left out of the `INSERT`. `CopyTable` takes `.temporary()` (a `TEMPORARY` table), `.force()` (drop the target first) and `.rename("name", "person_name")` (a column copied under another name). An index of the copy is named `<index>_<to>`. PostgreSQL answers `Unsupported`.

`schema().columns(t)`, `column`, `indexes` and `primary_key` read a temporary table too (the pragmas see it); `tables()` and `table_exists` still list the main schema only, as Rails does.

```rust
# use loco_orm::prelude::*;
# use loco_orm::migrate::CopyTable;
# async fn f(db: &Db) -> loco_orm::Result<()> {
db.schema()
    .copy_table("customers", "customers_scratch", &CopyTable::default().temporary().rename("name", "person_name"))
    .await?;
# Ok(()) }
```

## 589. `unprepared_statement`: one scope without prepared statements

`db.unprepared_statement(async { .. }).await` (Rails `connection.unprepared_statement { }`) sends the statements of the future unprepared: the values are written into the SQL, as with `ConnectOptions::prepared_statements(false)` for the whole pool, and `db.prepared_statements_enabled()` answers `false` inside the scope. Scopes nest; the pool setting is back outside.

## 590. A held connection verifies itself before a statement it cannot retry

A `Connection` from `db.acquire()` remembers whether it was verified and when it last talked to the server. A statement on one that is neither verified nor used within two seconds (`clean()` forgets the first; Rails `clean!`) is preceded by a check, and a dead connection is replaced; a connection used a moment ago is trusted and the statement runs, and fails if the server has gone. A statement that fails with `ConnectionLost`, or whose future is dropped half way, makes the connection untrusted until it is checked. `is_verified()` and `seconds_since_last_activity()` read the state.

## 593. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Database URLs and configurations**

| Name | What it is |
|---|---|
| `reads_from_primary` | Whether a session still reads from the primary at a given time (Rails `Session.reads_from_primary?`). |
| `AdapterRegistry` | The database adapters a configuration can name (Rails `ActiveRecord::ConnectionAdapters.register` / `resolve`): a name and the class that implements it. |
| `ConfigsFor` | What `configs_for` filters by (Rails `configs_for(env_name:, name:, include_hidden:)`). |
| `CustomConfig` | What a config handler made for a configuration; read it back with CustomConfig::get. |
| `DbConsoleCommand` | The program, arguments and environment `rails dbconsole` runs for a configuration (Rails `PostgreSQLAdapter.dbconsole` / `SQLite3Adapter.dbconsole`, which then `exec` the command). |
| `DbConsoleOptions` | What `dbconsole(config, options)` takes. |
| `EnvConfig` | One named configuration of one environment (Rails `DatabaseConfigurations::HashConfig`). |
| `TestDatabases` | The parallel-test database hooks. |
| `adapter_name` | `ActiveRecord.protocol_adapters[scheme.tr("-", "_")] \|\| scheme`: `sqlite` is `sqlite3`, `mysql` is `mysql2`, `postgres` is `postgresql`, an alias answers its dialect's adapter, and any other scheme is its own adapter name. |
| `after_fork` | The after-fork hook of worker `i`: `create_and_load_schema`, but only when `parallelize` (Rails `ActiveSupport.parallelize_test_databases`) is on. |
| `configs_for` | Rails `configs_for`: the configurations matching `query`, hidden ones left out unless asked for. |
| `configurations` | Every configuration, in the order given: an environment's single entry is its `primary`. |
| `create_and_load_schema` | Rails `TestDatabases.create_and_load_schema(i, env_name:)`: every configuration of `env_name` (replicas included) is renamed `<database>_<i>`, and `reconstruct` runs for each one that runs database tasks (Rails `reconstruct_from_schema`). |
| `database_name` | The database to connect to: the path (`database`), else the `dbname` parameter. |
| `dbconsole` | The command `rails dbconsole` would run for this configuration. |
| `default_env` | Rails `ActiveRecord::ConnectionHandling::DEFAULT_ENV`: `RAILS_ENV`, else `RACK_ENV`, else `default_env`. |
| `find_db_config` | Rails `find_db_config(env)`: the configuration named `env` in the current environment, else the first one of environment `env`. |
| `named_hidden` | DatabaseConfigs::named as a replica or without database tasks (a hidden configuration). |
| `parse_any` | DatabaseUrl::parse_with for configuration: the adapter is named, not required to exist. |
| `register_handler` | Rails `DatabaseConfigurations.register_db_config_handler`: for each configuration, `handler` may make a custom object (read it with `CustomConfig::get`); the first handler that answers wins, and a configuration none answers keeps the plain settings. |

**Connections and executors**

| Name | What it is |
|---|---|
| `CacheGroup` | The caches whose writes empty each other: every cache over one pool is in the pool's group (Rails clears the query cache of every thread sharing a connection pool when a write goes through one). |
| `CachedColumn` | One column of `schema_cache.columns_hash`, as `Db::columns_hash` returns it and a schema cache dump keeps it. |
| `CallbackPhase` | Which transaction event a `DynamicCallbacks` entry runs after. |
| `ConnectEvent` | What a connect subscriber sees (Rails' `!connection.active_record` payload: `config`, `connection_name`, `role`, `shard`). |
| `QueryCacheSetting` | The pool's `query_cache:` configuration (Rails `database.yml`): `false` turns the query cache off for the pool, `nil` keeps the default size, an integer sets it, any other value (a string such as `"unlimited"`) removes the limit. |
| `Resolver` | Rails `DatabaseSelector::Resolver` over a `SelectorContext`: `read` and `write` give the `Scope` the request runs under, `write` records the time afterwards. |
| `RoleConfig` | What a role of a registered database was opened from (Rails `pool.db_config`): its configuration's name and database. |
| `SelectorContext` | What the selector reads and writes of a request's session (Rails `DatabaseSelector::Resolver::Session`, or a subclass of it): the time of the last write, kept by the application wherever it keeps a session (a cookie, a cache, a hash). |
| `Session` | Rails' `Session`: the last write in a store as milliseconds since the epoch (`session[:last_write]`). |
| `SessionStore` | The key-value store a `Session` keeps `last_write` in (Rails `session[:last_write]`). |
| `ShardSelector` | Rails `ActiveRecord::Middleware::ShardSelector`: the `Scope` a request runs under. |
| `SignedFamily` | What a verifier registry needs to know about a model: its name, whether it is a base model, and the name of its family's base. |
| `SqlLogEntry` | One statement as Rails' `LogSubscriber#sql` receives it (`Event.new(duration, sql:, name:, async:, lock_wait:, cached:)`). |
| `StrictLoadingEvent` | A lazy association read on a strict-loading row that ran because the action is `Log` (Rails `strict_loading_violation.active_record`: `owner`, `reflection`). |
| `abstract_class` | Rails `abstract_class?`. |
| `acquire_role` | Db::acquire from the pool `role` talks to: the replica pool for `Role::Reading` when there is one (the primary otherwise). |
| `advisory_locks` | Rails `advisory_locks: false`: the migration runner does not take the PostgreSQL advisory lock that keeps two processes from migrating at once. |
| `advisory_locks_enabled` | Rails `advisory_locks_enabled?`: whether the migration runner takes the advisory lock (PostgreSQL; `ConnectOptions::advisory_locks`, default on). |
| `application_record_class` | Rails `application_record_class?`: the primary abstract class when one is set, else `ApplicationRecord`. |
| `base_name` | The name of the root of the model's family (`SignedFamily`). |
| `begin_transaction` | Rails `connection.begin_transaction`: a transaction is begun, its `BEGIN` goes out with the first statement (or materialize_transactions). |
| `benchmark` | `ActiveRecord::Base.benchmark(message, level:) { .. }`: run `body`, then write `message (12.3ms)` to the SQL log at `level` (so a log set above that level never shows it). |
| `columns_hash_cached` | Rails `schema_cache.columns_hash?(table)`: whether Db::columns_hash has read `table` already (a `data_source_exists?` check does not). |
| `commit_transaction` | Rails `commit_transaction`: end the transaction with `COMMIT` (nothing is sent when it never materialized). |
| `configure_connection` | Rails `configure_connection`: `hook` runs on every new connection once it is open, after the session settings. |
| `connect_named` | Register a database for the named role `role` of `(base, shard)` (Rails `connects_to database: { secondary: { .. } }`): `connected_to(role: Role::Named(role))` routes to it. |
| `connect_writing_only` | `Registry::connect` with a writing role only: routing to the reading role of that shard is `Error::ConnectionNotDefined` (Rails `connects_to shards: { two: { writing: :default } }`). |
| `connected` | Rails `pool.connected?`: some slot has a live connection. |
| `connection_specification_name` | Rails `connection_specification_name`: the name `base` connected under, `ActiveRecord::Base` for a primary class. |
| `db_config` | The configuration this role was registered with (`Registry::with_config`). |
| `default_shard` | Rails `Base.default_shard`: the first shard `base` was connected to (`connects_to shards: { not_default: .. }`), or `ShardKey::DEFAULT` for a base with none. |
| `default_signed_id_verifier` | `ActiveRecord::Base.signed_id_verifier`: the verifier every model without its own uses. |
| `disable_prepared_statements` | The `disable_prepared_statements` setting. |
| `disconnect_all` | On a pool, Rails `disconnect!`: as `disconnect`, but connections still leased after the timeout are taken from their holders. On a `Registry`, Rails `ActiveRecord.disconnect_all!`: every connection of every pool is closed; the next statement opens new ones. |
| `exec_explain_with` | `exec_explain` with options (`relation.explain(:analyze)`): the header names them. |
| `format_sql_log` | Rails' debug line for a statement: `  Book Load (0.3ms)  SELECT ...  [["id", 1]]`, with `ASYNC` and `CACHE` prefixes, and (when `colorize` is set) the name in bold cyan, or bold magenta for `SQL` and no name, and the statement in the colour of its verb. |
| `is_active` | Rails `connection.active?`: whether the server still answers on this connection. |
| `is_base` | Whether the model is the root of its family (`SignedFamily`). |
| `is_invalidated` | Whether the transaction was invalidated (Rails `Transaction#invalidated?`). |
| `last_write` | The time of the last write (Rails `Session#last_write_timestamp`). |
| `check_schema_cache_dump_version` | Rails `check_schema_cache_dump_version`: compare the version of a schema cache dump with the database's before using it (default on). |
| `lazily_load_schema_cache` | Rails `ActiveRecord.lazily_load_schema_cache`: load the schema cache file when a connection is made (verified), not when the cache is first read. |
| `lazy_pool` | Build the pool as Rails does: no connection is kept open after the first check and the pool is not active, so `min_connections` slots are made only by `connection_pool().prepopulate()` once it is (`activate`), as Rails' reaper does. |
| `lease_slot` | Rails `adapter.lease`: take the slot `id` for the caller. |
| `materialize_transactions` | Rails `connection.materialize_transactions`: send the `BEGIN` a lazy transaction has not sent yet. |
| `max_size` | The most statements the cache keeps (Rails' `query_cache.@max_size`); `None` is no limit. |
| `name_of` | The model's own name (`SignedFamily`). |
| `on_connect` | Subscribe to the registration of pools (Rails `ActiveSupport::Notifications.subscribe("!connection.active_record")`): `hook` is called for each `connect` after it. |
| `on_statement_fallible` | Like `Db::on_statement`, for a subscriber that can fail: the first `Err` a subscriber returns is the result of the statement it saw, as it came (Rails does not translate an exception raised inside a `sql.active_record` subscriber). |
| `pool_id` | A stable identity of the pool `role` talks to: the same number for two roles that share one pool (a `Db` without a `replica_url` reads from its primary), two numbers when the reading role has a pool of its own. |
| `pool_identity` | Name the pool's environment, role and shard (Rails `PoolConfig`), as `connection_pool().inspect()` shows them. |
| `pool_ids` | Rails `connection_pool_list(role)`: the identity of every pool that serves `role` (`None` is every role: the writing pools, then the reading ones, then those of named roles), in registration order of base and shard. |
| `primary_abstract_class` | Rails `primary_abstract_class`: `base` is the application's primary class, the one that shares `ActiveRecord::Base`'s connection. |
| `primary_class` | Rails `primary_class?`: `ActiveRecord::Base` or the application record class. |
| `query_cache` | The pool's `query_cache:` setting (Rails `database.yml`): Db::query_cache opens a cache that follows it. |
| `raw_transaction_open` | Rails `raw_transaction_open?`: whether the server has a transaction open on this connection, whatever the connection thinks. |
| `reading_role` | The role of a read request (Rails `ActiveRecord.reading_role`). |
| `reconnect` | Rails `connection.reconnect!`: close the connection, live or dead, and take a fresh one from the same pool in its place. |
| `reconnect_restoring_transactions` | Rails `reconnect!(restore_transactions: true)`: a new connection, with the open transaction begun again on it (sent at once when it had been sent, still lazy when it had not). |
| `remove_connection_pool` | Rails `handler.remove_connection_pool(name, shard:)`: `base` on `shard` is no longer registered (the other shards stay). |
| `reset_callbacks` | Forget every runtime callback (Rails `reset_callbacks`). |
| `retrieve_connection_pool` | Rails `handler.retrieve_connection_pool(name, shard:)`: the database registered for `base` on `shard`, if any. |
| `rollback_transaction` | Rails `rollback_transaction`. |
| `route_all_shards` | Rails `connected_to_all_shards`: the executor of every shard of `base` under `scope`, in shard order. |
| `routed_by` | A handle to the same pool that also carries a `no_touching` (or `suppress`) guard over `tables` (or all of them): the transactions it opens keep the guard. |
| `schema_cache_loaded` | Whether the pool has loaded its schema cache (Rails: the schema reflection's `@cache` is not nil). |
| `schema_cache_size` | Rails `schema_cache.size`: the entries the pool's schema cache holds (0 after clear_schema_cache). |
| `schema_cache_version` | Rails `schema_cache.version`: reading the cache loads it (from `schema_cache_path` when there is a file), then answers the schema version the database is at (`0` when no migration ran). |
| `schema_search_path_sql` | ConnectOptions::schema_search_path with the path as SQL text, written as given (Rails' `schema_search_path:` string): `SET search_path TO &lt;path>`. |
| `set_callback` | Rails' `set_callback(:commit, :after, name, on: ..)` on `M`, at run time and for this pool: `run` is called with the record and the write's `Op` after a commit (or rollback, by `phase`), once the static `Callbacks` have run. |
| `set_disable_prepared_statements` | Rails `ActiveRecord.disable_prepared_statements = true`: every pool opened afterwards sends unprepared statements, whatever its own `prepared_statements` option says. |
| `set_last_activity_ago` | Rails `instance_variable_set(:@last_activity, now - ago)`: pretend the last statement ran `ago` ago. |
| `set_last_write` | Store the time of the last write, in milliseconds since the epoch (`SessionStore`). |
| `set_session_auth` | Rails `connection.session_auth = user`: `SET SESSION AUTHORIZATION`, so the connection acts as `user` (`None` is `DEFAULT`, the role it logged in with). |
| `set_strict_strings_by_default` | The process-wide default for ConnectOptions::strict_strings (Rails `SQLite3Adapter.strict_strings_by_default = true`). |
| `set_verbose_query_logs` | `ActiveRecord.verbose_query_logs = value`: follow each statement's line with the caller's source location (`  ↳ file:line`). |
| `setup_shared_connection_pool` | Rails `setup_shared_connection_pool` (the fixtures' shared connection): every `(base, shard)` that has a role registered must have a writing pool under the writing role's name, so the other roles can share it. |
| `shard_keys` | Rails `Base.shard_keys`: the shards a `connects_to shards:` named, without the default shard. |
| `shard_swapping_prohibited` | Rails `Base.shard_swapping_prohibited?` for `base` under this scope. |
| `shares_cache_with` | Whether both handles are views of one cache (Rails `assert_same` of two `query_cache` stores): `cached` and `uncached` give such views. |
| `signed_id_for` | `Model.signed_id_verifier`: the model's own verifier, else its base model's, else the default (`Error::Configuration` when none is set). |
| `sql_log_lines` | The lines Rails writes for a statement: the line itself, and, when verbose query logs are on, the `↳` line with `source` (`query_source_location`); no source (`None`) writes no second line. |
| `sql_log_lines_here` | `sql_log_lines` with the source of the caller of this function. |
| `supports_extensions` | Rails `supports_extensions?`: `enable_extension` has an effect (PostgreSQL only). |
| `transaction_isolation` | Rails `current_transaction.isolation`: the isolation level of the transaction (or savepoint) statements run in, `None` outside one or when it was begun without one. |
| `transaction_open` | Rails `connection.transaction_open?`: a transaction is begun here, sent to the server or not. |
| `transaction_uuid` | Rails `current_transaction.uuid`: the UUID of the transaction (or savepoint) statements run in, `None` outside one (Rails' `NULL_TRANSACTION.uuid` is `nil`). |
| `update_context` | Rails `resolver.update_context(response)`. |
| `update_last_write` | Record a write at a given time (`SelectorContext`). |
| `uuid_if_computed` | The UUID if `uuid` has already made it, `None` before (what Rails reads as the transaction's `@uuid`: a transaction that was never asked has none, nothing makes it eagerly). |
| `verbose_query_logs` | `ActiveRecord.verbose_query_logs`. |
| `with_config` | Record the configuration `role` of `(base, shard)` was opened from (Rails `retrieve_connection_pool(..).db_config`). |
| `with_default_roles` | Rails `ActiveRecord.writing_role = ..; reading_role = ..`: the roles a request without an explicit role runs under, and the one that prevents writes. |
| `with_default_shard` | Rails `Base.default_shard = shard`: the shard `base` runs on when a request names none. |
| `with_executor` | Rails `Executor.wrap` with the connection pool hooks: run `app`, then (success, error or panic alike) give the task's leased connection back to the pool unless the task has a joinable transaction open, and cancel every `load_async` query started inside. |
| `with_raw_connection` | Rails `with_raw_connection(allow_retry: ..)`: run `f`, and run it again after the connection was lost. |
| `writing_role` | The role of a write request (Rails `ActiveRecord.writing_role`). |

**Inspecting records**

| Name | What it is |
|---|---|
| `Inspect` | What a model changes in its `inspect` text. |
| `InspectList` | The guard Model::set_attributes_for_inspect returns: dropping it restores the list that was set before. |
| `inspect_attribute` | The text `inspect`, `full_inspect` and `pretty_print` show for `column` (Rails `attribute_for_inspect`); `shown` is the default text. |
| `inspect_override` | A text that replaces the whole of `inspect` (Rails overriding `inspect`); `pretty_print` then prints it as it is. |
| `relation_pretty_print` | The loaded records of a relation, as Ruby's `PP.pp` of a loaded relation writes them (no query). |

A model's `impl Inspect` holds for every text of its records: `inspect`, `{:?}`, and the same of a new,
changed or partly read one. For a record that is not whole, the missing values are NULL, or empty (`""`, `0`)
in a required column. A required column with no empty value, such as an enum, cannot be filled that way: the
text then shows each value as `[FILTERED]`. The `{:?}` of a set of changes always does.

**Query assertions**

| Name | What it is |
|---|---|
| `Captured` | The statements a block sent: `queries` without introspection (`SCHEMA`) and query-cache answers (Rails' `SQLCounter#log`), `all` with the introspection ones (`include_schema: true`). |
| `QueryMatch` | What matches a statement's SQL (Rails' `match === sql`): a `&str` is a substring, a closure any test. |
| `assert_any_queries` | Rails `assert_queries_count { .. }` with no count: panics unless the block sent at least one statement. |
| `capture_queries` | Run `fut` and return its output with the statements it sent. |
| `check_queries_count` | assert_queries_count as a value: `Err` holds Rails' message (`1 instead of 2 queries were executed.`). |
| `check_queries_match` | assert_queries_match as a value. |

**Query logs**

| Name | What it is |
|---|---|
| `ConnectionId` | The identity of the pooled connection a dedicated `Connection` holds (Rails compares the leased adapter object): `Connection::id` names it, and a tag reads it from `QueryContext::connection`. |

**SQL helpers**

| Name | What it is |
|---|---|
| `Cte` | A common table expression as a value (Arel's `Nodes::Cte`): `"name" AS MATERIALIZED (..)`, compared by what it renders. |
| `relation_sql` | The body text of a `Cte` and its binds. |

**Structure dumps**

| Name | What it is |
|---|---|
| `dump_command` | The command line a structure dump of `url` to `path` runs, as Rails shows it when it fails: `pg_dump --schema-only --no-privileges --no-owner --file F .. DB` (the connection goes in the environment), or `sqlite3 [flags] DB .schema --nosys` (SQLite is read in process; the line is what Rails runs). |

# `loco-orm` (as `loco_rs::orm`) public API index

Written from the rustdoc JSON of this version. Do not edit by hand.

Every symbol of `loco-orm` an app can import, grouped by module; module
headings are relative to `loco_rs::orm`, and every heading plus name is a path that
compiles. If a symbol is not here, it does not exist — do not import it.
"(needs feature ..)" names the cargo feature of `loco-rs` that must be on in
`Cargo.toml` for that symbol, module or type; an entry without it needs only a
database driver (`sqlite` or `postgres`).
Inherent methods and trait methods are listed under their type; trait
*implementations* are omitted, since they restate the trait's own API.

## `loco_rs::orm::migrate::prelude`

`use loco_rs::orm::migrate::prelude::*;` brings these into scope. They are already available — importing them again is redundant.

`Change`, `Collation`, `Columns`, `Compat`, `DefaultValue`, `Dialect`, `Direction`, `MigrationState`, `Migrations`, `Migrator`, `OnDelete`, `Schema`

## `loco_rs::orm::prelude`

`use loco_rs::orm::prelude::*;` brings these into scope. They are already available — importing them again is redundant.

`AsText`, `AttrFilter`, `Callbacks`, `Chain`, `Codec`, `Coded`, `CompositeKey`, `Cond`, `Current`, `Date`, `Db`, `DbBoolEnum`, `DbEnum`, `DbFloatEnum`, `DbIntEnum`, `Decimal`, `Dependent`, `Draft`, `EachValidator`, `EncryptedRecord`, `EnumLabels`, `Error`, `Executor`, `Expr`, `Extension`, `Graph`, `Id`, `InTransaction`, `Inspect`, `Isolation`, `Json`, `Keyset`, `KeysetPage`, `LenientJson`, `ModelName`, `ModelValidator`, `NaiveDateTime`, `Nested`, `NestedMany`, `Op`, `OrNew`, `Page`, `Preloader`, `Primary`, `Query`, `Result`, `Row`, `Serialized`, `SerializedBlob`, `Stored`, `Time`, `Timestamp`, `Transact`, `Transaction`, `TransactionHandle`, `TransactionState`, `TxOptions`, `Uuid`, `Validator`, `WithCount`, `Writes`, `Yaml`, `_`, `alias`, `console`, `cte`, `db_enum`, `model`, `password`, `projection`, `raw`, `scope`, `scopes`, `sti_enum`, `transaction`, `transaction_with`

## `loco_rs::orm`

- `struct` **AggregateInfo**` { name: &str, model: &str, class: &str, mapping: Vec<(RelColumn, &str)>, allow_nil: bool }` — Rails' `AggregateReflection` of one `composed_of`: `Customer.reflect_on_aggregation(:address)` is…
- `trait` **AsDbError** — The error type of a `Db::transaction_with` block can say whether it carries a database error that…
- `trait` **AssembledInput** — A column type assembled from several parameters: a date, a date and time or a time of day
- `struct` **Attached** — One record attached under a relation of a graph that is being built, read back before the save…
- `struct` **Base** — A family of models that share one `connects_to` (a Rails abstract class such as `PrimaryBase`)
- `struct` **Batch** — One batch of [`Query::in_batches`]: a relation selecting exactly the batch's rows, and the rows…
- `enum` **BatchOrder** — Which way the key is walked (Rails' `order: :asc | :desc`)
- `struct` **Build** — A new record being built (Rails `Post.new` before `save`): `Post::new()` starts it with the model's…
- `struct` **CacheHit** — A read answered from the cache, as [`Cached::on_hit`] reports it
- `struct` **CacheStats**` { hits: u64, misses: u64, clears: u64, size: usize }` — Counters of one cache, shared by every view of it
- `struct` **Cached** — An executor with a query cache over it
- `enum` **CallbackPhase** — Which transaction event a `DynamicCallbacks` entry runs after
- `struct` **Canceller** — Stops the statements a [`Db`] is running, from another task: what Ctrl-C needs in a console
- `trait` **CastInput** — A column type an untyped value can be assigned to: `Post::new().assign(Post::views, "12")?`
- `enum` **Clause** — A clause of a query that `Query::unscope` can remove
- `struct` **Collection** — A collection read into memory on purpose: `post.assoc(Post::comments).load().await?`
- `trait` **Composed** — A value object `Self` that model `M` stores across one or more columns
- `trait` **ComposedNil** — An aggregate with `allow_nil: true`: it can be assigned nil (every mapped column NULL)
- `trait` **ComposedParts** — A value object that is assembled from several parameters (Rails `"address(1)" => "The Street"` of a…
- `trait` **ComposedWrite** — A value object a changeset can assign (`customer.address = address`): the write of every column the…
- `struct` **ConnectEvent**` { config: Dialect, connection_name: &str, role: &str, shard: ShardKey }` — What a connect subscriber sees (Rails' `!connection.active_record` payload: `config`…
- `trait` **Convert** — Rails `converter:`: build the value object from an input that is not one (a string, a hash)
- `trait` **ConvertNil** — A converter of an `allow_nil: true` aggregate: `None` assigns nil
- `struct` **Correlated** — A subquery that reads the enclosing query's table `O` (`Query::correlate::<O>()`)
- `trait` **CounterCache** — `update_counters`, `increment_counter`, `decrement_counter` and `reset_counters`, which Rails…
- `struct` **Counters** — A counter update of the rows with some keys; see the module
- `struct` **CreateDatabase** — Options for `Db::create_database_with`
- `struct` **Current** — The executor statements run on when none is named: the transaction or database of the enclosing…
- `trait` **Cursor** — The column or columns a batch walk is ordered and bounded by (Rails' `cursor:`): the model's key by…
- `struct` **DatabaseSelector** — Rails `ActiveRecord::Middleware::DatabaseSelector` with its `Resolver::Session`, as a value: reads…
- `struct` **DeprecatedAssociations**` { mode: DeprecationMode, backtrace: bool }` — `deprecated_associations_options`: the mode, and whether a warning lists the callers
- `enum` **DeprecationMode** — What happens when a `deprecated` association is used (Rails…
- `struct` **Destroy** — A stored record queued for destruction on save (Rails `mark_for_destruction`)
- `struct` **Destroyed** — A record that was destroyed before and is still held (Rails: `destroyed?` is true)
- `enum` **Entry** — One member of a collection's target: a stored row, or a new record built with [`Collection::build`]…
- `enum` **Expiry** — How long a token lives: Rails' `expires_in:` (from the executor's clock) or `expires_at:`
- `struct` **ExplainBind**` { name: String, value: Value }` — One bound value of an explained statement with its name (Rails' `[["name", "honda"]]`)
- `struct` **ExplainOptions** — The options of Rails' `relation.explain(:analyze, :buffers)` (PostgreSQL 7.1+): each one is a word…
- `struct` **ExplainRegistry** — The statements collected since `ExplainRegistry::start`, each with its binds
- `struct` **Graph** — A record to save and the associated records attached to it
- `trait` **InQuery** — `IN (SELECT …)` and `NOT IN (SELECT …)`, on every expression
- `struct` **InnerError**` { attribute: &str, kind: &ErrorKind, message: &str }` — A child's own failure, as the child filed it (Rails `NestedError#inner_error`)
- `struct` **InstantiationEvent** — A result set turned into records (Rails `instantiation.active_record`): the model and how many rows…
- `enum` **Isolation** — A transaction isolation level (Rails `isolation: :read_committed`, ..)
- `trait` **JoinHooks** — Hooks of a join model that has no primary key (`#[model(primary_key = none, join_hooks)]`), whose…
- `enum` **JournalMode** — SQLite `journal_mode`
- `struct` **Keyset** — An order to page through: the terms, and the type of their cursor `C`
- `struct` **KeysetPage**` { items: Vec<T>, next: Option<C> }` — One keyset page: its rows and the cursor of the next page (`None` on the last page)
- `struct` **KeysetQuery** — A query ordered by a [`Keyset`], optionally past a cursor ([`Query::keyset`])
- `struct` **KeysetTerm** — One term of a keyset order, resolved
- `struct` **Loaded** — A loaded relation: the rows, and whether they are still there (Rails `loaded?`, `reset`)
- `struct` **Loading** — A query started with [`Query::load_async`]: its rows are on the way
- `enum` **LocaleProvider** — The `LOCALE_PROVIDER` of a new PostgreSQL database
- `struct` **Locked** — A query with a row lock (`lock`, `for_share`, …)
- `enum` **Member** — The record an association callback (`before_add`, `after_add`, `before_remove`, `after_remove`) is…
- `struct` **MessageVerifier** — Rails' `ActiveSupport::MessageVerifier`: signs a JSON message and checks it again
- `struct` **MessageVerifiers** — The verifiers signed ids and generated tokens use (Rails' `ActiveRecord.message_verifiers`, which…
- `struct` **NestedError** — A child's failure seen from its owner (Rails `ActiveRecord::Associations::NestedError`)
- `struct` **NestedMany** — The records of a `has_many` as they arrive: a list, or Rails' hash keyed by position (…
- `struct` **NewValues** — The columns a record that has no row yet will be written with: a callback reads one the way it…
- `struct` **NoTouch** — `Model.no_touching { .. }` as a value: `touch`, `touch_later` and the touches a…
- `struct` **On** — A swap aimed at some bases of a [`Scope`]
- `enum` **Operation** — The kind of statement an event reports (Rails' `payload[:name]` suffix: `Load`, `Create`, `Update`…
- `enum` **Owner** — The owner an association callback is told about: a record that is not written yet (the owner of a…
- `struct` **Part** — One typed column write of an aggregate's decomposition
- `struct` **Partial** — A row read with a column list of its own (`select_partial`)
- `enum` **Point** — A place in the chain where callbacks are registered (Rails' `:save, :before` pairs)
- `struct` **PreventWrites** — `ActiveRecord::Base.while_preventing_writes { .. }` as a value: every statement that changes data…
- `struct` **PrimaryKey** — The default cursor: the model's primary key
- `enum` **Protection** — What a protected pinned database may do; see `Db::pinned_protected`
- `trait` **Purpose** — A signing purpose, declared as a type with `purpose!`: a purpose is never a stray string, so…
- `enum` **QueryCacheSetting** — The pool's `query_cache:` configuration (Rails `database.yml`): `false` turns the query cache off…
- `struct` **ReadAs** — An expression read into a [`Partial`] row under an attribute of the model (Rails…
- `trait` **ReadAsAttribute** — `.read_as(Model::attribute)` on every expression; see [`ReadAs`]
- `struct` **Readonly** — A row read through [`Query::readonly`]
- `struct` **ReadonlyQuery** — A query whose rows are [`Readonly`]
- `struct` **Registry** — The databases of an application, by base and shard
- `struct` **Resolver** — Rails `DatabaseSelector::Resolver` over a [`SelectorContext`]: `read` and `write` give the…
- `struct` **Retry** — How often and how patiently `Db::transaction_with` runs a block again after a retryable error…
- `struct` **RoleConfig**` { name: String, database: Option<String> }` — What a role of a registered database was opened from (Rails `pool.db_config`): its configuration's…
- `struct` **Routed** — The executor a [`Registry`] resolved for one base: the writing pool, or the replica pool when the…
- `struct` **Run** — A statement waiting to run: `.await` runs it on the executor in scope ([`Current`]: the enclosing…
- `struct` **Scope** — An immutable stack of role, shard and `preventing_writes` swaps
- `struct` **Scoped** — The current scope of a model, as a value (Rails `Model.current_scope`)
- `trait` **SelectorContext** — What the selector reads and writes of a request's session (Rails…
- `struct` **Session** — Rails' `Session`: the last write in a store as milliseconds since the epoch (`session[:last_write]`)
- `trait` **SessionStore** — The key-value store a [`Session`] keeps `last_write` in (Rails `session[:last_write]`)
- `struct` **ShardKey** — A shard name (Rails `shard: :shard_one`)
- `struct` **ShardSelector** — Rails `ActiveRecord::Middleware::ShardSelector`: the [`Scope`] a request runs under
- `struct` **Shared** — One new record that two paths of a graph reach (Rails `club.simple_members.build` and…
- `struct` **Sibling** — A record another attachment of the same graph will have saved by the time it is read: create the…
- `struct` **Signing** — The options of one `signed_id` / `find_signed` call (Rails' `purpose:`, `expires_in:`…
- `struct` **StatementEvent** — One statement the ORM sent, reported to the hooks of [`Db::on_statement`] after it finished
- `struct` **StrictLoadingEvent** — A lazy association read on a strict-loading row that ran because the action is `Log` (Rails…
- `struct` **Suppressed** — `Model.suppress { .. }` as a value: a `create` or `update` of the named tables through this…
- `enum` **Synchronous** — SQLite `synchronous`
- `trait` **TableAlias** — A second name for the table of `Model`
- `enum` **TransactionEvent** — A typed transaction event, delivered to the hooks of `Db::on_transaction`
- `enum` **TransactionKind** — Whether a transaction event is a real transaction or a savepoint
- `enum` **TransactionOutcome** — How a transaction ended (Rails' `transaction.active_record` `:outcome`)
- `struct` **TxOptions** — What a transaction starts with
- `struct` **ValidationErrors** — Validation failures, one entry per column or, for a rule that is not about one column, per name…
- `fn` **aggregate_of**`() -> AggregateInfo` — Rails' `Model.reflect_on_aggregation(:name)` for the value type `V`
- `macro` **alias** — Declare a table alias: `alias!(pub Manager = Employee as "managers");` is a type `Manager` that…
- `fn` **correlate_alias**`() -> Correlated<O, (A, O)>` — A correlated subquery over the table of alias `A`, read under the alias's name, that may also read…
- `macro` **count_alias** — Declare the marker of a named count: `count_alias!(pub OpenComments = "open_comments");`, then…
- `fn` **destroyed**`(_owner: &M) -> bool` — `ensuring_owner_was: :destroyed?` for `dependent = destroy_async`: a record read from the database…
- `fn` **exec_explain**`(dialect: Dialect, queries: &[(String, Vec<ExplainBind>)], plan: impl Trait) -> String` — `exec_explain(queries)` (Rails `ActiveRecord::Explain`): one `EXPLAIN for: <sql> [binds]`…
- `fn` **exec_explain_with**`(dialect: Dialect, queries: &[(String, Vec<ExplainBind>)], options: &ExplainOptions, plan: impl Trait) -> String` — [`exec_explain`] with options (`relation.explain(:analyze)`): the header names them
- `fn` **exists**`(query: Q) -> Cond<Q::Out>` — `EXISTS (subquery)`: a query, a select, or a correlated subquery (`Query::correlate`)
- `macro` **fixture_accessors** — Rails' generated fixture accessors (`users(:david)`), typed
- `fn` **index_nested_attribute_errors**`() -> bool` — The `index_nested_attribute_errors` setting
- `fn` **is_read_statement**`(sql: &str) -> bool` — Whether a statement only reads (Rails `write_query?` is its negation): `SELECT`, `WITH`, `EXPLAIN`…
- `fn` **loaded_batches**`(rows: Vec<M>, of: u64, start: Option<&M::Key>, finish: Option<&M::Key>, order: BatchOrder) -> Vec<Vec<M>>` — In-memory batching of rows already loaded (Rails `loaded_relation.in_batches`): no statement is sent
- `fn` **loaded_batches_by**`(rows: Vec<M>, of: u64, start: Option<&M::Key>, finish: Option<&M::Key>, orders: &[BatchOrder]) -> Vec<Vec<M>>` — [`loaded_batches`] for a composite key walked with a direction per key column (…
- `fn` **not_exists**`(query: Q) -> Cond<Q::Out>` — `NOT EXISTS (subquery)`
- `macro` **purpose** — Declares a [`Purpose`] marker: `purpose!(pub V1 = "v1");`
- `fn` **select**`(projection: P) -> Select<(), P::Output>` — `SELECT <expressions>` with no `FROM`: values the database computes without reading a table of the…
- `fn` **set_index_nested_attribute_errors**`(on: bool)` — Rails `ActiveRecord.index_nested_attribute_errors = true`: every graph files the failures of a…
- `macro` **token_for** — Declares a [`TokenFor`] marker…

### `AggregateInfo`

- `fn` **allow_nil**`(self: Self) -> Self` — `allow_nil: true`
- `fn` **map**`(self: Self, _column: C, attribute: &str) -> Self` — `mapping: [column, attribute]`: `column` holds the value's `attribute`
- `fn` **new**`(name: &str) -> Self` — The aggregate `name` of `M`, held by the value type `V`

### `AsDbError`

- `fn` **as_db_error**`(self: &Self) -> Option<&Error>` — The database error inside, if any

### `AssembledInput`

- `fn` **assemble**`(name: &str, pairs: &[(String, String)]) -> Result<Option<Self>, MultiparameterErrors>` — The value of the parameters `pairs`, which are all of the attribute `name`; `None` when they are…

### `Attached<T>`

- `fn` **get**`(self: &Self, column: C) -> Option<C::Type>` — The value the draft will be written with in `column`; `None` when it sets none, is NULL, or the…
- `fn` **key_text**`(self: &Self) -> Option<String>` — The key of the stored record this is, as text; `None` for a new record
- `fn` **marked_for_destruction**`(self: &Self) -> bool` — Whether the record is queued for destruction (Rails `marked_for_destruction?`)
- `fn` **new_record**`(self: &Self) -> bool` — Whether the record has no row yet (it is a create shape)

### `Base`

- `fn` **attribute_names**`(self: Self, db: &Db) -> Vec<String>` — Rails `AbstractClass.attribute_names`: the columns of its table, none when it has no table
- `fn` **columns_hash**`(self: Self, _db: &Db) -> Result<Vec<String>>` — Rails `AbstractClass.columns_hash`: `TableNotSpecified`, since there is no table to read
- `fn` **table_name**`(self: Self) -> Option<&str>` — Rails `AbstractClass.table_name`: an abstract class has none

### `Batch<M>`

- `fn` **all**`(self: Self) -> Run<impl Trait, AnyExec>` — The batch's rows: the loaded ones with no query, else one `SELECT`
- `fn` **delete_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>` — `relation.delete_all`: one `DELETE` of the batch; returns the rows deleted
- `fn` **is_empty**`(self: &Self) -> bool` — Whether the batch holds no rows (never true for a yielded batch)
- `fn` **len**`(self: &Self) -> u64` — How many rows the batch holds
- `fn` **loaded**`(self: &Self) -> bool` — Whether the rows were loaded with the batch (`load(true)`, Rails `loaded?`)
- `fn` **relation**`(self: &Self) -> Query<M>` — The relation of this batch: `key IN (..)`, or the key range, over the batched query's own conditions
- `fn` **rows**`(self: &Self) -> Option<&[M]>` — The loaded rows, when the batch was loaded

### `BatchOrder`

- `variant` **Asc** — Smallest key first (the default)
- `variant` **Desc** — Largest key first

### `Build<M>`


#### `impl where M: Model`

- **assign**`(self: Self, _column: C, input: impl Trait) -> Result<Self>`
- **assign_composed_parts**`(self: Self, pairs: impl Trait) -> Result<Self>`
- **assign_parts**`(self: Self, _column: C, pairs: impl Trait) -> Result<Self>`
- **assign_validated**`(self: Self, column: C, input: impl Trait) -> Result<Self>`
- **attribute**`(self: &Self, column: C) -> Option<C::Type>`
- **attribute_binds**`(self: &Self) -> Vec<Bind>`
- **attribute_change**`(self: &Self, column: C) -> Option<(Option<C::Type>, Option<C::Type>)>`
- **attribute_change_key**`(self: &Self, key: Key<M, T, V, A>) -> Option<(V, V)>`
- **attribute_was_key**`(self: &Self, key: Key<M, T, V, A>) -> Option<V>`
- **before_type_cast**`(self: &Self, _column: C) -> AttributeInput`
- **came_from_user**`(self: &Self, _column: C) -> bool`
- **changes**`(self: &Self) -> Vec<AttributeChange<M>>`
- **ciphertext_for**`(self: &Self, _column: C) -> Option<String>`
- **context**`(self: Self, context: impl Trait) -> Self`
- **create**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **create_saved**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **hash_passwords**`(self: Self) -> Result<Self>`
- **insert**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **predicate**`(self: &Self, column: C) -> bool`
- **present**`(self: &Self, column: C) -> bool`
- **set**`(self: Self, key: K, value: V) -> Self`
- **skip_validation**`(self: Self) -> Self`
- **validate**`(self: &Self) -> Result<(), ValidationErrors>`
- **validate_children**`(self: &Self, children: impl Trait) -> Result<(), ValidationErrors>`
- **validate_children_in**`(self: &Self, context: impl Trait, children: impl Trait) -> Result<(), ValidationErrors>`
- **validate_with**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **will_change**`(self: Self, column: C) -> Self`
- **will_save_change_to**`(self: &Self, column: C) -> bool`
- **will_save_change_to_key**`(self: &Self, key: Key<M, T, V, A>) -> bool`

### `CacheHit`

- `fn` **binds**`(self: &Self) -> Vec<Value>` — The bound values, one per placeholder, in order
- `fn` **in_transaction**`(self: &Self) -> bool` — Whether the cache sits over a transaction or savepoint (Rails' `payload[:transaction]`)
- `fn` **sql**`(self: &Self) -> &str` — The SQL text that was not sent
- `fn` **transaction_uuid**`(self: &Self) -> Option<&str>` — The uuid of that transaction, as [`Executor::transaction_uuid`] answers it (Rails'…

### `Cached<Db>`

- `fn` **transaction**`(self: &Self, f: F) -> Result<T, Er>` — Run `f` in a transaction (a savepoint inside one) that reads through this cache: `Ok` keeps its…
- `fn` **truncate**`(self: &Self, table: impl Trait) -> Result<()>` — [`DatabaseTasks::truncate`] through the cached handle, then the cache is cleared
- `fn` **truncate_tables**`(self: &Self, tables: &[impl Trait]) -> Result<()>` — [`DatabaseTasks::truncate_tables`] through the cached handle, then the cache is cleared

### `Cached<E>`

- `fn` **cached**`(self: &Self, f: F) -> T` — Run `f` with reads cached again, over the same cache
- `fn` **clear**`(self: &Self)` — Forget everything cached
- `fn` **finish**`(self: Self) -> CacheStats` — End the scope: forget everything cached (Rails clears the cache when a `cache` block ends) and…
- `fn` **inner**`(self: &Self) -> &E` — The wrapped executor
- `fn` **is_empty**`(self: &Self) -> bool` — True when nothing is held
- `fn` **is_enabled**`(self: &Self) -> bool` — Whether reads through this view are cached (inside `uncached` they are not)
- `fn` **len**`(self: &Self) -> usize` — Number of statements held (Rails' `query_cache.size`)
- `fn` **max_size**`(self: &Self) -> Option<usize>` — The most statements the cache keeps (Rails' `query_cache.@max_size`); `None` is no limit
- `fn` **new**`(inner: &E) -> Self` — A fresh, empty cache over `inner`, holding up to [`DEFAULT_CAPACITY`] statements
- `fn` **on_hit**`(self: &Self, hook: F)` — Call `hook` for every read this cache answers without sending it, from every view of the cache…
- `fn` **shares_cache_with**`(self: &Self, other: &Cached<F>) -> bool` — Whether both handles are views of one cache (Rails `assert_same` of two `query_cache` stores)…
- `fn` **stats**`(self: &Self) -> CacheStats` — The counters, as they stand now
- `fn` **uncached**`(self: &Self, f: F) -> T` — Run `f` with caching off: its reads go to the database and are not remembered
- `fn` **uncached_clean**`(self: &Self, f: F) -> T` — `uncached` whose writes leave the cache alone (Rails' `uncached(dirties: false)`): for a write the…
- `fn` **with_capacity**`(inner: &E, capacity: usize) -> Self` — A fresh cache that keeps at most `capacity` statements, dropping the least recently used one beyond…

### `Cached<Savepoint>`

- `fn` **transaction**`(self: &Self, f: F) -> Result<T, Er>` — Run `f` in a transaction (a savepoint inside one) that reads through this cache: `Ok` keeps its…

### `Cached<Transaction>`

- `fn` **transaction**`(self: &Self, f: F) -> Result<T, Er>` — Run `f` in a transaction (a savepoint inside one) that reads through this cache: `Ok` keeps its…

### `CallbackPhase`

- `variant` **AfterCommit** — `set_callback(:commit, :after, ..)`
- `variant` **AfterRollback** — `set_callback(:rollback, :after, ..)`

### `Canceller`

- `fn` **cancel**`(self: &Self)` — Asks the database to stop what runs now (Rails `cancel_any_running_query`)

### `CastInput`

- `fn` **cast_input**`(input: AttributeInput) -> Result<Option<Self>>` — The value an assignment of `input` makes, as the Rails type's `cast` does; `None` is nil

### `Clause`

- `variant` **Annotate** — The `annotate` comments
- `variant` **Distinct** — `SELECT DISTINCT`
- `variant` **From** — The row source `from_raw` or `from_table` set (Rails `unscope(:from)`): the model's table again
- `variant` **Group** — `GROUP BY` (Rails `unscope(:group)`)
- `variant` **Having** — `HAVING` (of a grouped query)
- `variant` **Limit** — `LIMIT`
- `variant` **Lock** — `FOR UPDATE` and its relatives
- `variant` **Offset** — `OFFSET`
- `variant` **OptimizerHints** — The `optimizer_hints` comment
- `variant` **Order** — The ordering
- `variant` **Select** — The select list `narrow_select` set, a scope's included (Rails `unscope(:select)`): whole records…
- `variant` **Where** — Every condition
- `variant` **With** — The `WITH` common table expressions

### `Collection<R>`


#### `impl where R: Relation, R::Source: Keyed + Writable, R::Target: Keyed + Writable`

- **build**`(self: &mut Self, new: N) -> &Built<R::Target>`
- **contains_built**`(self: &Self, shape: &Built<R::Target>) -> bool`
- **find_or_create_by**`(self: &mut Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **find_or_initialize_by**`(self: &mut Self, condition: C, new: N) -> Run<impl Trait, AnyExec>`
- **first_or_create**`(self: &mut Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **first_or_initialize**`(self: &mut Self, new: N) -> Run<impl Trait, AnyExec>`
- **insert_all**`(self: &Self, rows: I) -> InsertMany<R::Target>`
- **save_built**`(self: &mut Self) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **upsert_all**`(self: &Self, rows: I) -> Upsert<R::Target, Bulk>`
- **write**`(self: &mut Self, write: W, db: &E) -> Result<Written<W::Output>>`

#### `impl where R: Relation, R::Target: Keyed`

- **any**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **append**`(self: &mut Self, child: R::Target)`
- **as_slice**`(self: &Self) -> &[R::Target]`
- **built**`(self: &Self) -> &[Built<R::Target>]`
- **contains**`(self: &Self, child: &R::Target) -> bool`
- **empty**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **exactly_one**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **first**`(self: &Self) -> Option<&R::Target>`
- **has_none**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **ids**`(self: &Self) -> Vec<R::Target::Key>`
- **ids_with_built**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **into_vec**`(self: Self) -> Vec<R::Target>`
- **is_empty**`(self: &Self) -> bool`
- **iter**`(self: &Self) -> Iter<R::Target>`
- **last**`(self: &Self) -> Option<&R::Target>`
- **last_entry**`(self: &mut Self) -> Run<impl Trait, AnyExec>`
- **last_n**`(self: &mut Self, n: usize) -> Run<impl Trait, AnyExec>`
- **len**`(self: &Self) -> usize`
- **load**`(self: &mut Self) -> Run<impl Trait, AnyExec>`
- **loaded**`(self: &Self) -> bool`
- **many**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **nth**`(self: &mut Self, n: usize) -> Run<impl Trait, AnyExec>`
- **reload**`(self: &mut Self) -> Run<impl Trait, AnyExec>`
- **remove**`(self: &mut Self, child: &R::Target)`
- **replace_in_memory**`(self: &mut Self, incoming: Vec<R::Target>)`
- **reset**`(self: &mut Self)`
- **size**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **stale_target**`(self: &Self, owner: &R::Source) -> bool`
- **take**`(self: &mut Self, n: usize) -> Run<impl Trait, AnyExec>`
- **target**`(self: &Self) -> impl Trait`

### `Composed`

- `fn` **aggregate**`() -> AggregateInfo` — What Rails' `reflect_on_aggregation(:name)` answers: the aggregate's name, the columns that hold…
- `fn` **blank**`() -> Cond<M>` — Every mapped column is `NULL` (Rails `where(address: nil)`)
- `fn` **compose**`(row: &M) -> Option<Self>` — The value stored in `row`; `None` when every mapped column is `NULL` and the object allows nil…
- `fn` **matches**`(self: &Self) -> Cond<M>` — Every mapped column equals the matching part of `self`
- `fn` **matches_any**`(values: I) -> Cond<M>` — Any of `values` (Rails `where(balance: [amount, other])`)

### `ComposedNil`

- `fn` **nil**`() -> Vec<Part<M>>` — One NULL [`Part`] per mapped column

### `ComposedParts`

- `fn` **from_parts**`(parts: Vec<Option<String>>) -> Self` — The value object of the parts in their order; a blank one is `None`

### `ComposedWrite`

- `fn` **decompose**`(self: &Self) -> Vec<Part<M>>` — One [`Part`] per mapped column

### `Convert`

- `fn` **convert**`(input: In) -> Self` — The value object `input` stands for

### `ConvertNil`

- `fn` **convert**`(input: In) -> Option<Self>` — The value object `input` stands for, or `None` for nil

### `Correlated<O, S>`

- `fn` **filter**`(self: Self, condition: C) -> Self` — Keep the rows matching a condition, which may read `O`
- `fn` **scalar**`(self: Self, expr: X) -> Expr<O, X::Type, Nullable>` — This subquery as one value over the enclosing table `O`…

### `CounterCache`

- `fn` **counters**`(keys: impl Trait) -> Counters<Self>` — Counter updates of the rows with these keys (a missing row is not an error, as in Rails)

### `Counters<M, Rs>`

- `fn` **add**`(self: Self, _column: C, by: i64) -> Self` — Add `by` (negative to take away) to a counter column: `Topic::replies_count, -3`
- `fn` **reset**`(self: Self, relations: R) -> Counters<M, R>` — Set the counters of has-many relations to their rows' count (`reset_counters`)
- `fn` **touch**`(self: Self) -> Self` — Also set `updated_at` (`touch: true`)
- `fn` **touch_at**`(self: Self, time: Timestamp) -> Self` — Touch with this time instead of the clock (`touch: { time: .. }`)
- `fn` **touch_columns**`(self: Self, columns: C) -> Self` — Also set `updated_at` and these timestamp columns (`touch: :written_on`)
- `fn` **update**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>` — Send the update; returns the rows written

### `CreateDatabase`

- `fn` **collation**`(self: Self, collation: impl Trait) -> Self` — `LC_COLLATE = '..'`
- `fn` **connection_limit**`(self: Self, limit: i32) -> Self` — `CONNECTION LIMIT = n`
- `fn` **ctype**`(self: Self, ctype: impl Trait) -> Self` — `LC_CTYPE = '..'`
- `fn` **encoding**`(self: Self, encoding: impl Trait) -> Self` — `ENCODING = '..'`
- `fn` **locale**`(self: Self, locale: impl Trait) -> Self` — `LOCALE = '..'`
- `fn` **locale_provider**`(self: Self, provider: LocaleProvider) -> Self` — `LOCALE_PROVIDER = '..'`
- `fn` **new**`() -> Self` — The defaults: `ENCODING = 'utf8'` and nothing else
- `fn` **owner**`(self: Self, role: impl Trait) -> Self` — `OWNER = "role"`
- `fn` **sql**`(self: &Self, name: &str) -> String` — The `CREATE DATABASE` statement these options render for `name`
- `fn` **tablespace**`(self: Self, name: impl Trait) -> Self` — `TABLESPACE = "name"`
- `fn` **template**`(self: Self, name: impl Trait) -> Self` — `TEMPLATE = "name"`

### `Current`

- `fn` **after_commit**`(self: &Self, f: F)` — [`Transaction::after_commit`] of the transaction statements run in; with none open the work already…
- `fn` **after_rollback**`(self: &Self, f: F)` — [`Transaction::after_rollback`] of the transaction statements run in; with none open nothing can…
- `fn` **db**`() -> Option<Db>` — The database [`Current::get`] resolves to; in a transaction scope, the pool behind it
- `fn` **get**`() -> Result<Self>` — The executor of the enclosing [`Db::scope`] or transaction block
- `fn` **savepoint**`(self: &Self, name: &str) -> Result<Savepoint>` — [`Transaction::savepoint`] in the transaction statements run in (Rails…
- `fn` **set_rollback_only**`(self: &Self)` — [`Transaction::set_rollback_only`] of the block statements run in; nothing outside one
- `fn` **transaction**`(self: &Self, f: F) -> Result<T, Er>` — [`Transaction::transaction`]: inside a transaction, `f` runs in a savepoint of it (Rails…
- `fn` **transaction_with**`(self: &Self, options: TxOptions, f: F) -> Result<T, Er>` — [`Transaction::transaction_with`]: [`Current::transaction`] with `options`
- `fn` **with_lock**`(self: &Self, record: &M, options: TxOptions, f: F) -> Result<T, Er>` — `Transaction::with_lock` in the transaction statements run in, or in a new one outside it: `f` gets…

### `DatabaseSelector`

- `fn` **after_write**`(self: Self, at: Timestamp) -> Self` — The session after a write request at `at` (Rails `update_last_write_timestamp`)
- `fn` **is_reading_method**`(method: &str) -> bool` — Rails `reading_request?`: whether a request with the HTTP verb `method` only reads (`GET` and…
- `fn` **last_write**`(self: &Self) -> Option<Timestamp>` — The time of the last write, if any (Rails `Session#last_write_timestamp`)
- `fn` **new**`(delay: Duration) -> Self` — A session that has not written, with Rails' `delay:` (2 seconds there)
- `fn` **reads_from_primary**`(self: &Self, now: Timestamp) -> bool` — Rails `read_from_primary?`: a write less than `delay` ago, so the replica may not have it yet
- `fn` **role**`(self: &Self, now: Timestamp, read_request: bool) -> Role` — The role a request runs under: a write request, or a read within the delay of the last write, is…
- `fn` **scope**`(self: &Self, now: Timestamp, read_request: bool) -> Scope` — The [`Scope`] for that role to pass to [`Registry::route`]: `prevent_writes` for every read…

### `DeprecatedAssociations`

- `fn` **backtrace**`(self: Self, on: bool) -> Self` — Set the backtrace flag
- `fn` **mode**`(mode: DeprecationMode) -> Self` — The default (`Warn`, no backtrace) with `mode`

### `DeprecationMode`

- `variant` **Notify** — Hand the typed use to the hooks of `Db::on_deprecated_association` only
- `variant` **Raise** — The statement or load that uses the association fails with `Error::DeprecatedAssociation`
- `variant` **Warn** — Hand the message to the hooks of `Db::on_deprecated_association`, or print it to standard error…

### `Entry`

- `variant` **Built** — A shape that was built and not saved
- `variant` **Stored** — A row the database holds

### `Entry<T>`

- `fn` **stored**`(self: &Self) -> Option<&T>` — The stored row, if this is one

### `Expiry`

- `variant` **At** — `expires_at: 1.minute.from_now`
- `variant` **In** — `expires_in: 1.minute`

### `ExplainBind`

- `fn` **new**`(name: impl Trait, value: Value) -> Self` — A named bind

### `ExplainOptions`

- `fn` **analyze**`(self: Self) -> Self` — `:analyze` runs the statement and reports real times
- `fn` **buffers**`(self: Self) -> Self` — `:buffers`
- `fn` **clause**`(self: &Self, dialect: Dialect) -> String` — The clause that goes before the SQL: `EXPLAIN` or `EXPLAIN (ANALYZE, BUFFERS)` on PostgreSQL…
- `fn` **costs**`(self: Self) -> Self` — `:costs`
- `fn` **json**`(self: Self) -> Self` — `"FORMAT JSON"`
- `fn` **new**`() -> Self` — No options: a plain `EXPLAIN`
- `fn` **settings**`(self: Self) -> Self` — `:settings`
- `fn` **summary**`(self: Self) -> Self` — `:summary`
- `fn` **verbose**`(self: Self) -> Self` — `:verbose`
- `fn` **wal**`(self: Self) -> Self` — `:wal`
- `fn` **word**`(self: Self, word: impl Trait) -> Self` — Any option of PostgreSQL's `EXPLAIN`, as Rails takes a string (`"VERBOSE"`, `"FORMAT JSON"`…
- `fn` **words**`(self: &Self) -> &[String]` — The words, in the order given

### `ExplainRegistry`

- `fn` **finish**`(self: &Self, payload: &ExplainPayload)` — Offer a finished statement: it is kept when collecting, it did not fail, its name is not…
- `fn` **is_collecting**`(self: &Self) -> bool` — Whether statements are being collected
- `fn` **new**`() -> Self` — A registry that is not collecting yet
- `fn` **queries**`(self: &Self) -> Vec<(String, Vec<Value>)>` — The collected `(sql, binds)` pairs, oldest first
- `fn` **reset**`(self: &Self)` — Stop collecting and forget what was collected
- `fn` **set_collect**`(self: &Self, on: bool)` — Switch collecting on or off, keeping what was collected

### `Graph<M, ()>`

- `fn` **create**`(shape: N) -> Self` — A new record: its create shape (a `belongs_to` key or an owner key may be left unset when the graph…
- `fn` **of**`(record: &M) -> Self` — A stored record without changes of its own (Rails `post.save` after building children)
- `fn` **update**`(changes: impl Trait) -> Self` — A stored record with changes: `Graph::update(post.change().set(Post::title, "x"))`

### `Graph<M, K>`


#### `impl where M: Keyed + Writable`

- **belongs_to**`(self: Self, _relation: R, parent: G) -> Graph<M, (Belongs<R, G::Child>, K)>`
- **belongs_to_both**`(self: Self, _first: R1, _second: R2, parent: G) -> Graph<M, (BelongsBoth<R1, R2, G::Child>, K)>`
- **belongs_to_morph**`(self: Self, _field: F, parent: G) -> Graph<M, (BelongsMorph<F, G::Child, T>, K)>`
- **habtm**`(self: Self, _relation: R, child: G) -> Graph<M, (HabtmKid<R, G::Child>, K)>`
- **habtm_loaded**`(self: Self, _relation: R, child: G) -> Graph<M, (HabtmKid<R, G::Child>, K)>`
- **has_many**`(self: Self, _relation: R, child: G) -> Graph<M, (Has<R, G::Child>, K)>`
- **has_one**`(self: Self, _relation: R, child: G) -> Graph<M, (Has<R, G::Child>, K)>`
- **index_errors**`(self: Self) -> Self`
- **mark_for_destruction**`(self: Self) -> Self`
- **nested**`(self: Self, _relation: R, params: N) -> Graph<M, (Nested<R>, K)>`
- **nested_morph**`(self: Self, field: F, params: T::Params) -> Graph<M, (BelongsMorph<F, Graph<T, ()>, T>, K)>`
- **saved_into**`(self: Self, sibling: &Sibling<M>) -> Self`
- **set**`(self: Self, _column: C, value: V) -> Self`
- **set_ids**`(self: Self, _relation: R, ids: I) -> Graph<M, (SetIds<R>, K)>`
- **skip_validation**`(self: Self) -> Self`
- **through**`(self: Self, _relation: R, child: G) -> Graph<M, (Through<R, G::Child>, K)>`
- **through_one**`(self: Self, _relation: R, child: G, join: J) -> Graph<M, (Through<R, G::Child>, K)>`
- **through_parent**`(self: Self, _relation: R, target: G) -> Graph<M, (Belongs<R::JoinRel, Graph<R::Join, (R::Via::Kid, ())>>, K)>`
- **through_with**`(self: Self, _relation: R, child: G, join: J) -> Graph<M, (Through<R, G::Child>, K)>`

#### `impl where M: Keyed + Writable, K: Kids<M>`

- **assigned_link**`(self: &Self, relation: R) -> Vec<(&str, Option<Bind>)>`
- **assigned_morph**`(self: &Self, _field: F) -> Vec<(&str, Option<Bind>)>`
- **association_changed**`(self: &Self, relation: R) -> bool`
- **attached**`(self: &Self, _relation: R) -> usize`
- **detach**`(self: Self, _relation: R, shape: N) -> Self`
- **ids**`(self: &Self, _relation: R) -> Vec<R::Target::Key>`
- **includes**`(self: &Self, _relation: R, record: &R::Target) -> bool`
- **inverse_loaded**`(self: &Self, relation: R) -> bool`
- **inverse_size**`(self: &Self, relation: R) -> usize`
- **load_target**`(self: &Self, relation: R) -> Run<impl Trait, AnyExec>`
- **morph_target**`(self: &Self, _field: F) -> Option<Attached<T>>`
- **save**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>`
- **save_ref**`(self: &Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>`
- **save_saved**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>`
- **targets**`(self: &Self, _relation: R) -> Vec<Attached<R::Target>>`
- **through_targets**`(self: &Self, _relation: R) -> Vec<Attached<R::Target>>`
- **validate**`(self: &Self) -> Result<(), ValidationErrors>`
- **validate_absence_of**`(self: &Self, relation: R) -> Result<(), ValidationErrors>`
- **validate_presence_of**`(self: &Self, relation: R) -> Result<(), ValidationErrors>`

### `InQuery`

- `fn` **in_query**`(self: Self, query: Q) -> Cond<Self::Scope>` — `self IN (select)`; the select returns one expression of this type
- `fn` **not_in_query**`(self: Self, query: Q) -> Cond<Self::Scope>` — `self NOT IN (select)`

### `InstantiationEvent`

- `fn` **model**`(self: &Self) -> &str` — The model's name (Rails `class_name`)
- `fn` **record_count**`(self: &Self) -> usize` — The rows instantiated (Rails `record_count`): an eager load that joins counts every joined row, not…

### `Isolation`

- `variant` **ReadCommitted** — `READ COMMITTED`: each statement sees what was committed before it began
- `variant` **ReadUncommitted** — PostgreSQL runs it as `ReadCommitted`, as the standard allows
- `variant` **RepeatableRead** — `REPEATABLE READ`: the transaction sees one snapshot
- `variant` **Serializable** — `SERIALIZABLE`: transactions behave as if they ran one after another
- `fn` **sql**`(self: Self) -> &str` — The SQL spelling: `READ COMMITTED`

### `JoinHooks`

- `fn` **after_destroy**`(self: &Self) -> Result<()>` — Run after the association took `self` out of the join

### `JournalMode`

- `variant` **Delete** — Roll back by deleting the journal file
- `variant` **Memory** — Keep the journal in memory
- `variant` **Off** — No rollback journal
- `variant` **Persist** — Roll back by zeroing the journal header and keeping the file
- `variant` **Truncate** — Roll back by truncating the journal file to zero length
- `variant` **Wal** — Write-ahead log: readers do not block the writer (the default for file databases)

### `Keyset<M, C>`

- `fn` **by**`(terms: T) -> Self` — An order over one to four terms, which must include every column of the primary key (put it last…
- `fn` **by_unique**`(terms: T) -> Self` — An order whose last term is a unique column other than the primary key (one with a unique index)

### `KeysetQuery<M, S, L, C>`

- `fn` **after**`(self: Self, cursor: impl Trait) -> Self` — Only the rows strictly after this cursor
- `fn` **all**`(self: Self) -> Run<impl Trait, AnyExec>` — The rows after the cursor, in order, without a next cursor
- `fn` **into_query**`(self: Self) -> Query<M, S, L>` — The ordinary query this stands for
- `fn` **limit**`(self: Self, n: u64) -> Self` — At most `n` rows (`page` reads one more to know whether a next page exists)
- `fn` **page**`(self: Self, cursor_of: impl Trait) -> Run<impl Trait, AnyExec>` — One page: the rows and the cursor of the next page

### `Loaded<T>`

- `fn` **any**`(self: &Self) -> bool` — Whether there is a row (Rails `any?`)
- `fn` **any_of**`(self: &Self, f: impl Trait) -> bool` — Whether a row satisfies `f` (Rails `any? { }`)
- `fn` **exactly_one**`(self: &Self) -> bool` — Whether there is exactly one row (Rails `one?`)
- `fn` **has_none**`(self: &Self) -> bool` — Whether there are no rows (Rails `none?`)
- `fn` **ids**`(self: &Self) -> Vec<T::Model::Key>` — The key of every loaded row, in row order (Rails `ids` on a loaded relation)
- `fn` **in_batches**`(self: &Self, of: u64) -> Option<LoadedBatches<T>>` — Slice the loaded rows into batches with no statement (Rails: `in_batches` on a loaded relation)
- `fn` **into_records**`(self: Self) -> Vec<T>` — Take the rows out, leaving the handle reset
- `fn` **is_empty**`(self: &Self) -> bool` — Whether there are no rows
- `fn` **loaded**`(self: &Self) -> bool` — Whether the rows are loaded (Rails `loaded?`)
- `fn` **many**`(self: &Self) -> bool` — Whether there are two or more rows (Rails `many?`)
- `fn` **many_of**`(self: &Self, f: impl Trait) -> bool` — Whether more than one row satisfies `f` (Rails `many? { }`)
- `fn` **none_of**`(self: &Self, f: impl Trait) -> bool` — Whether no row satisfies `f` (Rails `none? { }`)
- `fn` **one_of**`(self: &Self, f: impl Trait) -> bool` — Whether exactly one row satisfies `f` (Rails `one? { }`)
- `fn` **pick**`(self: &Self, columns: C) -> Result<Option<C::Values>>` — The value of a column, or of a tuple of columns, in the first loaded row (Rails `pick`); `None` for…
- `fn` **pluck**`(self: &Self, columns: C) -> Result<Vec<C::Values>>` — The value of a column, or of a tuple of columns, in every loaded row, in row order (Rails `pluck`…
- `fn` **records**`(self: &Self) -> &[T]` — The rows (Rails `records` / `to_a`); empty after `reset`
- `fn` **reload**`(self: &mut Self) -> Run<impl Trait>` — Forget the rows and read the query again (Rails `reload`): the same handle, with the rows there are…
- `fn` **reset**`(self: &mut Self)` — Forget the rows (Rails `reset`)
- `fn` **size**`(self: &Self) -> usize` — Row count, no statement
- `fn` **sole**`(self: &Self) -> Result<&T>` — The only loaded row (Rails `sole` on a loaded relation)

### `Loading<T>`

- `fn` **get**`(self: &mut Self) -> Result<&T>` — The rows, waiting for the query if it has not finished (Rails `to_a`)
- `fn` **is_async**`(self: &Self) -> bool` — Whether the query ran, or will run, as an asynchronous one (Rails' event payload `async`): not…
- `fn` **is_background**`(self: &Self) -> bool` — Whether the query runs in the background rather than on first read
- `fn` **is_scheduled**`(self: &Self) -> bool` — Whether the rows have not been read yet (Rails `scheduled?`): true from the call to `load_async`…
- `fn` **loaded**`(self: &Self) -> bool` — Whether the rows are, or will be, there (Rails `loaded?`): true after `load_async`, false after…
- `fn` **reset**`(self: &mut Self)` — Forget the query and any rows (Rails `reset`): a running query is cancelled
- `fn` **then**`(self: Self, f: impl Trait) -> Loading<U>` — Rails `Promise#then`: a handle for `f` applied to the result once it is there
- `fn` **wait**`(self: Self) -> Result<T>` — The rows, consuming the handle

### `Loading<Vec<M>>`

- `fn` **pluck**`(self: &mut Self, column: C) -> Result<Vec<C::Null::Wrap>>` — The value of `column` in every row (Rails `pluck` on a relation that `load_async` loaded): waits…

### `Loading<Vec<T>>`

- `fn` **is_empty**`(self: &mut Self) -> Result<bool>` — Whether there are no rows (Rails `empty?` on a loaded relation)
- `fn` **size**`(self: &mut Self) -> Result<usize>` — How many rows (Rails `size` on a loaded relation): the query's own, no `COUNT`

### `LocaleProvider`

- `variant` **Builtin** — `builtin` (PostgreSQL 17)
- `variant` **Icu** — `icu`
- `variant` **Libc** — `libc`

### `Locked<M, S, L>`

- `fn` **all**`(self: Self) -> Run<impl Trait, Locking>` — The matching rows, locked
- `fn` **find**`(self: Self, key: impl Trait) -> Run<impl Trait, Locking>` — The row with this key, locked, or `Error::NotFound`
- `fn` **first**`(self: Self) -> Run<impl Trait, Locking>` — The first row, locked; primary-key order when the query has none
- `fn` **locked**`(self: &Self) -> bool` — Whether the query carries a row lock (Rails `locked?`)
- `fn` **merge**`(self: Self, other: Query<M, S2, L2>) -> Locked<M, S, L::Out>` — Merge another query into this locked one; the lock stays (Rails `lock.merge(..)`)
- `fn` **nowait**`(self: Self) -> Self` — `NOWAIT`: fail at once instead of waiting for a held row
- `fn` **one**`(self: Self) -> Run<impl Trait, Locking>` — Exactly one row, locked
- `fn` **skip_locked**`(self: Self) -> Self` — `SKIP LOCKED`: leave out rows another transaction holds
- `fn` **to_sql**`(self: &Self, dialect: Dialect) -> Result<String>` — The SQL this locked query sends
- `fn` **to_sql_with_binds**`(self: &Self, dialect: Dialect) -> Result<(String, Vec<Value>)>` — The SQL this locked query sends, with the values bound to its placeholders
- `fn` **unlocked**`(self: Self) -> Query<M, S, L>` — The query without its lock (Rails `lock(false)`)

### `Member`

- `variant` **New** — A record about to be written: the columns it will be written with
- `variant` **Stored** — A stored row

### `Member<T>`

- `fn` **stored**`(self: &Self) -> Option<&T>` — The stored row, when there is one

### `MessageVerifier`

- `fn` **generate**`(self: &Self, value: &T, purpose: Option<&str>, expires_at: Option<Timestamp>) -> Result<String>` — `generate(value, purpose:, expires_at:)`
- `fn` **new**`(secret: impl Trait) -> Result<Self>` — A verifier signing with `secret`
- `fn` **on_rotation**`(self: Self, callback: impl Trait) -> Self` — `on_rotation: -> { .. }`: called whenever a token verified only under a rotated secret
- `fn` **rotate**`(self: Self, secret: impl Trait) -> Result<Self>` — `rotate(secret)`: also accept tokens an older `secret` signed
- `fn` **verified**`(self: &Self, token: &str, purpose: Option<&str>, now: Timestamp, on_rotation: Option<&dyn Fn + Send + Sync>) -> Option<T>` — `verified(token, purpose:)` at `now`: the message, or `None` for any rejection
- `fn` **verify**`(self: &Self, token: &str, purpose: Option<&str>, now: Timestamp, on_rotation: Option<&dyn Fn + Send + Sync>) -> Result<T>` — `verify(token, purpose:)` at `now`: the message, or `Error::InvalidSignature` naming the reason…

### `MessageVerifiers`

- `fn` **default_signed_id_verifier**`(self: &Self) -> Option<Arc<MessageVerifier>>` — `ActiveRecord::Base.signed_id_verifier`: the verifier every model without its own uses
- `fn` **for_model**`(self: Self, verifier: MessageVerifier) -> Self` — `Model.signed_id_verifier = v` for one model
- `fn` **install**`(self: Self)` — `ActiveRecord.message_verifiers = ..`: make these the verifiers of the whole process, used wherever…
- `fn` **new**`(root: impl Trait) -> Result<Self>` — Verifiers for signed ids and generated tokens, each keyed by HMAC(root, name) so a signed id can…
- `fn` **none**`() -> Self` — No verifiers
- `fn` **signed_id_for**`(self: &Self) -> Result<Arc<MessageVerifier>>` — `Model.signed_id_verifier`: the model's own verifier, else its base model's, else the default…
- `fn` **signed_id_verifier**`(self: Self, verifier: MessageVerifier) -> Self` — `ActiveRecord::Base.signed_id_verifier = v`: the verifier signed ids use
- `fn` **token_verifier**`(self: Self, verifier: MessageVerifier) -> Self` — `ActiveRecord::Base.generated_token_verifier = v`

### `NestedError<R>`

- `fn` **attribute**`(self: &Self) -> &str` — The name the owner files it under: `tuning_pegs[1].pitch`, or `pet.name`
- `fn` **base**`(self: &Self) -> &R::Source` — The owner the failure is about (Rails `error.base`)
- `fn` **class_name**`(self: &Self) -> &str` — The class Rails answers for this object
- `fn` **index**`(self: &Self) -> Option<usize>` — The position among the relation's children when the errors are indexed
- `fn` **inner_error**`(self: &Self) -> InnerError` — The child's own failure
- `fn` **kind**`(self: &Self) -> &ErrorKind` — What broke (Rails `error.type`)
- `fn` **message**`(self: &Self) -> &str` — The message

### `NewValues<T>`

- `fn` **get**`(self: &Self, _column: C) -> Option<C::Type>` — The value the new record has in `column`; `None` when it sets none, or NULL
- `fn` **of**`(values: &[(&str, Bind)]) -> Self` — The values a write will send

### `On`

- `fn` **connected_to**`(self: &Self, role: Role, shard: ShardKey) -> Scope` — Switch role and shard at once (`connected_to(role:, shard:)`)
- `fn` **preventing_writes**`(self: &Self, prevent: bool) -> Scope` — Set `preventing_writes` regardless of role
- `fn` **prohibit_shard_swapping**`(self: &Self) -> Scope` — From here on a shard swap on these bases is `Error::Configuration` when the scope is routed (Rails…
- `fn` **role**`(self: &Self, role: Role) -> Scope` — Switch to `role`
- `fn` **role_preventing**`(self: &Self, role: Role, prevent: bool) -> Scope` — Switch to `role` with an explicit `preventing_writes` (`connected_to(role:, prevent_writes:)`)
- `fn` **shard**`(self: &Self, shard: ShardKey) -> Scope` — Switch to `shard`

### `Operation`

- `variant` **Delete** — `DELETE`
- `variant` **Insert** — `INSERT`
- `variant` **Other** — Anything else: DDL, pragmas, `COPY`
- `variant` **Select** — `SELECT` (and `WITH`)
- `variant` **Transaction** — `BEGIN`, `COMMIT`, `ROLLBACK` and the savepoint statements
- `variant` **Update** — `UPDATE`

### `Owner`

- `variant` **New** — The owner has no row yet
- `variant` **Stored** — A stored owner

### `Owner<S>`

- `fn` **stored**`(self: &Self) -> Option<&S>` — The stored row, when there is one

### `Part<M>`

- `fn` **new**`(_column: C, value: impl Trait) -> Self` — Write `value` to `column`
- `fn` **null**`(_column: C) -> Self` — Write NULL to a nullable `column`
- `fn` **opt**`(column: C, value: Option<C::Type>) -> Self` — Write the value, or NULL for `None`, to a nullable `column`

### `Partial<M>`

- `fn` **attribute_names**`(self: &Self) -> Vec<&str>` — The selected columns, in select order (Rails `attributes.keys`)
- `fn` **full_inspect**`(self: &Self) -> String` — Rails' `full_inspect`: every selected column, in select order
- `fn` **get**`(self: &Self, _column: C) -> Result<C::Null::Wrap>` — The value of a selected column, at the column's own type (`Option<T>` for a nullable column)
- `fn` **has**`(self: &Self, _column: C) -> bool` — Rails `has_attribute?`: was the column selected?
- `fn` **inspect**`(self: &Self) -> String` — Rails' `inspect` of a partially loaded record: the attributes [`Model::attributes_for_inspect`]…
- `fn` **instantiate**`(row: R) -> Self` — Rails `Model.instantiate(attributes)`: a record built from a row's values with no query, carrying…
- `fn` **is_empty**`(self: &Self) -> bool` — True when no column was selected
- `fn` **len**`(self: &Self) -> usize` — How many columns the row carries (Rails `attributes.size`)
- `fn` **present**`(self: &Self, column: C) -> bool` — Rails `attribute_present?` on a partial record: false for NULL, an empty value and a column the…
- `fn` **pretty_print**`(self: &Self) -> String` — Ruby's `PP.pp` of the record (see [`Model::pretty_print`])
- `fn` **read**`(self: &Self, _column: C) -> Option<C::Type>` — Rails `read_attribute` on a partial record: the value of a selected column; a column the query did…
- `fn` **related**`(self: &Self, _relation: R) -> Result<R::Card::Rows>` — The rows a relation reaches from the selected columns (Rails `Client.select(:id).first.firm`), read…
- `fn` **set**`(self: &mut Self, _column: C, value: C::Type)` — Rails `write_attribute` on a partial record: store `value` for the column, whether or not the query…

### `Point`

- `variant` **AfterCommit** — Runs once the surrounding transaction has committed (`after_commit`)
- `variant` **AfterCreate** — Runs after the insert, inside the transaction (`after_create`)
- `variant` **AfterDestroy** — Runs after the row is deleted, inside the transaction (`after_destroy`)
- `variant` **AfterFind** — Runs after a row is read from the database (`after_find`), not for a record built with `new`
- `variant` **AfterInitialize** — Runs when a record is built, by `new` or by loading a row (`after_initialize`)
- `variant` **AfterRollback** — Runs when the surrounding transaction rolls back (`after_rollback`)
- `variant` **AfterSave** — Runs after an insert or an update, inside the transaction (`after_save`)
- `variant` **AfterTouch** — Runs after `touch` stamps the record (`after_touch`)
- `variant` **AfterUpdate** — Runs after the update, inside the transaction (`after_update`)
- `variant` **AfterValidation** — Runs once validations passed (`after_validation`)
- `variant` **AroundCreate** — Wraps the insert only; it must yield for the row to be written (`around_create`)
- `variant` **AroundDestroy** — Wraps the delete; it must yield for the row to be removed (`around_destroy`)
- `variant` **AroundSave** — Wraps the insert or update; it must yield for the write to happen (`around_save`)
- `variant` **AroundUpdate** — Wraps the update only; it must yield for the row to be written (`around_update`)
- `variant` **BeforeCommit** — Runs just before the surrounding transaction commits (`before_commit`)
- `variant` **BeforeCreate** — Runs before an insert only (`before_create`)
- `variant` **BeforeDestroy** — Runs before the row is deleted; returning an error aborts it (`before_destroy`)
- `variant` **BeforeSave** — Runs before an insert or an update; returning an error aborts the write (`before_save`)
- `variant` **BeforeUpdate** — Runs before an update only (`before_update`)
- `variant` **BeforeValidation** — Runs before validations on every `save`, and can stop the write (`before_validation`)
- `variant` **Validate** — The validation step itself: the model's validators run here (`validate`)

### `PreventWrites<E>`

- `fn` **allowing_writes**`(self: &Self) -> &E` — Rails `while_preventing_writes(false) { .. }` nested in a `while_preventing_writes` block: the…

### `Protection`

- `variant` **ReadOnly** — The database refuses every write
- `variant` **Sandbox** — Rows and tables can be changed; the transaction is rolled back at the end

### `QueryCacheSetting`

- `variant` **Default** — `query_cache: nil` (or absent): [`DEFAULT_CAPACITY`] statements
- `variant` **Disabled** — `query_cache: false`: the pool's cache is not used
- `variant` **Size** — `query_cache: 42`: at most this many statements
- `variant` **Unlimited** — `query_cache: "unlimited"` (or any non-integer, non-false value): no size limit

### `ReadAsAttribute`

- `fn` **read_as**`(self: Self, _column: C) -> ReadAs<Self, C>` — Read this expression as the attribute `column` of the row

### `Readonly<T>`

- `fn` **attribute**`(self: &Self, column: C) -> Option<C::Type>` — The value a column holds, at its Rust type; `None` for `NULL`
- `fn` **into_writable**`(self: Self) -> T` — The row as a plain, writable value: `readonly(false)` applied after the fact (not Rails `dup`…
- `fn` **related**`(self: &Self, relation: R) -> R::Card::RowsOf` — A query over the rows a relation reaches from this record (`Record::related`)
- `fn` **related_unscoped**`(self: &Self, relation: R) -> R::Card::RowsOf` — [`Self::related`] without the target's default scope

### `ReadonlyQuery<M, S, L>`

- `fn` **all**`(self: Self) -> Run<impl Trait, AnyExec>` — The matching rows, readonly
- `fn` **find**`(self: Self, key: impl Trait) -> Run<impl Trait, AnyExec>` — The row with this key, readonly, or `Error::NotFound`
- `fn` **first**`(self: Self) -> Run<impl Trait, AnyExec>` — The first row, readonly; primary-key order when the query has none
- `fn` **last**`(self: Self) -> Run<impl Trait, AnyExec>` — The last row, readonly
- `fn` **merge**`(self: Self, other: O) -> ReadonlyQuery<M, S, O::Loads>` — [`Query::merge`] into this one; the rows stay readonly
- `fn` **one**`(self: Self) -> Run<impl Trait, AnyExec>` — Exactly one row, readonly
- `fn` **readonly_value**`(self: &Self) -> Option<bool>` — Rails `readonly_value`: `Some(true)`
- `fn` **to_sql**`(self: &Self, dialect: Dialect) -> Result<String>` — The statement the query sends; a readonly query sends the plain `SELECT`
- `fn` **writable**`(self: Self) -> Query<M, S, L>` — Rails `readonly(false)`: the rows are plain again

### `Registry`


#### `impl`

- **abstract_class**`(self: &Self, base: Base) -> bool`
- **application_record_class**`(self: &Self, base: Base) -> bool`
- **connect**`(self: Self, base: Base, shard: ShardKey, db: Db) -> Self`
- **connect_named**`(self: Self, base: Base, shard: ShardKey, role: &str, db: Db) -> Self`
- **connect_writing_only**`(self: Self, base: Base, shard: ShardKey, db: Db) -> Self`
- **connected**`(self: &Self, base: Base, shard: ShardKey) -> bool`
- **connection_specification_name**`(self: &Self, base: Base) -> Base`
- **default_shard**`(self: &Self, base: Base) -> ShardKey`
- **disconnect_all**`(self: &Self) -> usize`
- **new**`() -> Self`
- **on_connect**`(self: Self, hook: impl Trait) -> Self`
- **pool_ids**`(self: &Self, role: Option<Role>) -> Vec<u64>`
- **pools**`(self: &Self) -> Vec<&Db>`
- **primary_abstract_class**`(self: Self, base: Base) -> Result<Self>`
- **primary_class**`(self: &Self, base: Base) -> bool`
- **reading_role**`(self: &Self) -> Role`
- **remove_connection_pool**`(self: Self, base: Base, shard: ShardKey) -> Self`
- **retrieve_connection_pool**`(self: &Self, base: Base, shard: ShardKey) -> Option<&Db>`
- **route**`(self: &Self, base: Base, scope: &Scope) -> Result<Routed>`
- **route_all_shards**`(self: &Self, base: Base, scope: &Scope) -> Result<Vec<Routed>>`
- **setup_shared_connection_pool**`(self: &Self) -> Result<()>`
- **shard_keys**`(self: &Self, base: Base) -> Vec<ShardKey>`
- **sharded**`(self: &Self, base: Base) -> bool`
- **shards**`(self: &Self, base: Base) -> Vec<ShardKey>`
- **with_config**`(self: Self, base: Base, shard: ShardKey, role: Role, config: RoleConfig) -> Self`
- **with_default_roles**`(self: Self, writing: Role, reading: Role) -> Self`
- **with_default_shard**`(self: Self, base: Base, shard: ShardKey) -> Self`
- **writing_role**`(self: &Self) -> Role`

### `Resolver<C>`

- `fn` **context**`(self: &Self) -> &C` — The context (Rails `resolver.context`)
- `fn` **delay**`(self: Self, delay: Duration) -> Self` — Rails `delay:`
- `fn` **new**`(context: C) -> Self` — A resolver with Rails' default delay
- `fn` **read**`(self: &Self, now: Timestamp) -> Scope` — Rails `resolver.read { .. }`: the scope of a read request (the replica when the last write is older…
- `fn` **update_context**`(self: &mut Self, response: &mut Map<String, Value>)` — Rails `resolver.update_context(response)`
- `fn` **write**`(self: &mut Self, now: Timestamp, body: F) -> T` — Rails `resolver.write { .. }`: run `body` with the writing scope (writes allowed), then record the…

### `Retry`

- `fn` **backoff**`(self: Self, base: Duration, max: Duration) -> Self` — Wait a random time up to `base * 2^attempt` (at most `max`) between attempts (full jitter)
- `fn` **deadline**`(self: Self, d: Duration) -> Self` — A time budget for the whole retry sequence (Rails `retry_deadline`): once this much time has passed…
- `fn` **times**`(n: u32) -> Self` — `n` more attempts after the first

### `Routed`

- `fn` **base**`(self: &Self) -> Base` — The base this executor was resolved for
- `fn` **db**`(self: &Self) -> &Db` — The `Db` under it (its writing side)
- `fn` **db_config**`(self: &Self, registry: &Registry) -> Option<RoleConfig>` — The configuration this role was registered with ([`Registry::with_config`])
- `fn` **is_preventing_writes**`(self: &Self) -> bool` — Whether a write sent through this executor is refused: a reading role or a `preventing_writes`…
- `fn` **label**`(self: &Self) -> String` — `base:shard:role`, what Rails shows as `connection_pool.db_config.name`
- `fn` **pool_id**`(self: &Self) -> u64` — The identity of the pool this executor sends to ([`Db::pool_id`] for its role)
- `fn` **role**`(self: &Self) -> Role` — The role it resolved to
- `fn` **scope**`(self: &Self, fut: F) -> impl Trait` — Run `fut` with this executor as the one statements use when none is named (`Current`), as…
- `fn` **shard**`(self: &Self) -> ShardKey` — The shard it resolved to
- `fn` **transaction**`(self: &Self, f: F) -> Result<T, Er>` — Rails `connected_to(role: :reading) { Model.transaction { .. } }`: a transaction on the role's pool…

### `Run<F, AnyExec>`

- `fn` **on**`(self: Self, on: &E) -> Run<On<F>>` — Run on `on` instead of the executor in scope

### `Run<F, Locking>`

- `fn` **on**`(self: Self, on: &E) -> Run<On<F>, Locking>` — Run on `on` instead of the executor in scope; `on` must be able to take row locks

### `Run<F, PrimaryOnly<W>>`

- `fn` **on**`(self: Self, on: &E) -> Run<On<F>, PrimaryOnly<W>>` — Run on `on` instead of the executor in scope

### `Scope`

- `fn` **connected_to**`(self: &Self, role: Role, shard: ShardKey) -> Self` — Every base switches role and shard at once (Rails `ActiveRecord::Base.connected_to(role:, shard:)`)
- `fn` **new**`() -> Self` — No swap: every base is writing, on the default shard
- `fn` **on**`(self: &Self, bases: &[Base]) -> On` — Only `bases` swap (Rails `PrimaryBase.connected_to` and `connected_to_many([..])`)
- `fn` **preventing_writes**`(self: &Self, prevent: bool) -> Self` — Every base gets an explicit `preventing_writes` (Rails `connected_to(prevent_writes:)`)
- `fn` **prohibit_shard_swapping**`(self: &Self) -> Self` — No base may switch shards from here on (Rails `ActiveRecord::Base.prohibit_shard_swapping`); see…
- `fn` **role**`(self: &Self, role: Role) -> Self` — Every base switches to `role` (Rails `ActiveRecord::Base.connected_to(role:)`)
- `fn` **role_preventing**`(self: &Self, role: Role, prevent: bool) -> Self` — Every base switches to `role` with an explicit `preventing_writes` (Rails…
- `fn` **shard**`(self: &Self, shard: ShardKey) -> Self` — Every base switches to `shard`
- `fn` **shard_swapping_prohibited**`(self: &Self, base: Base) -> bool` — Rails `Base.shard_swapping_prohibited?` for `base` under this scope

### `Scoped<M, S, L>`

- `fn` **all**`(self: &Self) -> Query<M, S, L>` — The relation inside the block (Rails `Model.all`): start any finder from it
- `fn` **apply**`(self: &Self, query: Query<M, S2, L2>) -> Query<M, S2, L2>` — An association read made inside the block: the scope is merged into it only when it applies to all…
- `fn` **delete**`(self: &Self, record: &M) -> Run<impl Trait, AnyExec>` — Rails `record.delete` inside the block: one `DELETE`, with the scope in it when it applies to all…
- `fn` **reload**`(self: &Self, record: &M) -> Run<impl Trait, AnyExec>` — Rails `record.reload` inside the block: the scope is part of the read only when it applies to all…
- `fn` **scoping**`(self: &Self, inner: Query<M, S2, L2>) -> Scoped<M, S, L::Out>` — A nested `inner.scoping`: `inner` merged over this scope, so conditions add up and a `limit`…
- `fn` **scoping_with**`(self: &Self, inner: Query<M, S2, L2>, all_queries: bool) -> Result<Scoped<M, S, L::Out>>` — A nested `inner.scoping(all_queries: ..)`
- `fn` **unscoped**`(self: &Self) -> Query<M>` — The model without any scope (Rails `Model.unscoped`): what a finder sees inside…

### `SelectorContext`

- `fn` **last_write**`(self: &Self) -> Timestamp` — The time of the last write; the epoch when there was none (Rails `Time.at(0)`)
- `fn` **save**`(self: &mut Self, _response: &mut Map<String, Value>)` — Rails `context.save(response)`: copy what the session learned into the response
- `fn` **update_last_write**`(self: &mut Self, now: Timestamp)` — Record a write at `now`

### `Session<S>`

- `fn` **new**`(store: S) -> Self` — A session over `store`
- `fn` **store**`(self: &Self) -> &S` — The store (Rails `session.session`)

### `SessionStore`

- `fn` **last_write**`(self: &Self) -> Option<i64>` — The stored timestamp in milliseconds since the epoch, if any
- `fn` **set_last_write**`(self: &mut Self, millis: i64)` — Store it

### `ShardKey`

- `fn` **as_int**`(self: &Self) -> Option<i64>` — The number of an integer key
- `fn` **int**`(n: i64) -> Self` — An integer shard key (Rails `connects_to shards: { 0 => .., 1 => .. }`): its decimal text, interned…

### `ShardSelector<F>`

- `fn` **call**`(self: &Self, app: impl Trait) -> R` — Rails `middleware.call(env)`: run `app` under the request's scope and hand back what it returns
- `fn` **lock**`(self: Self, lock: bool) -> Self` — Rails `lock: false`: the request may swap shards itself
- `fn` **new**`(resolver: F) -> Self` — A selector whose `resolver` picks the shard of a request
- `fn` **on**`(self: Self, bases: &[Base]) -> Self` — Rails `class_name:`: only these bases switch shard; [`Base::ROOT`], Rails' default, is all of them
- `fn` **scope**`(self: &Self) -> Scope` — The scope the request runs under

### `Shared<T>`

- `fn` **new**`(new: N) -> Self` — A new record, not written yet

### `Sibling<T>`

- `fn` **get**`(self: &Self) -> Option<&T>` — The saved record, once the attachment that saves it has run
- `fn` **new**`() -> Self` — A sibling that holds nothing yet

### `Signing`

- `fn` **expires_at**`(self: Self, time: Timestamp) -> Self` — `expires_at: time`
- `fn` **expires_in**`(self: Self, duration: Duration) -> Self` — `expires_in: duration`
- `fn` **new**`() -> Self` — No purpose, no expiry
- `fn` **on_rotation**`(self: Self, callback: impl Trait) -> Self` — `on_rotation: -> { .. }`: called when the token only verified under a rotated secret
- `fn` **purpose**`(self: Self) -> Self` — `purpose: :v1`

### `StatementEvent`


#### `impl`

- **allow_retry**`(self: &Self) -> bool`
- **bind_names**`(self: &Self) -> Vec<Option<String>>`
- **binds**`(self: &Self) -> &[Value]`
- **cached**`(self: &Self) -> bool`
- **connection_pool**`(self: &Self) -> u64`
- **dialect**`(self: &Self) -> Dialect`
- **elapsed**`(self: &Self) -> Duration`
- **error**`(self: &Self) -> Option<&Error>`
- **is_async**`(self: &Self) -> bool`
- **is_schema**`(self: &Self) -> bool`
- **is_transaction_control**`(self: &Self) -> bool`
- **kind**`(self: &Self) -> Option<StatementKind>`
- **lock_wait**`(self: &Self) -> Option<Duration>`
- **log_line**`(self: &Self) -> Option<String>`
- **loggable_binds**`(self: &Self) -> String`
- **loggable_binds_hiding**`(self: &Self, hide: impl Trait) -> String`
- **loggable_sql**`(self: &Self) -> Cow<str>`
- **name**`(self: &Self) -> Option<String>`
- **operation**`(self: &Self) -> Operation`
- **rows_affected**`(self: &Self) -> Option<u64>`
- **rows_returned**`(self: &Self) -> Option<u64>`
- **source**`(self: &Self) -> Option<&Location>`
- **sql**`(self: &Self) -> &str`
- **transaction**`(self: &Self) -> Option<u64>`
- **type_casted_binds**`(self: &Self) -> Vec<Value>`

### `StrictLoadingEvent`

- `fn` **association**`(self: &Self) -> &str` — The association it read (Rails `reflection.name`)
- `fn` **message**`(self: &Self) -> String` — The text Rails logs for it (`StrictLoadingViolationError#message`): "`Developer` is marked for…
- `fn` **owner**`(self: &Self) -> &str` — The model whose row was strict (Rails `owner`)
- `fn` **target**`(self: &Self) -> &str` — The model the association reaches

### `Synchronous`

- `variant` **Extra** — `Full`, and also sync the directory holding the journal
- `variant` **Full** — SQLite's own default
- `variant` **Normal** — With WAL, a power loss can lose the last commits but never corrupts (the default for file…
- `variant` **Off** — Hand writes to the operating system and carry on

### `TableAlias`

- `fn` **col**`(column: C) -> Expr<Self, C::Type, C::Null>` — A column of the model, read from the aliased table: `Manager::col(Employee::name)` is…

### `TransactionEvent`

- `variant` **Finished** — The transaction ended (Rails `transaction.active_record`)
- `variant` **Started** — The transaction materialized (Rails `start_transaction.active_record`)

### `TransactionKind`

- `variant` **Real** — The `BEGIN`
- `variant` **Savepoint** — A `SAVEPOINT` inside it

### `TransactionOutcome`

- `variant` **Commit** — It committed (a savepoint was released)
- `variant` **Incomplete** — The end could not be completed (the `COMMIT` or `ROLLBACK` failed, or the handle was dropped half…
- `variant` **Restart** — A nested block that restarts its parent rolled back: the parent's work so far was undone and the…
- `variant` **Rollback** — It rolled back

### `TxOptions`

- `fn` **deferrable**`(self: Self) -> Self` — `DEFERRABLE` (PostgreSQL, with `Serializable` and `read_only`; `Error::Unsupported` on SQLite)
- `fn` **deferred**`(self: Self) -> Self` — Start a SQLite transaction with a plain `BEGIN` (Rails' deferred default): the write lock is taken…
- `fn` **eager**`(self: Self) -> Self` — Send `BEGIN` now, and `SAVEPOINT` when a nested block opens (Rails `disable_lazy_transactions!`)
- `fn` **immediate**`(self: Self) -> Self` — Take the write lock at `BEGIN`
- `fn` **isolation**`(self: Self, level: Isolation) -> Self` — The isolation level (PostgreSQL)
- `fn` **joinable**`(self: Self, joinable: bool) -> Self` — Rails `joinable: false`: the transaction, or the savepoint a nested block opens, is not joinable…
- `fn` **lazy**`(self: Self) -> Self` — Send `BEGIN` with the first statement, and nothing at all for a block that runs none (Rails' lazy…
- `fn` **lock_for_share**`(self: Self) -> Self` — `with_lock` re-reads its row `FOR SHARE` in place of `FOR UPDATE` (Rails…
- `fn` **lock_nowait**`(self: Self) -> Self` — `with_lock` fails at once with `Error::LockTimeout` when another transaction holds its row…
- `fn` **lock_timeout**`(self: Self, d: Duration) -> Self` — `SET LOCAL lock_timeout` for this transaction (PostgreSQL; `Error::Unsupported` on SQLite)
- `fn` **new**`() -> Self` — A plain transaction
- `fn` **read_only**`(self: Self) -> Self` — `READ ONLY` (PostgreSQL; `Error::Unsupported` on SQLite): a write fails with `Error::ReadOnly`
- `fn` **retry**`(self: Self, policy: Retry) -> Self` — Run the block again, in a new transaction, when it fails with a retryable error
- `fn` **statement_timeout**`(self: Self, d: Duration) -> Self` — `SET LOCAL statement_timeout` for this transaction (PostgreSQL; `Error::Unsupported` on SQLite)

### `ValidationErrors`


#### `impl`

- **add**`(self: &mut Self, column: C, message: impl Trait)`
- **add_base**`(self: &mut Self, name: impl Trait, message: impl Trait)`
- **add_kind**`(self: &mut Self, column: C, kind: ErrorKind) -> ValidationError`
- **add_kind_named**`(self: &mut Self, name: &str, kind: ErrorKind)`
- **add_kind_with**`(self: &mut Self, column: C, kind: ErrorKind, message: &str)`
- **add_kind_with_named**`(self: &mut Self, key: &str, kind: ErrorKind, message: &str)`
- **added**`(self: &Self, error: &ValidationError) -> bool`
- **added_message**`(self: &Self, column: C, message: &str) -> bool`
- **append**`(self: &mut Self, other: Self)`
- **associated**`(self: &mut Self, _relation: R, results: I)`
- **associated_with**`(self: &mut Self, _relation: R, results: I, message: &str)`
- **attribute_names**`(self: &Self) -> Vec<&str>`
- **base**`(self: &Self) -> Messages`
- **children**`(self: &mut Self, children: impl Trait)`
- **children_in**`(self: &mut Self, children: impl Trait, context: Option<ContextName>)`
- **clear**`(self: &mut Self)`
- **delete**`(self: &mut Self, column: C) -> Vec<String>`
- **delete_kind**`(self: &mut Self, column: C, kind: &ErrorKind) -> Vec<String>`
- **delete_matching**`(self: &mut Self, filter: &ErrorFilter) -> Vec<String>`
- **details**`(self: &Self) -> impl Trait`
- **details_flagged**`(self: &Self) -> impl Trait`
- **details_json**`(self: &Self) -> Map<String, Value>`
- **details_valued**`(self: &Self) -> impl Trait`
- **first**`(self: &Self) -> Option<ValidationError>`
- **full_message**`(column: C, message: &str) -> String`
- **full_message_named**`(name: &str, message: &str) -> String`
- **full_messages**`(self: &Self) -> Vec<String>`
- **full_messages_for**`(self: &Self, column: C) -> Vec<String>`
- **group_by_attribute**`(self: &Self) -> Vec<(String, Vec<ValidationError>)>`
- **has_kind**`(self: &Self, column: C, kind: &ErrorKind) -> bool`
- **include**`(self: &Self, column: C) -> bool`
- **into_error**`(self: Self) -> Error`
- **is_empty**`(self: &Self) -> bool`
- **iter**`(self: &Self) -> impl Trait`
- **kinds_on**`(self: &Self, column: C) -> impl Trait`
- **kinds_on_assoc**`(self: &Self, _relation: R, column: C) -> impl Trait`
- **kinds_on_assoc_at**`(self: &Self, _relation: R, index: usize, column: C) -> impl Trait`
- **kinds_on_relation**`(self: &Self, _relation: R) -> impl Trait`
- **len**`(self: &Self) -> usize`
- **mark_last_explicit**`(self: &mut Self)`
- **matching**`(self: &Self, filter: &ErrorFilter) -> Vec<ValidationError>`
- **merge**`(self: &mut Self, other: &Self)`
- **nested**`(self: &Self, _relation: R, owner: &R::Source) -> impl Trait`
- **new**`() -> Self`
- **objects**`(self: &Self) -> impl Trait`
- **of_child**`(self: &Self, _relation: R, index: usize) -> Option<&Self>`
- **of_kind**`(self: &Self, column: C, code: &str) -> bool`
- **on**`(self: &Self, column: C) -> Messages`
- **on_assoc**`(self: &Self, _relation: R, column: C) -> impl Trait`
- **on_assoc_at**`(self: &Self, _relation: R, index: usize, column: C) -> impl Trait`
- **on_relation**`(self: &Self, _relation: R) -> impl Trait`
- **push**`(self: &mut Self, error: ValidationError)`
- **push_entry**`(self: &mut Self, name: String, kind: ErrorKind, message: String)`
- **record**`(self: &Self) -> Option<Build<M>>`
- **record_invalid_message**`(self: &Self) -> String`
- **size_of**`(self: &mut Self, _relation: R, len: usize, min: Option<usize>, max: Option<usize>)`
- **strict_failure**`(self: &Self) -> Option<String>`
- **to_json**`(self: &Self) -> Map<String, Value>`
- **to_json_full**`(self: &Self) -> Map<String, Value>`
- **with_last_value**`(self: &mut Self, value: Value)`
## `attributes`

- `struct` **Attribute** — A named value with its type and the value it replaced (Rails `ActiveModel::Attribute`)
- `struct` **AttributeRegistration** — The attributes a program declares while it runs: their types, defaults and decorators (Rails…
- `struct` **AttributeSet** — Attributes by name, in order (Rails `ActiveModel::AttributeSet`)
- `struct` **AttributeTypes** — Attribute types by name, with the type of a name that has none
- `struct` **Builder** — Makes an [`AttributeSet`] of what a query returned (Rails `AttributeSet::Builder`)
- `struct` **Typed** — A compile-time [`AttributeType`] used at run time: `Typed::<FloatAttr>::new()`
- `struct` **UserDefault** — The default of an attribute: a value, or a function called for each new set of attributes (Rails…
- `struct` **Value** — The type that leaves a value as it is, and the type of an attribute that names none (Rails…
- `trait` **ValueType** — The type of a run-time attribute (Rails `ActiveModel::Type::Value`)

### `Attribute`


#### `impl`

- **came_from_user**`(self: &Self) -> bool`
- **changed**`(self: &Self) -> Result<bool>`
- **changed_in_place**`(self: &Self) -> Result<bool>`
- **forgetting_assignment**`(self: &Self) -> Result<Self>`
- **from_database**`(name: &str, value: impl Trait, ty: Arc<dyn ValueType>) -> Self`
- **from_user**`(name: &str, value: impl Trait, ty: Arc<dyn ValueType>) -> Self`
- **has_been_read**`(self: &Self) -> bool`
- **initialized**`(self: &Self) -> bool`
- **name**`(self: &Self) -> &str`
- **null**`(name: &str) -> Self`
- **original_value**`(self: &Self) -> Result<AttributeInput>`
- **uninitialized**`(name: &str, ty: Arc<dyn ValueType>) -> Self`
- **value**`(self: &Self) -> Result<&AttributeInput>`
- **value_before_type_cast**`(self: &Self) -> &AttributeInput`
- **value_for_database**`(self: &Self) -> Result<AttributeInput>`
- **value_mut**`(self: &mut Self) -> Result<&mut AttributeInput>`
- **value_or**`(self: &Self, missing: impl Trait) -> Result<AttributeInput>`
- **value_type**`(self: &Self) -> &Arc<dyn ValueType>`
- **with_cast_value**`(self: &Self, value: impl Trait) -> Result<Self>`
- **with_type**`(self: &Self, ty: Arc<dyn ValueType>) -> Result<Self>`
- **with_user_default**`(self: &Self, default: impl Trait) -> Self`
- **with_value_from_database**`(self: &Self, value: impl Trait) -> Result<Self>`
- **with_value_from_user**`(self: &Self, value: impl Trait) -> Result<Self>`

### `AttributeRegistration`

- `fn` **alias_attribute**`(self: &Self, alias: &str, name: &str) -> &Self` — Gives an attribute a second name (Rails `alias_attribute :alias, :name`), which…
- `fn` **attribute**`(self: &Self, name: &str, ty: impl Trait) -> &Self` — Declares an attribute (Rails `attribute :name, type`)
- `fn` **attribute_shared**`(self: &Self, name: &str, ty: Arc<dyn ValueType>) -> &Self` — `attribute` with a type that is already shared, such as one a `TypeRegistry` looked up by name
- `fn` **attribute_types**`(self: &Self) -> AttributeTypes` — The types of the declared attributes
- `fn` **attribute_untyped**`(self: &Self, name: &str) -> &Self` — Declares an attribute without a type (Rails `attribute :name`): it keeps the type it has, or is a…
- `fn` **decorate_attributes**`(self: &Self, names: Option<&[&str]>, decorator: impl Trait) -> &Self` — Wraps the types of the attributes called `names`, or of all of them, in what `decorator` makes of…
- `fn` **default_attributes**`(self: &Self) -> AttributeSet` — A new set of the declared attributes, with their defaults
- `fn` **default_value**`(self: &Self, name: &str, default: impl Trait) -> &Self` — Declares the default of an attribute (Rails `attribute :name, default: ..`)
- `fn` **inherit**`(self: &Self) -> Self` — Declarations that start from these, as a subclass starts from its superclass
- `fn` **new**`() -> Self` — No attributes
- `fn` **type_for_attribute**`(self: &Self, name: &str) -> Arc<dyn ValueType>` — The type of an attribute or an alias of one; [`Value`] when it is not declared

### `AttributeSet`

- `fn` **accessed**`(self: &Self) -> Vec<&str>` — The names of the attributes whose value was read
- `fn` **assign**`(self: &mut Self, attributes: impl Trait) -> Result<()>` — Assigns several values (Rails `assign_attributes`), from any iterator of names and values
- `fn` **attribute**`(self: &Self, name: &str) -> Cow<Attribute>` — The attribute called `name`; a null attribute, whose value is `nil`, when there is none
- `fn` **attribute_mut**`(self: &mut Self, name: &str) -> Option<&mut Attribute>` — The attribute called `name`, to change its value in place
- `fn` **cast_types**`(self: &Self) -> AttributeTypes` — The types of the attributes
- `fn` **contains_key**`(self: &Self, name: &str) -> bool` — Whether the set knows `name` and the attribute was loaded or assigned
- `fn` **fetch_value**`(self: &Self, name: &str) -> Result<&AttributeInput>` — The value of `name`: `nil` when it is unknown or was not loaded
- `fn` **fetch_value_or**`(self: &Self, name: &str, missing: impl Trait) -> Result<AttributeInput>` — The value of `name`, or what `missing` makes of the name when the attribute was not loaded
- `fn` **insert**`(self: &mut Self, attribute: Attribute)` — Puts an attribute into the set, in place of the one of the same name
- `fn` **iter**`(self: &Self) -> impl Trait` — The attributes, in order
- `fn` **keys**`(self: &Self) -> Vec<&str>` — The names of the attributes that were loaded or assigned
- `fn` **map**`(self: &Self, change: impl Trait) -> Result<Self>` — The set of what `change` makes of each attribute
- `fn` **new**`() -> Self` — An empty set
- `fn` **to_hash**`(self: &Self) -> Result<Vec<(String, AttributeInput)>>` — Names and cast values, in order, without the attributes that were not loaded
- `fn` **values_before_type_cast**`(self: &Self) -> Vec<(String, AttributeInput)>` — Names and values before the type cast
- `fn` **values_for_database**`(self: &Self) -> Result<Vec<(String, AttributeInput)>>` — Names and the values the database stores
- `fn` **write_cast_value**`(self: &mut Self, name: &str, value: impl Trait) -> Result<()>` — Writes a value its type does not cast
- `fn` **write_from_database**`(self: &mut Self, name: &str, value: impl Trait) -> Result<()>` — Writes a value the database returned
- `fn` **write_from_user**`(self: &mut Self, name: &str, value: impl Trait) -> Result<()>` — Assigns a value

### `AttributeTypes`

- `fn` **contains_key**`(self: &Self, name: &str) -> bool` — Whether `name` has a type of its own
- `fn` **get**`(self: &Self, name: &str) -> &Arc<dyn ValueType>` — The type of `name`, or the default type
- `fn` **keys**`(self: &Self) -> impl Trait` — The names that have a type of their own
- `fn` **new**`() -> Self` — No types; every name has the type [`Value`]
- `fn` **with**`(self: Self, name: &str, ty: impl Trait) -> Self` — Adds a type
- `fn` **with_shared**`(self: Self, name: &str, ty: Arc<dyn ValueType>) -> Self` — Adds a type that is already shared

### `Builder`

- `fn` **build_from_database**`(self: &Self, values: impl Trait, additional: &AttributeTypes) -> AttributeSet` — The set for the returned `values`
- `fn` **defaults**`(self: Self, defaults: AttributeSet) -> Self` — The attributes to use for the names the query does not return
- `fn` **new**`(types: AttributeTypes) -> Self` — A builder of attributes of these types

### `Typed<T>`

- `fn` **new**`() -> Self` — The type

### `UserDefault`

- `fn` **with**`(make: impl Trait) -> Self` — A default made by `make`

### `ValueType`

- `fn` **assert_valid_value**`(self: &Self, _input: &AttributeInput) -> Result<()>` — Refuses a value before it is assigned (Rails `assert_valid_value`)
- `fn` **cast**`(self: &Self, input: AttributeInput) -> Result<AttributeInput>` — The value an assignment makes
- `fn` **changed**`(self: &Self, old: &AttributeInput, new: &AttributeInput, _input: &AttributeInput) -> bool` — Whether assigning over `old` a value that became `new` is a change
- `fn` **changed_in_place**`(self: &Self, raw: &AttributeInput, new: &AttributeInput) -> bool` — Whether `new` differs from the value the database holds as `raw`
- `fn` **deserialize**`(self: &Self, raw: AttributeInput) -> Result<AttributeInput>` — The value for what the database holds
- `fn` **limit**`(self: &Self) -> Option<usize>` — `limit`
- `fn` **precision**`(self: &Self) -> Option<u32>` — `precision`
- `fn` **scale**`(self: &Self) -> Option<u32>` — `scale`
- `fn` **serialize_cast_value**`(self: &Self, value: AttributeInput) -> Result<AttributeInput>` — `serialize_value` for a value `cast` made, for a type that can skip work then
- `fn` **serialize_value**`(self: &Self, value: AttributeInput) -> Result<AttributeInput>` — What the database stores for a value
## `coded`

- `trait` **Codec** — How a value is stored in a `text` column
- `struct` **Coded** — A `text` column read and written through the [`Codec`] `C`
- `struct` **CodedHstore** — An `hstore` column read and written through the [`HstoreCodec`] `C`
- `trait` **HstoreCodec** — How a value is stored in an `hstore` column: Rails `serialize :tags, coder: TagCollection` over an…
- `struct` **JsonEscaped** — [`JsonText`] with `encode_options: { escape: true }`: `<`, `>`, `&` and the line separators are…
- `struct` **JsonText** — Rails' `ActiveRecord::Coders::JSON` over a `text` column: the document is compact JSON text and a…
- `struct` **Yaml** — Rails' `serialize :content` with its YAML coder (the `Psych` document form: `--- text` for a…

### `Codec`

- `fn` **dump**`(value: &Self::Value) -> Option<String>` — The column text for a value; `None` writes SQL NULL (Rails' coder `dump` returning nil)
- `fn` **inspect**`(value: &Self::Value) -> Option<Value>` — The value as Rails' `inspect` shows it, as JSON (`["a", 1]`, `"text"`, `{"k": 1}`); `None` shows…
- `fn` **load**`(text: Option<&str>) -> Result<Self::Value, String>` — The value for the column text; `None` is SQL NULL

### `HstoreCodec`

- `fn` **dump**`(value: &Self::Value) -> Hstore` — The store written for a value
- `fn` **load**`(store: Hstore) -> Self::Value` — The value for a stored hstore
## `console` (needs feature `console`)

- `trait` **ConsoleRegister** — A type that adds itself to the console's engine
- `struct` **ConsoleRuntime** — Where the console's functions run: a runtime to block on and the database in scope
- `const` **DEFAULT_ROWS** — Rows [`json_rows`] and [`inspect_rows`] print of an array or a query when they are given no limit
- `struct` **Interrupt** — Stops the line a console is running: set it from the task that sees Ctrl-C
- `const` **MAX_ITEMS** — Elements an array or a map may hold
- `const` **MAX_OPERATIONS** — Operations one line may run before it is stopped
- `const` **MAX_STRING** — Bytes a string may hold
- `struct` **Printed**` { value: T, more: u64 }` — A value ready to print, and the rows it leaves out
- `type` **ScriptResult** — What a script function returns: a value, or the error the prompt prints
- `fn` **engine**`() -> Engine` — An engine with the console's limits and the value types columns read as; models register on it…
- `fn` **error**`(message: impl Trait) -> Box<EvalAltResult>` — A script error with `message`
- `fn` **from_dynamic**`(ty: LogicalType, value: &Dynamic) -> ScriptResult<Bind>` — The value of a column of type `ty` from the script's: the inverse of [`to_dynamic`], also taking…
- `fn` **inspect**`(engine: &Engine, value: &Dynamic) -> ScriptResult<String>` — `value` as the prompt prints it (Rails `inspect`): strings quoted, `nil` for `()`, a registered…
- `fn` **inspect_rows**`(engine: &Engine, value: &Dynamic, limit: Option<usize>) -> ScriptResult<Printed<String>>` — [`inspect`] with at most `limit` rows of each array and query, and how many are left out
- `fn` **json**`(engine: &Engine, value: &Dynamic) -> ScriptResult<Value>` — `value` as JSON: a registered type through its `to_json`, arrays and maps element by element
- `fn` **json_rows**`(engine: &Engine, value: &Dynamic, limit: Option<usize>) -> ScriptResult<Printed<Value>>` — [`json`] with at most `limit` rows ([`DEFAULT_ROWS`] when it is `None`) of each array and query
- `fn` **stop_on**`(engine: &mut Engine, interrupt: Interrupt)` — Makes `engine` stop between two operations once `interrupt` is set
- `fn` **to_dynamic**`(bind: &Bind) -> Dynamic` — A column's value as the script sees it: `NULL` is `()`, integers are `i64`, a timestamp stays a…
- `fn` **wait**`(fut: impl Trait) -> ScriptResult<T>` — Runs an ORM future from a script function: blocks on the entered [`ConsoleRuntime`], and turns the…

### `ConsoleRegister`

- `fn` **register**`(engine: &mut Engine)` — Registers the type, its functions and its static module (`Post::..`) on `engine`

### `ConsoleRuntime`

- `fn` **block_on**`(self: &Self, fut: F) -> F::Output` — Blocks this thread on `fut`, with the console's database in scope
- `fn` **db**`(self: &Self) -> &Db` — The database the console's statements run on
- `fn` **enter**`(self: &Self, f: impl Trait) -> R` — Runs `f` with this runtime as the one [`wait`] blocks on
- `fn` **interruptible**`(self: &mut Self) -> Result<Interrupt>` — Lets [`Interrupt::set`] on the handle returned stop what this console runs
- `fn` **new**`(handle: Handle, db: Db) -> Self` — A console that blocks on `handle` and runs its statements on `db`
- `fn` **spawn**`(self: &Self, task: impl Trait)` — Runs `task` beside the console, on its runtime

### `Interrupt`

- `fn` **clear**`(self: &Self)` — Makes ready for the next line
- `fn` **set**`(self: &Self)` — Stops the line that runs now: its statement is cancelled in the database, and the script ends with…
## `console::model` (needs feature `console`)

- `struct` **Argument** — How a script value becomes an argument of type `T`, when `T` can be deserialized
- `trait` **ArgumentDeserialize**
- `trait` **ArgumentOther**
- `type` **ConsoleQuery** — A query in a script: the dynamic query value
- `type` **ConsoleRecord** — A record in a script
- `trait` **ConsoleValue** — What a `#[console]` method returns, as the script sees it
- `trait` **NoHooks** — What `#[scopes]` and `#[console]` add to a model, when it has neither
- `struct` **Registration** — One model being registered
- `struct` **Returned** — How `#[console]` turns a return value into a script value, for whatever type it is: a record or…
- `trait` **ReturnedDebug**
- `trait` **ReturnedSerialize**
- `trait` **ReturnedValue**
- `struct` **ScriptQuery** — A [`ConsoleQuery`], by the tag of its model: see [`ModelTag`]
- `struct` **ScriptRecord** — A [`ConsoleRecord`], by the tag of its model: see [`ModelTag`]
- `fn` **explain**`(error: &EvalAltResult) -> Option<String>` — The message for a call to something the console does not have: a method of a model that is not…

### `Argument<T>`

- `fn` **new**`() -> Self`

### `ArgumentDeserialize`

- `fn` **read**`(self: &Self, value: &Dynamic) -> ScriptResult<T>`

### `ArgumentOther`

- `fn` **read**`(self: &Self, value: &Dynamic) -> ScriptResult<T>`

### `ConsoleValue`

- `fn` **into_script**`(self: Self) -> Dynamic`

### `NoHooks`

- `fn` **__console_methods**`(_registration: &mut Registration<M>)`
- `fn` **__console_scopes**`(_registration: &mut Registration<M>)`

### `Registration<M>`

- `fn` **finish**`(self: Self)` — The namespace and the query value
- `fn` **function0**`(self: &mut Self, name: &str, function: _)` — A `#[console]` function of the model: `Post::publish_all()`
- `fn` **function1**`(self: &mut Self, name: &str, function: _)` — A `#[console]` function of the model with one argument
- `fn` **function2**`(self: &mut Self, name: &str, function: _)` — A `#[console]` function of the model with two arguments
- `fn` **hidden**`(self: &mut Self, name: &str, arguments: usize)` — A method of a `#[console]` block that is not marked: calling it says how to allow it
- `fn` **method0**`(self: &mut Self, name: &str, method: _)` — A `#[console]` method of a record
- `fn` **method1**`(self: &mut Self, name: &str, method: _)` — A `#[console]` method of a record with one argument
- `fn` **method2**`(self: &mut Self, name: &str, method: _)` — A `#[console]` method of a record with two arguments
- `fn` **new**`(engine: &mut Engine, name: &str) -> Self` — Starts on the model `name` (`"Post"`): its record type and columns
- `fn` **opaque**`(self: &mut Self, name: &str)` — Keeps the console off the column of the field `name`; see `OPAQUE`
- `fn` **relation**`(self: &mut Self, _relation: R)` — An association: `post.comments()` is a query, `post.user()` a record or `()`
- `fn` **scope0**`(self: &mut Self, name: &str, scope: _)` — A scope without arguments: `Post::published()` and `query.published()`
- `fn` **scope1**`(self: &mut Self, name: &str, scope: _)` — A scope with one argument
- `fn` **scope2**`(self: &mut Self, name: &str, scope: _)` — A scope with two arguments
- `fn` **writable**`(self: &mut Self, defaults: _)` — `Post::create(#{ .. })`, `post.save()`, `post.update(#{ .. })` and `post.destroy()`, with the…

### `ReturnedDebug`

- `fn` **script**`(self: &mut Self) -> Dynamic`

### `ReturnedSerialize`

- `fn` **script**`(self: &Self) -> Dynamic`

### `ReturnedValue`

- `fn` **script**`(self: Self) -> Dynamic`

### `ScriptQuery<T>`

- `fn` **new**`(query: Query<M>) -> Self`

### `ScriptRecord<T>`

- `fn` **new**`(record: M) -> Self`
- `fn` **record**`(self: &Self) -> &T::Model`
- `fn` **record_mut**`(self: &mut Self) -> &mut T::Model` — The record to change; what changes is what the script sees, and what `save` writes
- `fn` **written**`(self: &mut Self) -> ScriptResult<()>` — After a method that took `&mut self`: what it wrote to the row is now stored
## `constraints`

- `enum` **ConstraintMode** — When a deferrable constraint is checked
- `fn` **set_constraints**`(db: &E, mode: ConstraintMode, names: &[&str]) -> Result<()>` — Defer or tighten constraints (all of them when `names` is empty)
- `fn` **set_constraints_sql**`(mode: ConstraintMode, names: &[&str]) -> String` — The `SET CONSTRAINTS` text: `ALL` when `names` is empty, else the quoted names

### `ConstraintMode`

- `variant` **Deferred** — At commit
- `variant` **Immediate** — At the end of each statement
## `crypto`

- `const` **AUTH_TAG** — The authentication tag
- `const` **COMPRESSED** — Set when the payload is compressed
- `const` **COMPRESSION_THRESHOLD** — Payloads longer than this are compressed (Rails `Encryptor::THRESHOLD`)
- `struct` **Cipher** — AES-256-GCM (Rails `Cipher::Aes256Gcm`)
- `trait` **Compressor** — How a payload is compressed (`config.compressor`)
- `struct` **ContentEncryptor** — The real encryptor: AES-256-GCM, optional compression, JSON messages (Rails `Encryptor`)
- `enum` **Digest** — The digest of the derivation (`config.hash_digest_class`)
- `const` **ENCODING** — The payload's original encoding
- `const` **ENCRYPTED_DATA_KEY** — The encrypted data key (envelope providers)
- `const` **ENCRYPTED_DATA_KEY_ID** — The encrypted data key id
- `struct` **EncryptingOnly** — Encrypts, and returns data it is asked to decrypt as is (Rails `EncryptingOnlyEncryptor`)
- `struct` **EncryptionError** — A key that cannot be used, or a value that cannot be encrypted or decrypted
- `enum` **ErrorKind** — The error classes of `ActiveRecord::Encryption::Errors`
- `enum` **Header** — A header value: the types Rails allows (`String`, `Integer`, `Float`, `true`/`false`, `nil`, a…
- `const` **IV** — The header names with a getter (Rails `Properties::DEFAULT_PROPERTIES`)
- `struct` **JsonSerializer** — The JSON message format `{"p": <b64>, "h": {...}}` (Rails `MessageSerializer`)
- `struct` **Key**` { secret: Vec<u8>, public_tags: Properties }` — A secret and the public tags stored with the data it encrypts (Rails `Key`)
- `struct` **KeyGenerator** — Random and derived keys (Rails `KeyGenerator`)
- `struct` **Message**` { payload: Option<Vec<u8>>, headers: Properties }` — An encrypted payload and its headers (Rails `Message`)
- `struct` **NullEncryptor** — Passes data through both ways (Rails `NullEncryptor`, `encryption: false`)
- `struct` **Properties** — A hash of headers that cannot be overridden once set (Rails `Properties`)
- `struct` **ReadOnlyNull** — Returns data to decrypt as is, and refuses to encrypt (Rails `ReadOnlyNullEncryptor`)
- `type` **Res** — A result of this module
- `trait` **TextEncryptor** — What `encrypts` calls: text in, a serialized message out, and back
- `struct` **Zlib** — Zlib, the Rails default

### `Cipher`

- `fn` **decrypt**`(message: &Message, keys: &[&[u8]]) -> Res<Vec<u8>>` — Decrypt with the first of `keys` that authenticates
- `fn` **encrypt**`(clear: &[u8], key: &[u8], deterministic: bool) -> Res<Message>` — Encrypt
- `fn` **iv_length**`() -> usize` — The IV length (`Cipher#iv_length`)

### `Compressor`

- `fn` **deflate**`(data: &[u8]) -> Vec<u8>` — Compress
- `fn` **inflate**`(data: &[u8]) -> Res<Vec<u8>>` — Decompress

### `ContentEncryptor<C>`

- `fn` **decrypt_message**`(self: &Self, message: &Message, keys: &[Key]) -> Res<Vec<u8>>` — The clear bytes of a message
- `fn` **encrypt_message**`(self: &Self, clear: &[u8], key: &Key, deterministic: bool) -> Res<Message>` — The message for `clear`, with the key's public tags in its headers
- `fn` **new**`(compress: bool) -> Self` — An encryptor that compresses payloads over the threshold when `compress`

### `Digest`

- `variant` **Sha1** — SHA-1 (Rails' `hash_digest_class` default, `encryption/config.rb:58`)
- `variant` **Sha256** — SHA-256
- `variant` **Sha512** — SHA-512

### `EncryptionError`

- `fn` **decrypting**`(self: Self) -> Self` — Rails `Encryptor#decrypt` rescues `Errors::Encoding` and raises `Errors::Decryption`
- `fn` **kind**`(self: &Self) -> ErrorKind` — Which Rails error class this is
- `fn` **new**`(message: &str) -> Self` — A configuration error (`Errors::Configuration`) with `message`
- `fn` **of**`(kind: ErrorKind, message: &str) -> Self` — An error of `kind` with `message`

### `ErrorKind`

- `variant` **Configuration** — `Errors::Configuration` and `ArgumentError` for a bad key length or option
- `variant` **Decryption** — `Errors::Decryption`: wrong key, tampered or malformed data
- `variant` **Encoding** — `Errors::Encoding`: text that is not valid JSON or base64 where a message is parsed…
- `variant` **EncryptedContentIntegrity** — `Errors::EncryptedContentIntegrity`: a header overridden or a bad header type
- `variant` **Encryption** — `Errors::Encryption`

### `Header`

- `variant` **Bool** — A boolean
- `variant` **Bytes** — Binary data, base64 on the wire
- `variant` **Float** — A finite number with a fraction (Rails `Float`)
- `variant` **Int** — An integer
- `variant` **Message** — A message nested in a header (one level only)
- `variant` **Null** — No value (Rails `nil`)
- `variant` **Str** — Text

### `JsonSerializer`

- `fn` **dump**`(message: &Message) -> String` — The JSON text of a message
- `fn` **load**`(text: &str) -> Res<Message>` — Parse a message

### `Key`

- `fn` **derive_from**`(password: &str, salt: &str) -> Self` — A key whose secret is derived from a password (Rails `Key.derive_from`), with SHA-256: the…
- `fn` **derive_from_with**`(password: &str, salt: &str, digest: Digest) -> Self` — [`Key::derive_from`] with the configured digest (Rails `Key.derive_from` goes through…
- `fn` **new**`(secret: Vec<u8>) -> Self` — A key with no tags

### `KeyGenerator`

- `fn` **derive_key_from**`(self: &Self, password: &str, len: usize) -> Vec<u8>` — A `len`-byte key from a password: PBKDF2-HMAC with 2^16 iterations, as Rails'…
- `fn` **new**`(salt: &str, digest: Digest) -> Self` — A generator deriving with `salt` and `digest`
- `fn` **random_hex_key**`(len: usize) -> String` — `len` random bytes as lowercase hex (`2 * len` characters)
- `fn` **random_key**`(len: usize) -> Vec<u8>` — `len` random bytes

### `Message`

- `fn` **add_header**`(self: &mut Self, name: &str, value: impl Trait) -> Res<()>` — Add a header (it cannot override one)
- `fn` **add_headers**`(self: &mut Self, headers: &Properties) -> Res<()>` — Add several headers
- `fn` **new**`(payload: Option<Vec<u8>>) -> Self` — A message with a payload and no headers

### `Properties`

- `fn` **add**`(self: &mut Self, name: &str, value: impl Trait) -> Res<()>` — Add one header
- `fn` **add_all**`(self: &mut Self, other: &Self) -> Res<()>` — Add every header of `other`
- `fn` **auth_tag**`(self: &Self) -> Option<&[u8]>` — The authentication tag
- `fn` **compressed**`(self: &Self) -> bool` — Whether the payload is compressed
- `fn` **contains**`(self: &Self, name: &str) -> bool` — Whether a header is set
- `fn` **encrypted_data_key**`(self: &Self) -> Option<&Header>` — The encrypted data key of an envelope: a nested [`Message`] ([`Header::Message`])
- `fn` **encrypted_data_key_id**`(self: &Self) -> Option<&str>` — The encrypted data key id
- `fn` **get**`(self: &Self, name: &str) -> Option<&Header>` — A header by name
- `fn` **is_empty**`(self: &Self) -> bool` — No headers
- `fn` **iv**`(self: &Self) -> Option<&[u8]>` — The initialization vector
- `fn` **keys**`(self: &Self) -> impl Trait` — The header names
- `fn` **len**`(self: &Self) -> usize` — The number of headers
- `fn` **new**`() -> Self` — An empty set

### `TextEncryptor`

- `fn` **decrypt**`(self: &Self, text: &str, keys: &[Key]) -> Res<Vec<u8>>` — Decrypt `text` with the first matching key
- `fn` **encrypt**`(self: &Self, clear: &[u8], key: &Key, deterministic: bool) -> Res<String>` — Encrypt `clear` with `key`
- `fn` **encrypted**`(self: &Self, text: &str) -> bool` — Whether `text` is an encrypted message
## `database_url`

- `struct` **AdapterRegistry** — The database adapters a configuration can name (Rails `ActiveRecord::ConnectionAdapters.register` /…
- `struct` **Adapters** — Extra URL schemes that stand for a built-in adapter (Rails `register` of an adapter name), e.g.…
- `struct` **ConfigsFor**` { env_name: Option<&str>, name: Option<&str>, include_hidden: bool, current_env: Option<&str>, config_key: Option<&str> }` — What `configs_for` filters by (Rails `configs_for(env_name:, name:, include_hidden:)`)
- `struct` **CustomConfig** — What a config handler made for a configuration; read it back with [`CustomConfig::get`]
- `struct` **DatabaseConfigs** — The per-environment connection settings of an application, and how one environment's effective…
- `struct` **DatabaseUrl**` { dialect: Option<Dialect>, adapter: Option<String>, host: Option<String>, port: Option<u16>, user: Option<String>, password: Option<String>, database: Option<String>, params: Vec<(String, String)>, verbatim: Option<String> }` — A parsed connection URL
- `struct` **DbConsoleCommand**` { program: String, args: Vec<String>, env: Vec<(String, String)> }` — The program, arguments and environment `rails dbconsole` runs for a configuration (Rails…
- `struct` **DbConsoleOptions**` { include_password: bool, mode: Option<String>, header: bool, root: Option<PathBuf>, cli: Option<String> }` — What `dbconsole(config, options)` takes
- `struct` **EnvConfig**` { env_name: String, name: String, url: DatabaseUrl, replica: bool, database_tasks: bool, extra: Vec<(String, Value)>, custom: Option<CustomConfig> }` — One named configuration of one environment (Rails `DatabaseConfigurations::HashConfig`)
- `struct` **TestDatabases** — The parallel-test database hooks

### `AdapterRegistry`

- `fn` **register**`(self: &mut Self, name: &str, class_name: &str)` — `register(name, class_name)`: a later registration of a name replaces the earlier
- `fn` **resolve**`(self: &Self, name: &str) -> Result<&str>` — `resolve(name)`: the class of the adapter, or the `AdapterNotFound` message Rails gives

### `Adapters`

- `fn` **adapter_name**`(self: &Self, scheme: &str) -> String` — `ActiveRecord.protocol_adapters[scheme.tr("-", "_")] || scheme`: `sqlite` is `sqlite3`, `mysql` is…
- `fn` **alias**`(self: Self, scheme: &str, dialect: Dialect) -> Self` — Let `scheme` stand for `dialect`
- `fn` **new**`() -> Self` — No aliases: only the built-in schemes

### `CustomConfig`

- `fn` **get**`(self: &Self) -> Option<&T>` — The object, when it is a `T`
- `fn` **new**`(value: T) -> Self` — Wrap a handler's object

### `DatabaseConfigs`

- `fn` **configs_for**`(self: &Self, query: ConfigsFor) -> Vec<EnvConfig>` — Rails `configs_for`: the configurations matching `query`, hidden ones left out unless asked for
- `fn` **configurations**`(self: &Self) -> Vec<EnvConfig>` — Every configuration, in the order given: an environment's single entry is its `primary`
- `fn` **default_env**`(rails_env: Option<&str>, rack_env: Option<&str>) -> String` — Rails `ActiveRecord::ConnectionHandling::DEFAULT_ENV`: `RAILS_ENV`, else `RACK_ENV`, else…
- `fn` **env**`(self: Self, name: &str, config: DatabaseUrl) -> Self` — The settings of environment `name`, replacing an earlier entry of that name
- `fn` **env_url**`(self: Self, name: &str, url: &str) -> Result<Self>` — The settings of environment `name` given as a URL (Rails `url:` sub-key, or a string entry)
- `fn` **env_url_over**`(self: Self, name: &str, url: &str, config: DatabaseUrl) -> Result<Self>` — An entry with a `url:` among other keys (Rails `{ url: .., max_connections: 3 }`): the parts of…
- `fn` **find_db_config**`(self: &Self, env: &str, current_env: &str) -> Option<EnvConfig>` — Rails `find_db_config(env)`: the configuration named `env` in the current environment, else the…
- `fn` **is_empty**`(self: &Self) -> bool` — Rails `configurations.empty?`
- `fn` **named**`(self: Self, env: &str, name: &str, url: DatabaseUrl) -> Self` — Add a named configuration of environment `env` (Rails' second level of `database.yml`)
- `fn` **named_hidden**`(self: Self, env: &str, name: &str, url: DatabaseUrl, replica: bool, database_tasks: bool) -> Self` — [`DatabaseConfigs::named`] as a replica or without database tasks (a hidden configuration)
- `fn` **named_url**`(self: Self, env: &str, name: &str, url: &str) -> Result<Self>` — `named` given as a URL (Rails' `url:` sub-key): the whole answer, over which no environment…
- `fn` **named_with**`(self: Self, env: &str, name: &str, url: DatabaseUrl, replica: bool, extra: Vec<(String, Value)>) -> Self` — [`DatabaseConfigs::named_hidden`] with the keys the hash has beyond the connection settings…
- `fn` **new**`() -> Self` — An empty set
- `fn` **register_handler**`(self: Self, handler: impl Trait) -> Self` — Rails `DatabaseConfigurations.register_db_config_handler`: for each configuration, `handler` may…
- `fn` **resolve**`(self: &Self, name: &str, url: Option<&str>) -> Result<DatabaseUrl>` — The settings of environment `name` with `url` (the `DATABASE_URL` the caller found, or a `url:`…
- `fn` **resolve_all**`(self: &Self, current: &str, url: Option<&str>) -> Result<Vec<(String, DatabaseUrl)>>` — Every environment's settings, with `url` (the `DATABASE_URL`) laid over `current`'s alone: the…
- `fn` **with_urls**`(self: Self, current: &str, variable: impl Trait) -> Result<Self>` — The configurations as Rails builds them from `database.yml` and the environment: over each one of…

### `DatabaseUrl`

- `fn` **database_name**`(self: &Self) -> Option<&str>` — The database to connect to: the path (`database`), else the `dbname` parameter
- `fn` **over**`(self: Self, base: Self) -> Self` — Lay this URL over `base`: every part the URL has replaces the base's, every part it leaves out…
- `fn` **param**`(self: &Self, key: &str) -> Option<&str>` — The value of query parameter `key`
- `fn` **param_as**`(self: &Self, key: &str) -> Result<Option<T>>` — Query parameter `key` as a `T` (`pool=5` as `u32`): `Ok(None)` when absent
- `fn` **parse**`(url: &str) -> Result<Self>` — Parse `scheme://user:pass@host:port/database?key=value&..`, or the SQLite forms `sqlite3:///abs`…
- `fn` **parse_any**`(url: &str, adapters: &Adapters) -> Result<Self>` — [`DatabaseUrl::parse_with`] for configuration: the adapter is named, not required to exist
- `fn` **parse_with**`(url: &str, adapters: &Adapters) -> Result<Self>` — [`DatabaseUrl::parse`] that also knows the scheme aliases of `adapters`

### `DbConsoleCommand`

- `fn` **env**`(self: &Self, name: &str) -> Option<&str>` — The value of environment variable `name`

### `EnvConfig`

- `fn` **adapter**`(self: &Self) -> Option<&str>` — Its adapter's name (Rails `adapter`): `postgresql`, `sqlite3` or the one its settings name; `None`…
- `fn` **database**`(self: &Self) -> Option<&str>` — The database it names
- `fn` **dbconsole**`(self: &Self, options: &DbConsoleOptions) -> Result<DbConsoleCommand>` — The command `rails dbconsole` would run for this configuration
- `fn` **hidden**`(self: &Self) -> bool` — A replica or a configuration without database tasks is hidden from `configs_for` unless asked for
- `fn` **inspect**`(self: &Self, adapters: &AdapterRegistry) -> Result<String>` — Rails `inspect`: the environment, the name and the adapter's class, and none of the settings
- `fn` **validate**`(self: &Self, adapters: &AdapterRegistry) -> Result<()>` — Rails `validate!`: the adapter it names is one of `adapters`

### `TestDatabases`

- `fn` **after_fork**`(configs: &mut DatabaseConfigs, i: usize, env_name: &str, parallelize: bool, reconstruct: impl Trait) -> Result<()>` — The after-fork hook of worker `i`: `create_and_load_schema`, but only when `parallelize` (Rails…
- `fn` **create_and_load_schema**`(configs: &mut DatabaseConfigs, i: usize, env_name: &str, reconstruct: impl Trait) -> Result<()>` — Rails `TestDatabases.create_and_load_schema(i, env_name:)`: every configuration of `env_name`…
## `encryption`

- `struct` **Configured** — The scheme of a `#[encrypts]` column: the application's keys ([`Encryptor::install`])
- `struct` **Encrypted** — A `text` column holding an encrypted string
- `struct` **EncryptedBytes** — A `bytea`/`blob` column holding encrypted bytes (Rails `encrypts :logo` on a binary column)
- `struct` **EncryptedDocument** — A `json` column holding an encrypted document (Rails `encrypts :metadata` on a json column): `T` is…
- `struct` **EncryptedJson** — A `bytea`/`blob` column holding an encrypted, serialized value (Rails…
- `trait` **EncryptedRecord** — What a record does with its encrypted columns beyond reading and writing them
- `struct` **EncryptedSerialized** — A `text` column holding an encrypted, serialized value (Rails `serialize :state` with…
- `struct` **EncryptionConfig**` { primary_key: OneOrMany, deterministic_key: OneOrMany, key_derivation_salt: String, support_unencrypted_data: bool, extend_queries: bool, compress: bool, hash_digest_class: Digest }` — The `active_record_encryption` settings (Rails `config.active_record.encryption`)
- `struct` **Encryptor** — A built key set: key providers for both modes, encrypts and decrypts messages
- `enum` **OneOrMany** — One key or several, oldest first (the last encrypts, every one decrypts), as Rails' `primary_key`
- `struct` **Previous**` { encryptor: _, deterministic: bool, downcase: bool }` — A scheme the data may still be stored under (Rails `previous:`): tried when decrypting, and queried…
- `trait` **Scheme** — Which keys an attribute uses and whether it is queryable by equality
- `trait` **TextCodec** — A custom text transform in place of the key-based cipher (Rails `encrypts :x, encryptor: ..`), also…
- `fn` **auto_filtered_parameters**`(excluded: &[&str]) -> Vec<String>` — The parameter names an application should filter from its logs for the encrypted columns of `M`…
- `fn` **declare_encrypted_attributes**`()` — Register `M`'s encrypted columns: each one not seen before is announced to the listeners
- `fn` **on_encrypted_attribute_declared**`(listener: _)` — Rails `ActiveRecord::Encryption.on_encrypted_attribute_declared`: `listener(table, attribute)` runs…

### `Encrypted<S>`

- `fn` **candidates**`(plaintext: &str) -> Vec<Self>` — Every value `plaintext` may be stored as: see [`Encrypted::stored_forms`], wrapped for a filter
- `fn` **ciphertext_for**`(plaintext: &str) -> Res<String>` — The text stored for `plaintext` (Rails `ciphertext_for`): the current scheme, or with `FIXED` the…
- `fn` **decrypt_text**`(stored: &str) -> Res<String>` — The plaintext of `stored`: `stored` itself when it is the scheme's `COLUMN_DEFAULT`, else the…
- `fn` **encrypted**`(stored: &str) -> bool` — Whether `stored` is an encrypted message (Rails `encrypted_attribute?` on the raw value)
- `fn` **from_utf8_lossy**`(bytes: &[u8]) -> Self` — Plaintext from bytes that may not be UTF-8: invalid sequences become `U+FFFD`, the Rust form of…
- `fn` **new**`(plaintext: impl Trait) -> Self` — Wrap plaintext for a write or an equality filter
- `fn` **previous_scheme_count**`() -> usize` — How many previous schemes a read tries (Rails `previous_types.count`): the declared ones, plus…
- `fn` **stored_forms**`(plaintext: &str) -> Vec<String>` — Every value `plaintext` may be stored as: under the current scheme and each previous deterministic…
- `fn` **unique_forms**`(plaintext: &str) -> Vec<String>` — The forms of `plaintext` one per key, the order Rails' uniqueness validator queries them in: the…

### `EncryptedBytes<S>`

- `fn` **ciphertext_for**`(plaintext: &[u8]) -> Res<Vec<u8>>` — The bytes stored for `plaintext` (Rails `ciphertext_for`)
- `fn` **new**`(plaintext: impl Trait) -> Self` — Wrap plaintext for a write

### `EncryptedDocument<T, S>`

- `fn` **new**`(value: T) -> Self` — Wrap a value for a write

### `EncryptedJson<T, S>`

- `fn` **new**`(value: T) -> Self` — Wrap a value for a write

### `EncryptedRecord`

- `fn` **ciphertext_for**`(self: &Self, attribute: &str) -> Option<String>` — The ciphertext of `attribute` (Rails `ciphertext_for`): the one the row holds while the value is as…
- `fn` **decrypt**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>` — Rewrite every encrypted column of this row as plaintext (Rails `decrypt`)
- `fn` **encrypt**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>` — Rewrite every encrypted column of this row as ciphertext, without callbacks or validation (Rails…
- `fn` **encrypted_attribute**`(self: &Self, attribute: &str) -> bool` — Whether `attribute`, a column or an alias, is encrypted and the row holds it as ciphertext (Rails…

### `EncryptedSerialized<T, S>`

- `fn` **new**`(value: T) -> Self` — Wrap a value for a write

### `Encryptor`

- `fn` **compress**`(self: &Self) -> bool` — Whether payloads over the threshold are compressed (Rails `encryptor.compress?`)
- `fn` **content**`(self: &Self) -> &ContentEncryptor<Zlib>` — The content encryptor the scheme encrypts the payload with
- `fn` **decrypt**`(self: &Self, stored: &str, deterministic: bool) -> Res<String>` — Decrypt a stored message, trying each key in the order listed
- `fn` **decrypt_bytes**`(self: &Self, stored: &[u8], deterministic: bool, own: Option<&dyn KeyProvider>) -> Res<Vec<u8>>` — Decrypt a `MessagePack` message
- `fn` **decrypt_json_bytes**`(self: &Self, stored: &[u8], deterministic: bool, own: Option<&dyn KeyProvider>, support_unencrypted: Option<bool>) -> Res<Vec<u8>>` — The bytes a stored message holds
- `fn` **decrypt_via**`(self: &Self, stored: &str, deterministic: bool, own: Option<&dyn KeyProvider>) -> Res<String>` — `decrypt` with the attribute's own key provider
- `fn` **encrypt**`(self: &Self, plaintext: &str, deterministic: bool) -> Res<String>` — Encrypt `plaintext`
- `fn` **encrypt_bytes**`(self: &Self, clear: &[u8], deterministic: bool, own: Option<&dyn KeyProvider>) -> Res<Vec<u8>>` — Encrypt bytes into a `MessagePack` message
- `fn` **encrypt_json_bytes**`(self: &Self, clear: &[u8], deterministic: bool, own: Option<&dyn KeyProvider>) -> Res<Vec<u8>>` — Encrypt raw bytes; the stored value is the message text as bytes (a `bytea`/`blob` column holds…
- `fn` **encrypt_via**`(self: &Self, plaintext: &str, deterministic: bool, own: Option<&dyn KeyProvider>) -> Res<String>` — `encrypt` with the attribute's own key provider (`encrypts :x, key_provider: ..` or `key: ..`)
- `fn` **encrypted**`(self: &Self, stored: &str) -> bool` — Whether `stored` is an encrypted message (Rails `encrypted?`)
- `fn` **extend_queries**`(self: Self, extend: bool) -> Self` — Whether a query matches every stored form of a deterministic value…
- `fn` **install**`(self: Self) -> bool` — Make these the application's keys, the ones `#[encrypts]` columns use (Rails…
- `fn` **installed**`() -> Option<&Self>` — The application's keys (`install`); `None` when none are set
- `fn` **new**`(config: &EncryptionConfig) -> Res<Self>` — Derive the keys from the config
- `fn` **supports_unencrypted**`(self: &Self) -> bool` — Whether plain text in the column is read as is (`support_unencrypted_data`)
- `fn` **try_with_compressor**`(self: Self, compress: bool) -> Res<Self>` — [`Encryptor::with_compressor`] that reports the refused combination: a custom compressor with…
- `fn` **with_compressor**`(self: Self, compress: bool) -> Self` — Compress payloads over the threshold with `C` instead of zlib (Rails…
- `fn` **with_providers**`(primary: impl Trait, deterministic: impl Trait, support_unencrypted: bool, compress: bool) -> Self` — Build from key providers (envelope encryption, a KMS-backed provider, ...)

### `OneOrMany`

- `variant` **Many** — A list in the order the keys were added: the last is the current key, which encrypts; the ones…
- `variant` **One** — A single key

### `Scheme`

- `fn` **codec**`() -> Option<&dyn TextCodec>` — `encrypts :x, encryptor: ..`: a custom transform replaces the key-based cipher
- `fn` **encryptor**`() -> &Encryptor` — The key set, built once at boot from the app's config
- `fn` **key_provider**`() -> Option<&dyn KeyProvider>` — This attribute's own key provider (`encrypts :x, key_provider: ..` or `key: ..`); it wins over the…
- `fn` **previous**`() -> &[Previous]` — `encrypts :email, previous: [..]`
- `fn` **previous_codecs**`() -> &[&dyn TextCodec]` — Custom encryptors tried after the previous schemes (global `previous` entries that carry an…

### `TextCodec`

- `fn` **decrypt**`(self: &Self, stored: &str) -> Res<String>` — The clear text of `stored`; an error when `stored` is not this codec's output
- `fn` **encrypt**`(self: &Self, clear: &str) -> Res<String>` — The stored text for `clear`
- `fn` **encrypted**`(self: &Self, stored: &str) -> bool` — Whether `stored` is this codec's output (Rails `encrypted?`)
## `encryption_case`

- `struct` **IgnoreCase** — The pair of schemes behind an `ignore_case` attribute: `Folded` is the queryable (deterministic…

### `IgnoreCase<Folded, Original>`

- `fn` **pair**`(plaintext: &str) -> (Encrypted<Folded>, Encrypted<Original>)` — Both columns for a write: the downcased one and the one that keeps the case
- `fn` **queries**`(plaintext: &str) -> Vec<Encrypted<Folded>>` — Every value the folded column may hold for `plaintext` (current and previous schemes), for `in_list`
- `fn` **query**`(plaintext: &str) -> Encrypted<Folded>` — The operand for an equality filter on the folded column; case does not matter
- `fn` **read**`(folded: Option<&Encrypted<Folded>>, original: Option<&Encrypted<Original>>) -> Option<String>` — The attribute's value (Rails' reader of `name`): the original, but the folded column when it holds…
## `encryption_context`

- `struct` **EncryptionContext** — The properties a scope overrides
- `enum` **Mode** — How stored values are treated inside a scope
- `fn` **current**`() -> EncryptionContext` — The context in effect (the default one outside every scope)
- `fn` **ensure_writable**`() -> Res<()>` — `Configuration` error in protected mode: call it before writing an encrypted attribute, or before…
- `fn` **protecting_encrypted_data**`(future: F) -> F::Output` — Run `future` in protected mode (Rails `protecting_encrypted_data`)
- `fn` **protecting_encrypted_data_sync**`(f: impl Trait) -> R` — [`protecting_encrypted_data`] for synchronous code
- `fn` **with_encryption_context**`(ctx: EncryptionContext, future: F) -> F::Output` — Run `future` with `ctx` layered over the current context
- `fn` **with_encryption_context_sync**`(ctx: EncryptionContext, f: impl Trait) -> R` — [`with_encryption_context`] for synchronous code
- `fn` **without_encryption**`(future: F) -> F::Output` — Run `future` without encrypting or decrypting (Rails `without_encryption`)
- `fn` **without_encryption_sync**`(f: impl Trait) -> R` — [`without_encryption`] for synchronous code

### `EncryptionContext`

- `fn` **current_mode**`(self: &Self) -> Mode` — The mode in effect
- `fn` **frozen**`(self: &Self) -> bool` — Whether encrypted attributes may not be modified (Rails `frozen_encryption?`)
- `fn` **frozen_encryption**`(self: Self, frozen: bool) -> Self` — `frozen_encryption: true`: a record that changes an encrypted attribute is invalid ("can't be…
- `fn` **key_provider**`(self: Self, provider: impl Trait) -> Self` — Override the key provider of attributes that set none themselves and are not deterministic (Rails…
- `fn` **mode**`(self: Self, mode: Mode) -> Self` — Override the encryptor (`encryptor: NullEncryptor.new` is [`Mode::Null`])
- `fn` **new**`() -> Self` — A context that overrides nothing

### `Mode`

- `variant` **Normal** — Encrypt on write, decrypt on read
- `variant` **Null** — Pass values through both ways (Rails `NullEncryptor`): reads see the stored ciphertext
- `variant` **Protected** — Encrypt on write (so deterministic columns can be queried), return stored text unread, and refuse…
## `error`

- `struct` **Asked** — The query an [`Error::MultipleRows`] is about, read with [`Error::relation`]
- `struct` **AssignmentError**` { attribute: String, message: String }` — An error assigning one multiparameter attribute (Rails `AttributeAssignmentError`)
- `struct` **AssociationUse**` { model: &str, association: &str, context: UseContext, location: Option<&Location> }` — One use of a deprecated association, reported to the database handle that runs the statement (or…
- `enum` **BulkMethod** — Which bulk write a [`Deprecation`] is about (Rails' `insert_all`, `insert_all!`, `upsert_all`)
- `struct` **ConnectFailure**` { reason: ConnectReason, host: String, port: u16, database: String, message: String }` — A connection that could not be opened: where to, and why
- `enum` **ConnectReason** — Why a new connection to the database server could not be opened
- `struct` **DatabaseError**` { code: Option<String>, message: String, dialect: Dialect, statement: Option<Arc<str>>, connection_pool: Option<u64> }` — An error the database returned that has no dedicated variant
- `enum` **Deprecation** — What `ActiveRecord.deprecator` reports: a use that still works but that Rails is removing (not the…
- `enum` **Dialect** — The SQL dialect an executor talks
- `enum` **Error** — Every failure loco-orm reports
- `struct` **ErrorFilter** — What to look for among the failures (the arguments of Rails' `errors.where` and `error.match?`)
- `enum` **ErrorKind** — Why a validation rule failed: Rails' error `type` (`errors.add(:title, :blank)`)
- `struct` **KeyLookup**` { columns: Vec<&str>, ids: Vec<String>, found: usize, missing: Vec<String>, conditions: Option<String> }` — The key a `find` looked for and found nothing under
- `const` **MASK** — What a filtered value shows as (Rails `[FILTERED]`)
- `struct` **Messages** — The messages one column carries ([`ValidationErrors::on`]): a list that also iterates
- `enum` **MethodKind** — Which of an association's methods was called (the `Method` context of a report)
- `struct` **MultiparameterErrors** — The errors of one assignment (Rails `MultiparameterAssignmentErrors`)
- `struct` **NamedPool** — The pool an error of the pool itself names ([`Error::connection_pool`])
- `enum` **Op** — What a write did to a row, as the hooks see it (and [`Error::Aborted`] names it)
- `enum` **Phase** — When the connection was lost
- `type` **Result** — Result alias used across the crate
- `struct` **ScopeError** — A statement without `.on(..)` that had nothing to run on: no database is in scope, or a `Db::begin`…
- `struct` **SentBinds** — The values of a statement that failed
- `enum` **TimeoutSource** — Who raised a statement timeout
- `enum` **UseContext** — Why a deprecated association was used (Rails' `context:` of…
- `struct` **ValidationError** — One validation failure: the attribute, the kind, and what else is known about it (Rails…
- `struct` **Violation**` { constraint: Option<String>, table: Option<String>, column: Option<String>, message: String, connection_pool: Option<u64> }` — A constraint violation reported by the database
- `struct` **Warning**` { level: String, message: String, sqlstate: String, sql: String, connection_pool: Option<u64> }` — One warning a statement raised
- `fn` **humanize**`(name: &str) -> String` — `"price_estimate"` / `"PriceEstimate"` as Rails' `humanize`: `"Price estimate"`; a trailing `_id`…
- `fn` **interpolate**`(text: &str, attribute: Option<&str>, count: Option<&str>, value: Option<&str>) -> String` — Replace `%{attribute}`, `%{count}` and `%{value}` in a message (Rails' I18n interpolation of the…
- `fn` **on_unseen_scope_error**`(libraries: &[&str], report: impl Trait)` — Set what a [`ScopeError`] dropped unseen is given to: its message, and the function the statement…

### `AssociationUse`

- `fn` **message**`(self: &Self) -> String` — Rails' report message…

### `BulkMethod`

- `variant` **InsertAll** — `insert_all`
- `variant` **InsertAllBang** — `insert_all!`
- `variant` **UpsertAll** — `upsert_all`

### `ConnectReason`

- `variant` **Authentication** — The server refused the login: user, password, or `pg_hba.conf`
- `variant` **Interrupted** — The connection broke before the login finished
- `variant` **NotReady** — The server is starting up, shutting down, or recovering
- `variant` **Refused** — Nothing listens at the address: the server is down, or the host or port is wrong
- `variant` **TimedOut** — No answer before the time to wait for a connection ran out
- `variant` **Tls** — The encrypted connection could not be set up
- `variant` **TooManyClients** — The server has no connection left to give (`max_connections`)
- `variant` **UnknownDatabase** — The server has no database of this name
- `variant` **Unreachable** — The host was not found, or there is no way to it on the network
- `fn` **is_transient**`(self: Self) -> bool` — Whether the same connection can succeed a moment later, with nothing changed in the configuration

### `DatabaseError`

- `fn` **binds**`(self: &Self) -> Option<&[Value]>` — The values sent with `statement`, one per placeholder, as they were (Rails…
- `fn` **new**`(dialect: Dialect, message: impl Trait) -> Self` — An error with a message and no code, statement or pool

### `Deprecation`

- `variant` **BulkWriteWithUnpersisted** — A bulk write through a collection whose target holds unsaved records (they are kept; Rails reset…
- `fn` **message**`(self: &Self) -> String` — Rails' text

### `Dialect`

- `variant` **Postgres** — PostgreSQL: the server database
- `variant` **Sqlite** — SQLite: the embedded database, one file or memory

### `Error`

- `variant` **Aborted** — A `before_*` hook stopped the write (Rails `throw :abort`: `save` answers false, `save!` raises…
- `variant` **AsyncCanceled** — A `load_async` query was started inside an executor scope that has ended (`Db::with_executor`)…
- `variant` **AsynchronousQueryInsideTransaction** — An async aggregate (`count_async`, `sum_async`, `ids_async`, pluck, pick) was started inside an…
- `variant` **CheckViolation** — CHECK violation
- `variant` **ConcurrentMigration** — Rails `ConcurrentMigrationError`: the migration lock could not be released, another process took it
- `variant` **Configuration** — Bad URL, bad options, or misuse detected before a statement was sent
- `variant` **ConnectionLost** — The connection was lost
- `variant` **ConnectionNotDefined** — Rails `ConnectionNotDefined`: no database is registered for the connection name, shard and role…
- `variant` **ConnectionNotEstablished** — A new connection could not be opened (Rails `ConnectionNotEstablished`): the server is down…
- `variant` **Database** — Any other database error
- `variant` **DatabaseFile** — The file of a SQLite database cannot be created, opened or written: its folder is not there or not…
- `variant` **Deadlock** — The database chose this statement as a deadlock victim
- `variant` **Decode** — A stored value could not be decoded into the declared Rust type
- `variant` **DeleteRestricted** — `dependent: :restrict_with_exception`: the record still has `relation` rows (Rails…
- `variant` **DeprecatedAssociation** — A deprecated association was used while the mode is `Raise`
- `variant` **EnvironmentMismatch** — A destructive task against a database last run in another environment than the current one (Rails…
- `variant` **ExclusionViolation** — Exclusion constraint violation (PostgreSQL)
- `variant` **ExclusiveConnectionTimeout** — `disconnect` or `clear_reloadable_connections` could not get every connection back in time (Rails…
- `variant` **ForeignKeyViolation** — Foreign-key violation
- `variant` **HasOneNotSaved** — Assigning a `has_one` target (`pirate.ship = ship`) could not save the new record (…
- `variant` **InvalidMigrationTimestamp** — A migration's version is not a `YYYYMMDDHHMMSS` timestamp below tomorrow's (Rails…
- `variant` **InvalidSignature** — A signed message did not verify (Rails `ActiveSupport::MessageVerifier::InvalidSignature`)…
- `variant` **InvalidText** — A text value holds a character the database cannot read (PostgreSQL refuses a NUL in a text or JSON…
- `variant` **Io** — A file could not be read, written or removed (migration files, the schema dump and cache): the path…
- `variant` **Irreversible** — A migration cannot be reversed
- `variant` **IrreversibleOrder** — `reverse_order` on a query with no order, whose model has no `implicit_order_column` and no primary…
- `variant` **IrreversibleOrderText** — `reverse_order` of a raw order text Rails cannot reverse (a function of several arguments…
- `variant` **LockTimeout** — A lock could not be taken in time
- `variant` **MigrationDirty** — A migration stopped half way
- `variant` **MigrationLocked** — Another process holds the migration lock
- `variant` **MissingAttribute** — A column of a `Partial` record was read that the select did not name (Rails `MissingAttributeError`)
- `variant` **MissingTranslation** — No message catalog has this text (Rails `I18n::MissingTranslationData`)
- `variant` **MultiparameterAssignment** — Multiparameter attributes that could not be assigned (Rails…
- `variant` **MultipleRows** — `one()` matched more than one row
- `variant` **NestedNotFound** — Nested attributes named an id the owner does not have (Rails `RecordNotFound`: "Couldn't find Ship…
- `variant` **NoDatabase** — The database the URL names does not exist (Rails `NoDatabaseError`; PostgreSQL `3D000`)
- `variant` **NoEnvironmentInSchema** — The database has migrations but no stored environment (Rails `NoEnvironmentInSchemaError`)
- `variant` **NoMethod** — Ruby `NoMethodError` on an attribute method that is not defined (…
- `variant` **NotDestroyed** — Replacing a collection could not destroy a member that leaves it: its `before_destroy` hook stopped…
- `variant` **NotFound** — A row that had to exist does not
- `variant` **NotNullViolation** — NOT NULL violation
- `variant` **Other** — An error that is not the database's, from a callback or a block that answers this type…
- `variant` **OwnerNotDestroyed** — A `dependent = destroy_async` job ran while its owner still exists; it destroyed nothing (Rails…
- `variant` **OwnerNotSaved** — A row was to be created through a relation of an owner that is not saved, so there is no key to…
- `variant` **PasswordQueueFull** — Too many callers wait to hash or check a password already
- `variant` **PendingMigrations** — `Migrator::check_pending` found migrations that are not applied (Rails `PendingMigrationError`)…
- `variant` **PoolClosed** — The pool was closed
- `variant` **PoolTimeout** — No connection became free in time (Rails `ConnectionTimeoutError`)
- `variant` **PreparedStatementCacheExpired** — PostgreSQL refused a prepared statement because a migration changed its table ("cached plan must…
- `variant` **ProtectedEnvironment** — A destructive task against a database whose stored environment is protected (Rails…
- `variant` **ReadOnly** — A write reached a read-only connection (Rails `ActiveRecord::ReadOnlyError`, whose message is…
- `variant` **ReadonlyAttribute** — A write of a stored record would change a `#[column(readonly)]` column, which keeps the value the…
- `variant` **Refused** — A statement a protected session does not run (`Db::pinned_protected`), and why
- `variant` **ReplaceNotSaved** — Replacing a collection (`firm.accounts = [..]`) could not save one of the new members: a failed…
- `variant` **RolledBack** — `commit` was called after `set_rollback_only`; the work was rolled back
- `variant` **Scope** — A statement without `.on(..)` that had no database to run on, or that would have missed the open…
- `variant` **SerializationFailure** — Serializable or repeatable-read conflict
- `variant` **Stale** — Optimistic lock failure
- `variant` **StatementTimeout** — The statement ran past its deadline
- `variant` **StrictCustom** — A rule declared `strict = MyError` failed (Rails `strict: MyError`)
- `variant` **StrictLoading** — A record marked `strict_loading` was asked to read an association it did not preload (Rails…
- `variant` **StrictValidation** — A rule declared `strict` failed (Rails `ActiveModel::StrictValidationFailed`): the first such…
- `variant` **Suppressed** — A `create` or `update` through a `Suppressed` executor: Rails' `Model.suppress { .. }` makes the…
- `variant` **TableNotSpecified** — A class with no table (Rails `TableNotSpecified`): `columns_hash` of an abstract class
- `variant` **TooManyRecords** — Nested attributes named more records than the relation's `limit` allows (Rails…
- `variant` **TransactionAborted** — The PostgreSQL transaction is aborted; only rollback is accepted
- `variant` **TransactionIsolation** — A transaction isolation level cannot be applied: a block already inside a transaction asked for…
- `variant` **UnfilteredWrite** — `delete_all` or `update_all` on a query with no filter, without `.all_rows()`
- `variant` **UnimportedMigrations** — `SeaORM` migrated this database (Loco 1.x) and the ledger records none of the migrations it…
- `variant` **UniqueViolation** — Unique or primary-key violation
- `variant` **UnknownAttribute** — A string attribute name no column, alias or attribute of the model answers to (Rails…
- `variant` **UnknownMigrationVersion** — `up_to`, `down_to` or `Migrator::run` named a version that is not in the code (Rails…
- `variant` **UnknownPrimaryKey** — A reflection asked for the primary key of a model that has none (Rails…
- `variant` **UnmatchedMigrations** — `seaql_migrations` names migrations that are not in the code, so `Migrator::import` changed nothing
- `variant` **UnrecordedDatabase** — The database has tables but the ledger records no migration, so `Migrator::prepare` cannot tell…
- `variant` **UnstorableValue** — A value the database could not give back equal, refused before anything is stored: a decimal with…
- `variant` **Unsupported** — The dialect cannot do this
- `variant` **Validation** — Validation failed before any statement was sent
- `variant` **ValueOutOfRange** — A numeric or date value is outside the column's range
- `variant` **ValueTooLong** — A string is longer than the column allows
- `variant` **Warning** — The server raised a warning and the policy is `Raise` (Rails `SQLWarning`)
- `fn` **aborted**`(operation: Op) -> Self` — The error a `before_*` hook returns to stop the write: Rails' `throw :abort`
- `fn` **binds**`(self: &Self) -> Option<&[Value]>` — The values sent with the statement a database error came from (Rails `StatementInvalid#binds`); see…
- `fn` **connection_not_defined_text**`(connection_name: &str, shard: &str, role: &str) -> String` — Rails' message of `ConnectionNotDefined` (`connection_handler.rb:216-229`): the selector names the…
- `fn` **connection_pool**`(self: &Self) -> Option<u64>` — The pool the error came from (Rails `error.connection_pool`), comparable with `Db::pool_id`: the…
- `fn` **constraint**`(self: &Self) -> Option<&str>` — The violated constraint's name, when the database reported one
- `fn` **in_pool**`(self: Self, pool: u64) -> Self` — Record the pool the error came from, unless one is already named
- `fn` **is_not_found**`(self: &Self) -> bool` — A row that had to exist does not
- `fn` **is_retryable**`(self: &Self) -> bool` — True when sending the same work again can succeed
- `fn` **is_unique_violation**`(self: &Self) -> bool` — A unique or primary-key violation
- `fn` **label**`(self: &Self) -> &str` — A short, stable label for metrics and logs
- `fn` **not_found**`(model: &str) -> Self` — A row that had to exist does not (`NotFound` without a key to name)
- `fn` **not_found_where**`(model: &str, conditions: Option<String>) -> Self` — A row that had to exist does not, under a relation's conditions (Rails `find_by!`, `first!`…
- `fn` **other**`(error: impl Trait) -> Self` — Any other error as this one, for a callback that calls something fallible…
- `fn` **outcome_unknown**`(self: &Self) -> bool` — True when the work may or may not have been applied
- `fn` **read_only**`(sql: &str) -> Self` — A write refused on a read-only connection; `sql` is the statement that was not sent
- `fn` **relation**`(self: &Self) -> Option<Query<M>>` — The query that `sole` found more than one row for (Rails `SoleRecordExceeded#record`): count it, or…
- `fn` **statement**`(self: &Self) -> Option<&str>` — The SQL of the statement a database error came from (Rails `StatementInvalid#sql`)
- `fn` **validation**`(self: &Self) -> Option<&ValidationErrors>` — The validation failures, when validation stopped the write

### `ErrorFilter`

- `fn` **code**`(self: Self, code: &str) -> Self` — Only the failures with this [`ErrorKind::code`]
- `fn` **named**`(name: impl Trait) -> Self` — The failures filed under a name that is not a column
- `fn` **on**`(column: C) -> Self` — The failures of a column
- `fn` **option**`(self: Self, name: &str, value: impl Trait) -> Self` — Only the failures whose option `name` has this value (`count`, `value`, or one of the app's)

### `ErrorKind`

- `variant` **Accepted** — `acceptance`: the value is not an accepted one (Rails `:accepted`)
- `variant` **Blank** — `presence`: nil, empty or blank
- `variant` **Confirmation** — `confirmation`, `#[has_secure_password]`: a confirmation that differs from the attribute it confirms
- `variant` **Custom** — A message of the caller's own (`errors.add(column, "text")`, a `custom` rule)
- `variant` **Empty** — Nil or empty (Rails `:empty`, which no built-in rule files)
- `variant` **EqualTo** — `numericality(equal_to)`: not the value (Rails `:equal_to`)
- `variant` **Even** — `numericality(even)`: the number is odd
- `variant` **Exclusion** — `exclusion`: in the list
- `variant` **GreaterThan** — `numericality(greater_than)`: not above the bound (Rails `:greater_than`)
- `variant` **GreaterThanOrEqualTo** — `range(min)`: not above or at the bound
- `variant` **In** — `numericality(in = a..=b)`: outside the range (Rails `:in`, "must be in 1..5")
- `variant` **Inclusion** — `inclusion`: not in the list
- `variant` **Invalid** — `format` or `custom` said no
- `variant` **LessThan** — `numericality(less_than)`: not below the bound (Rails `:less_than`)
- `variant` **LessThanOrEqualTo** — `range(max)`: above the bound
- `variant` **Named** — A type of the app's own (Rails `errors.add(:name, :not_enough)`)
- `variant` **NotANumber** — `numericality`: the value is not a number; `value` is what was rejected (`None` for the NULL of a…
- `variant` **NotAnInteger** — `numericality(only_integer)`: a fraction (Rails `:not_an_integer`)
- `variant` **Odd** — `numericality(odd)`: the number is even
- `variant` **OtherThan** — `numericality(other_than)`: the forbidden value (Rails `:other_than`)
- `variant` **PasswordTooLong** — `#[has_secure_password]`: a password of more than 72 bytes (Rails `:password_too_long`)
- `variant` **Present** — `absence`: a value was given
- `variant` **Required** — A required `belongs_to` whose parent is missing or unset (Rails `:required`)
- `variant` **Restricted** — `dependent: :restrict_with_error`: the owner still has `relation` rows (`many`: a collection, else…
- `variant` **Taken** — `uniqueness`: another row has the value
- `variant` **TooLong** — `length(max)`: longer than `count`
- `variant` **TooShort** — `length(min)`: shorter than `count`
- `variant` **WrongLength** — `length(is)`: not exactly `count`
- `fn` **code**`(self: &Self) -> &str` — Rails' error type, the stable name an API puts in a 422 body: `blank`, `present`, `too_short`…
- `fn` **count**`(self: &Self) -> Option<String>` — The `%{count}` of the kind, when it has one
- `fn` **message**`(self: &Self) -> String` — Rails' default English message for the kind

### `Messages`

- `fn` **contains**`(self: &Self, message: &str) -> bool` — True when `message` is one of them
- `fn` **first**`(self: &Self) -> Option<&str>` — The first message
- `fn` **is_empty**`(self: &Self) -> bool` — True when the column has no message
- `fn` **iter**`(self: &Self) -> impl Trait` — The remaining messages, by reference; the list stays usable afterwards
- `fn` **len**`(self: &Self) -> usize` — How many messages remain
- `fn` **to_vec**`(self: &Self) -> Vec<&str>` — The remaining messages, owned by the caller

### `MethodKind`

- `variant` **Assign** — The writer (`tires=`, `tire=`)
- `variant` **Build** — The builder (`build_tire`)
- `variant` **Changed** — `tire_changed?`: the association's link has pending changes
- `variant` **Create** — The creator (`create_tire`)
- `variant` **Ids** — The ids reader (`tire_ids`)
- `variant` **NestedAttributes** — The nested-attributes writer (`tires_attributes=`)
- `variant` **PreviouslyChanged** — `tire_previously_changed?`: the last save changed the association's link
- `variant` **Read** — The reader or query (`tires`)
- `variant` **Reload** — `reload_tire`: the target read again
- `variant` **Reset** — `reset_tire`: the cached target forgotten (nothing is cached here, so the next read is a query)
- `variant` **SetIds** — The ids writer (`tire_ids=`)

### `MultiparameterErrors`

- `fn` **into_error**`(self: Self) -> Error` — Wrap these errors as [`crate::Error::MultiparameterAssignment`]

### `Op`

- `variant` **Create** — `INSERT`
- `variant` **Delete** — `DELETE`
- `variant` **Update** — `UPDATE`

### `Phase`

- `variant` **AutocommitWrite** — An autocommit write may or may not have been applied
- `variant` **BeforeSend** — Nothing was sent; safe to retry
- `variant` **Commit** — The commit was sent; the outcome is unknown
- `variant` **InTransaction** — Inside a transaction: the transaction is gone, its work was not committed

### `ScopeError`

- `fn` **message**`(self: &Self) -> &str` — What went wrong and how to fix it

### `TimeoutSource`

- `variant` **Client** — The client gave up waiting
- `variant` **DatabaseLocked** — SQLite: another connection kept the database locked for the whole `busy_timeout`
- `variant` **Server** — The database server cancelled the statement

### `UseContext`

- `variant` **Dependent** — `dependent:` has a side effect through it
- `variant` **Join** — A query joins its table
- `variant` **Method** — The association's own method was called (`car.deprecated_tires`)
- `variant` **Preload** — A query preloads records through it
- `variant` **Through** — It is a hop of a `through` association: `association` is the `through` one, declared on `model`
- `variant` **Touch** — `touch:` has a side effect through it

### `ValidationError`

- `fn` **attribute**`(self: &Self) -> &str` — The name the failure is filed under
- `fn` **details**`(self: &Self) -> Map<String, Value>` — Rails `error.details`: `{"error": "too_long", "count": 25}`
- `fn` **full_message**`(self: &Self) -> String` — The message after the attribute's name (Rails `error.full_message`)
- `fn` **kind**`(self: &Self) -> &ErrorKind` — Why it failed (Rails `error.type`)
- `fn` **matches**`(self: &Self, filter: &ErrorFilter) -> bool` — Rails `error.match?(:mineral, :not_enough, count: 2)`: whether everything `filter` names is so
- `fn` **message**`(self: &Self) -> String` — The message (Rails `error.message`), with the built-in English text of the kind when the caller…
- `fn` **named**`(name: impl Trait, kind: ErrorKind) -> Self` — A failure filed under a name that is not a column (`"family_members.name"`, `"base"`)
- `fn` **new**`(column: C, kind: ErrorKind) -> Self` — A failure of `kind` on a column (Rails `ActiveModel::Error.new(record, :title, :blank)`)
- `fn` **of_kind**`(self: Self, kind: ErrorKind) -> Self` — The same failure under another kind, its message unchanged (Rails…
- `fn` **on**`(self: Self, column: C) -> Self` — The same failure on another column, its message unchanged (Rails…
- `fn` **on_named**`(self: Self, name: impl Trait) -> Self` — `on` for a name that is not a column
- `fn` **options**`(self: &Self) -> Map<String, Value>` — Everything known about the failure (Rails `error.options`): the options given, the kind's `count`…
- `fn` **with_message**`(self: Self, text: impl Trait) -> Self` — Use this text instead of the kind's own (Rails `message:`)
- `fn` **with_option**`(self: Self, name: &str, value: impl Trait) -> Self` — Add an option: shown in `details`, and filled in for `%{name}` in the message
## `error_reporter`

- `struct` **Subscription** — A subscriber of [`subscribe`]; dropping it ends the subscription
- `fn` **subscribe**`(f: impl Trait) -> Subscription` — Call `f` with each reported error and its source, `"application.active_record"` in Rails and here…
## `exec`

- `struct` **AnyExec** — [`Run`]'s marker for a read: any executor runs it
- `struct` **CacheGroup** — The caches whose writes empty each other: every cache over one pool is in the pool's group (Rails…
- `struct` **CachedColumn**` { name: String, sql_type: String, null: bool, default: Option<String>, primary_key: bool, cast_type: Option<String> }` — One column of `schema_cache.columns_hash`, as `Db::columns_hash` returns it and a schema cache dump…
- `trait` **Clock** — Source of the timestamps Loco writes (`created_at`, `updated_at`)
- `struct` **ConnectOptions** — How to open a database
- `struct` **Connection** — One dedicated connection
- `struct` **CreateOptions**` { encoding: Option<String>, collation: Option<String>, ctype: Option<String>, template: Option<String>, locale_provider: Option<String>, locale: Option<String>, owner: Option<String> }` — Typed options of `CREATE DATABASE` (Rails…
- `const` **DEFAULT_CAPACITY** — How many distinct statements a cache keeps before it drops the least recently used (Rails'…
- `struct` **Db** — A cloneable handle to a connection pool
- `enum` **DefaultTimezone** — How `timestamp` values are spelled in the database (Rails `ActiveRecord.default_timezone`)
- `trait` **Executor** — Something statements can be run on
- `struct` **ExplainPayload**` { name: Option<&str>, sql: &str, binds: &[Value], failed: bool }` — A statement as the explain subscriber sees it (Rails' `sql.active_record` payload)
- `struct` **FixedClock** — A clock that always reports the same instant; for tests and replays
- `const` **IGNORED_NAMES** — Names whose statements are never collected
- `trait` **InTransaction** — An executor inside a transaction: several statements are one atomic unit
- `struct` **Locking** — [`Run`]'s marker for a row-locking read: only a `Lockable` executor runs it
- `struct` **PoolStatus**` { size: u32, idle: usize, waiting: usize }` — Pool counters
- `trait` **Primary** — An executor that reaches the primary database and may write through the typed API
- `struct` **PrimaryOnly** — [`Run`]'s marker for a write of kind `W`: only an executor that `Suits` it runs it (a `Connection`…
- `struct` **RawConnection** — What `raw_connection` answers: the connection an executor runs on, as a handle that runs a…
- `struct` **Replica** — A read-only executor
- `enum` **Role** — A database role (Rails `connected_to(role:)`)
- `struct` **RoleDb** — An executor bound to a [`Role`]; see [`Db::connected_to`]
- `const` **SQL_LOG_TARGET** — The tracing target of the SQL log; enable it with `loco_orm::sql=debug`
- `struct` **Savepoint** — An open savepoint inside a transaction
- `enum` **SessionValue** — The value of a PostgreSQL session variable (see [`ConnectOptions::session_variable`])
- `trait` **SignedFamily** — What a verifier registry needs to know about a model: its name, whether it is a base model, and the…
- `struct` **SqlLogEntry**` { duration_ms: f64, sql: &str, name: Option<&str>, cached: bool, async_lock_wait_ms: Option<f64>, binds: &str }` — One statement as Rails' `LogSubscriber#sql` receives it (…
- `enum` **StrictLoadingAction** — What a lazy association read on a strict-loading row does (Rails…
- `struct` **SystemClock** — The wall clock
- `trait` **Transact** — An executor that can run a transaction block
- `struct` **Transaction** — An open transaction
- `struct` **TransactionHandle** — A cheap, cloneable view of one transaction's [`TransactionState`] that outlives the transaction…
- `enum` **TransactionState** — Where a transaction is in its life (Rails `TransactionState`)
- `fn` **after_all_commit**`(blocks: &[&dyn QueuesCommit], f: F)` — Run `f` once every one of `blocks` has committed (Rails…
- `fn` **benchmark**`(message: &str, level: Level, body: impl Trait) -> T` — `ActiveRecord::Base.benchmark(message, level:) { .. }`: run `body`, then write `message (12.3ms)`…
- `fn` **default_transaction_isolation_level**`() -> Option<Isolation>` — The level [`with_transaction_isolation_level`] set here (Rails…
- `fn` **disable_prepared_statements**`() -> bool` — The `disable_prepared_statements` setting
- `fn` **explainable**`(sql: &str) -> bool` — `\A\s*(/\*.*\*/)?\s*(with|select|update|delete|insert)\b`, case-insensitive
- `fn` **format_sql_log**`(entry: &SqlLogEntry, colorize: bool) -> String` — Rails' debug line for a statement: `  Book Load (0.3ms)  SELECT ...  [["id", 1]]`, with `ASYNC` and…
- `fn` **pretty_plan**`(header: &str, lines: &[String]) -> String` — PostgreSQL's plan as Rails' `ExplainPrettyPrinter` writes it: the header centred over a dash rule…
- `fn` **set_disable_prepared_statements**`(on: bool)` — Rails `ActiveRecord.disable_prepared_statements = true`: every pool opened afterwards sends…
- `fn` **set_strict_strings_by_default**`(on: bool)` — The process-wide default for [`ConnectOptions::strict_strings`] (Rails…
- `fn` **set_verbose_query_logs**`(value: bool)` — `ActiveRecord.verbose_query_logs = value`: follow each statement's line with the caller's source…
- `fn` **sql_log_lines**`(entry: &SqlLogEntry, colorize: bool, source: Option<&str>) -> Vec<String>` — The lines Rails writes for a statement: the line itself, and, when verbose query logs are on, the…
- `fn` **sql_log_lines_here**`(entry: &SqlLogEntry, colorize: bool) -> Vec<String>` — [`sql_log_lines`] with the source of the caller of this function
- `fn` **transaction**`(f: F) -> Result<T, Er>` — Run `f` in a transaction on the database statements run on when none is named ([`Current`]): `Ok`…
- `fn` **transaction_with**`(options: TxOptions, f: F) -> Result<T, Er>` — [`transaction`] with `options` (Rails `transaction(isolation: ..)`): an isolation level…
- `fn` **verbose_query_logs**`() -> bool` — `ActiveRecord.verbose_query_logs`
- `fn` **with_transaction_isolation_level**`(level: Isolation, f: F) -> F::Output` — Run `f` with `level` as the isolation level of every transaction begun in it, on any pool, also of…

### `CacheGroup`

- `fn` **new**`() -> Self` — An empty group

### `Clock`

- `fn` **now**`(self: &Self) -> Timestamp` — The current instant

### `ConnectOptions`


#### `impl`

- **acquire_timeout**`(self: Self, d: Duration) -> Self`
- **advisory_locks**`(self: Self, on: bool) -> Self`
- **async_destroyer**`(self: Self, destroyer: Arc<dyn AsyncDestroyer>) -> Self`
- **async_queries**`(self: Self, enabled: bool) -> Self`
- **check_schema_cache_dump_version**`(self: Self, on: bool) -> Self`
- **client_timeout**`(self: Self, d: Duration) -> Self`
- **clock**`(self: Self, clock: impl Trait) -> Self`
- **configure_connection**`(self: Self, hook: F) -> Self`
- **copy_threshold**`(self: Self, rows: Option<usize>) -> Self`
- **database_exists**`(self: &Self) -> Result<bool>`
- **default_isolation**`(self: Self, level: Isolation) -> Self`
- **default_timezone**`(self: Self, zone: DefaultTimezone) -> Self`
- **environment**`(self: Self, name: impl Trait) -> Self`
- **foreign_keys**`(self: Self, on: bool) -> Self`
- **idle_timeout**`(self: Self, d: Option<Duration>) -> Self`
- **internal_metadata**`(self: Self, metadata: InternalMetadata) -> Self`
- **journal_mode**`(self: Self, mode: JournalMode) -> Self`
- **keepalive_interval**`(self: Self, every: Option<Duration>) -> Self`
- **lazily_load_schema_cache**`(self: Self, on: bool) -> Self`
- **lazy_pool**`(self: Self, on: bool) -> Self`
- **ledger_table**`(self: Self, name: impl Trait) -> Self`
- **lock_timeout**`(self: Self, d: Option<Duration>) -> Self`
- **max_age_jitter**`(self: Self, fraction: f64) -> Self`
- **max_connections**`(self: Self, n: u32) -> Self`
- **max_lifetime**`(self: Self, d: Option<Duration>) -> Self`
- **message_verifiers**`(self: Self, verifiers: MessageVerifiers) -> Self`
- **min_connections**`(self: Self, n: u32) -> Self`
- **new**`(url: impl Trait) -> Self`
- **on_statement**`(self: Self, hook: F) -> Self`
- **pool_identity**`(self: Self, env_name: &str, role: &str, shard: &str) -> Self`
- **pragma**`(self: Self, name: impl Trait, value: impl Trait) -> Self`
- **preconnect**`(self: Self, on: bool) -> Self`
- **prepared_statements**`(self: Self, on: bool) -> Self`
- **query_cache**`(self: Self, setting: QueryCacheSetting) -> Self`
- **query_logs**`(self: Self, logs: QueryLogs) -> Self`
- **read_only**`(self: Self, on: bool) -> Self`
- **reaping_frequency**`(self: Self, every: Option<Duration>) -> Self`
- **replica_max_connections**`(self: Self, n: u32) -> Self`
- **replica_url**`(self: Self, url: impl Trait) -> Self`
- **row_buffer_size**`(self: Self, n: usize) -> Self`
- **run_after_transaction_callbacks_in_order_defined**`(self: Self, on: bool) -> Self`
- **run_commit_callbacks_on_first_saved_instances_in_transaction**`(self: Self, on: bool) -> Self`
- **schema_cache_path**`(self: Self, path: impl Trait) -> Self`
- **schema_search_path**`(self: Self, schemas: &[&str]) -> Self`
- **schema_search_path_sql**`(self: Self, path: &str) -> Self`
- **session_pooler**`(self: Self, on: bool) -> Self`
- **session_variable**`(self: Self, name: impl Trait, value: SessionValue) -> Self`
- **shared_cache**`(self: Self, on: bool) -> Self`
- **statement_cache_capacity**`(self: Self, n: usize) -> Self`
- **statement_timeout**`(self: Self, d: Option<Duration>) -> Self`
- **strict_strings**`(self: Self, on: bool) -> Self`
- **synchronous**`(self: Self, mode: Synchronous) -> Self`
- **test_before_acquire**`(self: Self, on: bool) -> Self`
- **warnings**`(self: &Self) -> Vec<String>`

### `Connection`


#### `impl`

- **advisory_lock**`(self: &Self, key: i64) -> Result<bool>`
- **advisory_lock_wait**`(self: &Self, key: i64) -> Result<()>`
- **begin_transaction**`(self: &Self)`
- **clean**`(self: &Self)`
- **commit_transaction**`(self: &Self) -> Result<()>`
- **disconnect**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **id**`(self: &Self) -> ConnectionId`
- **is_active**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **is_verified**`(self: &Self) -> bool`
- **materialize_transactions**`(self: &Self) -> Result<()>`
- **raw_connection**`(self: &Self) -> Result<RawConnection<Self>>`
- **raw_transaction_open**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **reconnect**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **reconnect_restoring_transactions**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **release_advisory_lock**`(self: &Self, key: i64) -> Result<bool>`
- **reset**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **retire**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **rollback_transaction**`(self: &Self) -> Result<()>`
- **seconds_since_last_activity**`(self: &Self) -> Option<f64>`
- **set_last_activity_ago**`(self: &Self, ago: Duration)`
- **set_session_auth**`(self: &Self, user: Option<&str>) -> Pin<Box<dyn Future + Send>>`
- **transaction**`(self: &Self, f: F) -> Result<T>`
- **transaction_open**`(self: &Self) -> bool`
- **verify**`(self: &Self) -> Pin<Box<dyn Future + Send>>`

### `CreateOptions`

- `fn` **render**`(self: &Self) -> String` — The `WITH` clause (without the keyword): each given option as `NAME='value'`, values quoted as SQL…

### `Db`


#### `impl`

- **acquire**`(self: &Self) -> Result<Connection>`
- **acquire_role**`(self: &Self, role: Role) -> Result<Connection>`
- **action_on_strict_loading_violation**`(self: &Self) -> StrictLoadingAction`
- **add_all_to_schema_cache**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **advisory_locks_enabled**`(self: &Self) -> bool`
- **after_commit**`(self: &Self, f: F)`
- **async_destroyer**`(self: &Self) -> Option<Arc<dyn AsyncDestroyer>>`
- **async_enabled**`(self: &Self) -> bool`
- **begin**`(self: &Self) -> Result<Transaction>`
- **begin_with**`(self: &Self, options: TxOptions) -> Result<Transaction>`
- **canceller**`(self: &Self) -> Result<Canceller>`
- **charset**`(self: &Self) -> Result<String>`
- **check_schema**`(self: &Self) -> Result<Vec<Drift>>`
- **clear_query_logs**`(self: &Self)`
- **clear_schema_cache**`(self: &Self)`
- **clear_statement_cache**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **close**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **collation**`(self: &Self) -> Result<Option<String>>`
- **collect_explainable**`(self: &Self, registry: &Arc<ExplainRegistry>)`
- **column_names**`(self: &Self, table: impl Trait) -> Result<Vec<String>>`
- **columns_hash**`(self: &Self, table: impl Trait) -> Result<Arc<Vec<CachedColumn>>>`
- **columns_hash_cached**`(self: &Self, table: impl Trait) -> bool`
- **connect**`(url: &str) -> Pin<Box<dyn Future + Send>>`
- **connect_with**`(options: ConnectOptions) -> Pin<Box<dyn Future + Send>>`
- **connected_to**`(self: &Self, role: Role) -> RoleDb`
- **connection_pool**`(self: &Self) -> PoolHandle`
- **create_database**`(url: &str, options: Option<&str>) -> Pin<Box<dyn Future + Send>>`
- **create_database_options**`(url: &str, options: &CreateOptions) -> Pin<Box<dyn Future + Send>>`
- **create_database_with**`(url: &str, options: &CreateDatabase) -> Pin<Box<dyn Future + Send>>`
- **database_exists**`(url: &str) -> Pin<Box<dyn Future + Send>>`
- **default_isolation**`(self: &Self) -> Option<Isolation>`
- **default_timezone**`(self: &Self) -> DefaultTimezone`
- **deprecated_associations**`(self: &Self) -> DeprecatedAssociations`
- **dialect**`(self: &Self) -> Dialect`
- **drop_database**`(url: &str) -> Pin<Box<dyn Future + Send>>`
- **drop_database_forced**`(url: &str) -> Pin<Box<dyn Future + Send>>`
- **dump_schema**`(self: &Self, options: &DumpOptions) -> Pin<Box<dyn Future + Send>>`
- **dump_schema_cache**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **dump_schema_versions**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **enable_lazy_transactions**`(self: &Self)`
- **finish_callbacks**`(self: &Self)`
- **flush_idle**`(self: &Self, keep: usize) -> Pin<Box<dyn Future + Send>>`
- **internal_metadata**`(self: &Self) -> InternalMetadata`
- **is_pinned**`(self: &Self) -> bool`
- **lease_slot**`(self: &Self, id: u64) -> Result<()>`
- **ledger_table_name**`(self: &Self) -> &str`
- **load_schema_cache**`(self: &Self, text: &str) -> Pin<Box<dyn Future + Send>>`
- **log_statements**`(self: &Self)`
- **now**`(self: &Self) -> Timestamp`
- **on_callback_error**`(self: &Self, observer: F)`
- **on_deprecated_association**`(self: &Self, hook: F)`
- **on_instantiation**`(self: &Self, hook: F)`
- **on_statement**`(self: &Self, hook: F)`
- **on_statement_fallible**`(self: &Self, hook: F)`
- **on_statement_when**`(self: &Self, wants: W, hook: F)`
- **on_statement_with_cached**`(self: &Self, hook: F)`
- **on_strict_loading_violation**`(self: &Self, hook: F)`
- **on_transaction**`(self: &Self, hook: F)`
- **ping**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **pinned**`(self: &Self) -> Result<Self>`
- **pinned_protected**`(self: &Self, protection: Protection) -> Result<Self>`
- **pool_id**`(self: &Self, role: Role) -> u64`
- **pool_status**`(self: &Self) -> PoolStatus`
- **prepared_statements**`(self: &Self) -> Vec<String>`
- **prepared_statements_enabled**`(self: &Self) -> bool`
- **prepopulate**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **protection**`(self: &Self) -> Option<Protection>`
- **protection_lost**`(self: &Self) -> Option<String>`
- **query_cache**`(self: &Self) -> Cached<Self>`
- **raw_connection**`(self: &Self) -> RawConnection<Self>`
- **refresh_materialized_view**`(self: &Self, concurrently: bool) -> Result<()>`
- **replica**`(self: &Self) -> Replica`
- **replica_pool_status**`(self: &Self) -> Option<PoolStatus>`
- **reset_callbacks**`(self: &Self)`
- **reset_column_information**`(self: &Self, table: impl Trait)`
- **reset_key_sequence**`(self: &Self) -> Result<()>`
- **routed_by**`(self: &Self, registry: Registry) -> Self`
- **savepoint**`(self: &Self, name: &str) -> Result<Savepoint>`
- **schema_cache_loaded**`(self: &Self) -> bool`
- **schema_cache_size**`(self: &Self) -> usize`
- **schema_cache_version**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **scope**`(self: &Self, fut: F) -> impl Trait`
- **scope_with**`(self: &Self, make: impl Trait) -> impl Trait`
- **set_action_on_strict_loading_violation**`(self: &Self, action: StrictLoadingAction)`
- **set_callback**`(self: &Self, phase: CallbackPhase, name: &str, on: Option<Op>, run: impl Trait)`
- **set_deprecated_associations**`(self: &Self, config: DeprecatedAssociations)`
- **set_error_on_ignored_order**`(self: &Self, on: bool)`
- **set_message_verifiers**`(self: &Self, verifiers: MessageVerifiers)`
- **set_query_logs**`(self: &Self, logs: QueryLogs)`
- **set_run_after_transaction_callbacks_in_order_defined**`(self: &Self, on: bool)`
- **set_run_commit_callbacks_on_first_saved_instances_in_transaction**`(self: &Self, on: bool)`
- **set_schema_cache_path**`(self: &Self, path: impl Trait)`
- **shared_cache**`(self: &Self) -> bool`
- **skip_callback**`(self: &Self, phase: CallbackPhase, name: &str)`
- **supports_concurrent_connections**`(self: &Self) -> bool`
- **supports_extensions**`(self: &Self) -> bool`
- **sync_scope**`(self: &Self, f: impl Trait) -> R`
- **take_refusals**`(self: &Self) -> Vec<String>`
- **transaction**`(self: &Self, f: F) -> Result<T, Er>`
- **transaction_with**`(self: &Self, options: TxOptions, f: F) -> Result<T, Er>`
- **unpin**`(self: &Self) -> Result<bool>`
- **unprepared_statement**`(self: &Self, future: F) -> F::Output`
- **warnings**`(self: &Self, policy: impl Trait) -> WarningPolicy`
- **with_default_isolation**`(self: &Self, level: Isolation) -> Result<Self>`
- **with_executor**`(self: &Self, app: impl Trait) -> Result<T, Er>`
- **with_lock**`(self: &Self, record: &M, options: TxOptions, f: F) -> Result<T, Er>`
- **with_query_context**`(self: &Self, context: QueryContext) -> Db`
- **with_raw_connection**`(self: &Self, retry: Option<Retry>, f: F) -> Result<T>`

### `DefaultTimezone`

- `variant` **Local** — The process time zone (`TZ`): SQLite stores and reads local wall time, an inlined timestamp literal…
- `variant` **Utc** — UTC wall time (the default)

### `Executor`

- `fn` **cached**`(self: &Self, f: F) -> impl Trait` — Run `f` with a query cache over this executor: repeated reads inside the block are answered from…
- `fn` **dialect**`(self: &Self) -> Dialect` — The dialect
- `fn` **now**`(self: &Self) -> Timestamp` — The clock, truncated to microseconds
- `fn` **transaction_isolation**`(self: &Self) -> Option<Isolation>` — Rails `current_transaction.isolation`: the isolation level of the transaction (or savepoint)…
- `fn` **transaction_uuid**`(self: &Self) -> Option<String>` — Rails `current_transaction.uuid`: the UUID of the transaction (or savepoint) statements run in…

### `PoolStatus`

- `fn` **busy**`(self: &Self) -> usize` — Open connections in use (`size - idle`; Rails' `busy`)

### `RawConnection<E>`

- `fn` **execute**`(self: &Self, sql: &str) -> Result<u64>` — Run one statement on the connection; the number of rows it affected

### `Role`

- `variant` **Named** — A role the application names (Rails `connected_to(role: :secondary)`): it is registered with a…
- `variant` **Reading** — The replica: reads only
- `variant` **Writing** — The primary: reads and writes

### `RoleDb`

- `fn` **role**`(self: &Self) -> Role` — The role this executor is bound to

### `Savepoint`

- `fn` **after_commit**`(self: &Self, f: F)` — Run `f` after the enclosing transaction commits
- `fn` **after_rollback**`(self: &Self, f: F)` — Run `f` when this savepoint, or the transaction around it, rolls back
- `fn` **begin_savepoint**`(self: &Self) -> Result<Savepoint>` — Open a nested savepoint and return its guard
- `fn` **commit**`(self: Self) -> Result<()>` — `RELEASE SAVEPOINT`
- `fn` **is_joinable**`(self: &Self) -> bool` — Rails `current_transaction.joinable?` for this block: `false` when it was opened with…
- `fn` **isolation**`(self: &Self) -> Option<Isolation>` — The isolation level of the transaction this savepoint is in (a savepoint has none of its own)
- `fn` **release**`(self: Self) -> Result<()>` — `RELEASE SAVEPOINT` (Rails `release_savepoint`): what was written since stays, as part of the…
- `fn` **rollback**`(self: Self) -> Result<()>` — `ROLLBACK TO SAVEPOINT`
- `fn` **rollback_to**`(self: &Self) -> Result<()>` — `ROLLBACK TO SAVEPOINT`: undo what was written since this savepoint opened and keep it open (Rails…
- `fn` **savepoint**`(self: &Self, name: &str) -> Result<Savepoint>` — Open a nested savepoint under a name, see [`Transaction::savepoint`]
- `fn` **savepoint_name**`(self: &Self) -> String` — The savepoint's name as Rails reports it (`current_transaction.savepoint_name`): a block savepoint…
- `fn` **scope**`(self: &Self, fut: F) -> impl Trait` — [`Transaction::scope`]: run `fut` with this savepoint as the executor statements use when none is…
- `fn` **set_rollback_only**`(self: &Self)` — Make the savepoint block roll back while still returning its `Ok` value
- `fn` **transaction**`(self: &Self, f: F) -> Result<T, Er>` — Run `f` in a nested savepoint: `Ok` releases it, `Err` rolls back to it
- `fn` **transaction_with**`(self: &Self, options: TxOptions, f: F) -> Result<T, Er>` — A nested block with options, see [`Transaction::transaction_with`]
- `fn` **with_lock**`(self: &Self, record: &M, options: TxOptions, f: F) -> Result<T, Er>` — `Transaction::with_lock` one level in

### `SessionValue`

- `variant` **Default** — The server's own value (Rails' `:default`)
- `variant` **Off** — `off`
- `variant` **On** — `on`
- `variant` **Text** — Any other value, sent as text
- `variant` **Unset** — Not set at all (Rails' `nil`): a no-op
- `fn` **text**`(value: impl Trait) -> Self` — A text value

### `SignedFamily`

- `fn` **base_name**`() -> &str` — The name of the root of the model's family
- `fn` **is_base**`() -> bool` — The model is the root of its family
- `fn` **name_of**`() -> &str` — The model's own name

### `StrictLoadingAction`

- `variant` **Log** — Run the read and report it to `Db::on_strict_loading_violation`
- `variant` **Raise** — Fail with `Error::StrictLoading`

### `Transact`

- `fn` **transaction**`(self: &Self, f: F) -> impl Trait` — Run `f` atomically: `Ok` keeps its writes, `Err` undoes them

### `Transaction`


#### `impl`

- **after_commit**`(self: &Self, f: F)`
- **after_rollback**`(self: &Self, f: F)`
- **begin_savepoint**`(self: &Self) -> Result<Savepoint>`
- **commit**`(self: Self) -> Result<()>`
- **handle**`(self: &Self) -> TransactionHandle`
- **is_invalidated**`(self: &Self) -> bool`
- **is_joinable**`(self: &Self) -> bool`
- **isolation**`(self: &Self) -> Option<Isolation>`
- **materialize**`(self: &Self) -> Result<()>`
- **raw_connection**`(self: &Self) -> Result<RawConnection<Self>>`
- **rollback**`(self: Self) -> Result<()>`
- **savepoint**`(self: &Self, name: &str) -> Result<Savepoint>`
- **scope**`(self: &Self, fut: F) -> impl Trait`
- **set_rollback_only**`(self: &Self)`
- **state**`(self: &Self) -> TransactionState`
- **transaction**`(self: &Self, f: F) -> Result<T, Er>`
- **transaction_with**`(self: &Self, options: TxOptions, f: F) -> Result<T, Er>`
- **uuid**`(self: &Self) -> &str`
- **uuid_if_computed**`(self: &Self) -> Option<&str>`
- **with_lock**`(self: &Self, record: &M, options: TxOptions, f: F) -> Result<T, Er>`
- **with_raw_connection**`(self: &Self, f: F) -> Result<T>`

### `TransactionHandle`

- `fn` **state**`(self: &Self) -> TransactionState` — The state now

### `TransactionState`

- `variant` **Committed** — `COMMIT` went out
- `variant` **Open** — Still open: statements can run on it
- `variant` **RolledBack** — Rolled back, by choice or because the commit failed
## `expr`

- `trait` **Alias** — Naming a select-list entry, available on every expression
- `trait` **Array** — Array operators, available on every expression whose type is a `Vec<T>` array column
- `trait` **ArrayFuncs** — `array_append`, `array_prepend`, `array_remove`, `array_cat` and `cardinality`, on every `Vec<T>`…
- `trait` **Bits** — Bitwise operators, available on every integer expression
- `enum` **Bound** — One end of a window [`Frame`]
- `struct` **Case** — A `CASE` with at least one arm, over scope `S`, of type `T`
- `struct` **CaseOf** — A `CASE operand` with at least one arm, over scope `S`, of type `T`
- `struct` **CaseOfStart** — A `CASE operand` with no arm yet; see [`case_of`]
- `struct` **CaseStart** — A `CASE` with no arm yet; see [`case`]
- `type` **Coalesced** — The expression `coalesce_of(X, Y)` builds
- `trait` **Compare** — Comparison and ordering methods, available on every expression
- `struct` **Cond** — A boolean condition over scope `S`
- `trait` **Dimension** — One dimension of a grouping: a column or expression, or a parenthesised group of them built by…
- `struct` **Expr** — A typed expression over scope `S`
- `struct` **Frame** — The frame of a [`Window`]: which rows around the current one a window function sees
- `struct` **GroupingElement** — A `GROUP BY` element that groups by several dimensions at once (PostgreSQL's `CUBE`, `ROLLUP` and…
- `trait` **JsonDoc** — Operators of a `Json<T>` expression
- `trait` **JsonPath** — Typed reads into a `Json<T>` expression, on both dialects
- `struct` **LikePattern** — A `LIKE` pattern: text with the wildcards `%` and `_`, and optionally the character that escapes…
- `trait` **RawKey** — The stored value of a key, available on every `Id` expression
- `trait` **RowCompare** — Row values (Rails `where([:a, :b] => [[1, 2], [3, 4]])`): a tuple of two to four expressions is…
- `struct` **Sort** — An `ORDER BY` term over scope `S`
- `trait` **Text** — Text matching, available on every text expression
- `struct` **Together** — Several columns that form one dimension: `CUBE ((a, b), c)` rather than `CUBE (a, b, c)`
- `struct` **Window** — The window of a window function, over the rows of a query with scope `S`…
- `struct` **WindowFn** — A window function that still needs its window: finish it with `over(..)`
- `fn` **abs**`(expr: X) -> Expr<X::Scope, X::Type, X::Null>` — `ABS(expr)`: Arel's `NamedFunction.new("abs", [column])`
- `fn` **add_days**`(expr: X, days: i32) -> Expr<X::Scope, Date, X::Null>` — A date moved by `days` whole days, negative to go back: `date(x, '+1 day')` on SQLite…
- `fn` **aliased**`(name: C) -> Expr<(), C::Type, C::Null>` — The select-list entry that was named `name` with [`Alias::as_`], for `order`: `ORDER BY name`
- `fn` **as_db**`(expr: X) -> Expr<X::Scope, A::Db, X::Null>` — The stored value of an attribute column, for SQL that works on it (`price * 2`); the inverse of…
- `fn` **avg**`(expr: X) -> Expr<Agg<X::Scope>, f64, Nullable>` — `AVG(expr)` as a double; NULL over no rows
- `fn` **avg_decimal**`(expr: X) -> Expr<Agg<X::Scope>, Decimal, Nullable>` — `AVG(expr)` as a [`Decimal`], sent as written (no cast); NULL over no rows
- `fn` **avg_distinct**`(expr: X) -> Expr<Agg<X::Scope>, f64, Nullable>` — `AVG(DISTINCT expr)` as a double: each value counted once
- `fn` **avg_distinct_decimal**`(expr: X) -> Expr<Agg<X::Scope>, Decimal, Nullable>` — `AVG(DISTINCT expr)` as a [`Decimal`], sent as written: Rails' `distinct.average(:col)` of an…
- `fn` **avg_interval**`(expr: X) -> Expr<Agg<X::Scope>, PgInterval, Nullable>` — `AVG(expr)` of an interval column, an interval (Rails averages an interval column to a duration)…
- `fn` **case**`() -> CaseStart` — `CASE WHEN …`: add arms with `when`, then finish with `otherwise` or `end`
- `fn` **case_of**`(operand: X) -> CaseOfStart<X>` — `CASE operand WHEN candidate THEN value …`: the operand is compared with each candidate in turn
- `fn` **cast**`(expr: X) -> Expr<X::Scope, T, X::Null>` — `CAST(expr AS T)`: the expression read as the SQL type of `T`
- `fn` **coalesce**`(expr: X, fallback: V) -> Expr<X::Scope, X::Type, NotNull>` — `COALESCE(expr, fallback)`: never NULL
- `fn` **coalesce_joined**`(expr: X, fallback: V) -> Expr<Agg<X::Scope>, X::Type, NotNull>` — `COALESCE(expr, fallback)` over a column of a left-joined table: never NULL, and read as the…
- `fn` **coalesce_of**`(first: X, fallback: Y) -> Coalesced<X, Y>` — `COALESCE(a, b)` of two expressions: `a` unless it is NULL, else `b` (the fallback is an…
- `fn` **collate**`(expr: X, collation: Collation) -> Expr<X::Scope, String, X::Null>` — `expr COLLATE collation`: compare, sort or group text under a collation for one statement (Arel's…
- `fn` **concat**`(parts: L) -> Expr<L::Scope, String, L::Null>` — `a || b || …`: the pieces joined into one text
- `fn` **count**`() -> Expr<Agg<()>, i64, NotNull>` — `COUNT(*)`
- `fn` **count_distinct**`(expr: X) -> Expr<Agg<X::Scope>, i64, NotNull>` — `COUNT(DISTINCT expr)`
- `fn` **count_of**`(expr: X) -> Expr<Agg<X::Scope>, i64, NotNull>` — `COUNT(expr)`: the rows where `expr` is not NULL
- `fn` **cube**`(dimensions: D) -> GroupingElement<D::Scope>` — `CUBE (a, b, ..)`: a group for every combination of the dimensions (PostgreSQL)
- `fn` **date**`(expr: X) -> Expr<X::Scope, Date, X::Null>` — The calendar date of a timestamp or date expression: `date(x)` on SQLite, `CAST(x AS DATE)` on…
- `fn` **date_trunc**`(unit: TruncUnit, expr: X) -> Expr<X::Scope, Timestamp, X::Null>` — A timestamp cut down to the start of its hour, day, month or year: `date_trunc` on PostgreSQL…
- `fn` **days_between**`(later: A, earlier: B) -> Expr<A::Scope, i64, Nullable>` — Whole days from `earlier` to `later` (`later - earlier`, truncated toward zero)
- `fn` **dense_rank**`() -> WindowFn<(), i64, NotNull>` — `DENSE_RANK()`: ties share a rank, with no gaps
- `fn` **extract**`(part: DatePart, expr: X) -> Expr<X::Scope, i64, Nullable>` — `EXTRACT(part FROM expr)`: Arel's `Attribute#extract`
- `fn` **first_value**`(expr: X) -> WindowFn<X::Scope, X::Type, X::Null>` — `FIRST_VALUE(expr)`: `expr` in the first row of the window frame
- `fn` **function**`(name: &str, args: impl Trait) -> Expr<(), T, Nullable>` — A function the caller names (Rails `Arel::Nodes::NamedFunction`)…
- `fn` **greatest**`(expr: X, other: V) -> Expr<X::Scope, X::Type, NotNull>` — The larger of an expression and a value, row by row (`GREATEST(x, v)`; SQLite's scalar `MAX(x, v)`)
- `fn` **grouping_sets**`(dimensions: D) -> GroupingElement<D::Scope>` — `GROUPING SETS (a, b, ..)`: a group for each listed dimension (PostgreSQL)
- `fn` **infix**`(left: L, operator: &str, right: R) -> Expr<R::Out, T, Nullable>` — An operator the caller names between two expressions (Rails `Arel::Nodes::InfixOperation`)…
- `fn` **joined**`(expr: X) -> Expr<M, X::Type, X::Null>` — A value read from a table the query joins, written as a value of the table being updated (…
- `fn` **json_text**`(doc: X, key: &str) -> Expr<X::Scope, String, Nullable>` — The text of one top-level key of a JSON document: `JsonPath::text_at(&[key])`
- `fn` **lag**`(expr: X) -> WindowFn<X::Scope, X::Type, Nullable>` — `LAG(expr)`: the value in the previous row of the window; NULL in the first
- `fn` **lag_by**`(expr: X, offset: i32) -> WindowFn<X::Scope, X::Type, Nullable>` — `LAG(expr, offset)`: the value `offset` rows back in the window; NULL before the first
- `fn` **lag_or**`(expr: X, offset: i32, default: X::Type) -> WindowFn<X::Scope, X::Type, NotNull>` — `LAG(expr, offset, default)`: like [`lag_by`], with `default` instead of NULL
- `fn` **last_value**`(expr: X) -> WindowFn<X::Scope, X::Type, X::Null>` — `LAST_VALUE(expr)`: `expr` in the last row of the window frame
- `fn` **lead**`(expr: X) -> WindowFn<X::Scope, X::Type, Nullable>` — `LEAD(expr)`: the value in the next row of the window; NULL in the last
- `fn` **lead_by**`(expr: X, offset: i32) -> WindowFn<X::Scope, X::Type, Nullable>` — `LEAD(expr, offset)`: the value `offset` rows ahead in the window; NULL after the last
- `fn` **lead_or**`(expr: X, offset: i32, default: X::Type) -> WindowFn<X::Scope, X::Type, NotNull>` — `LEAD(expr, offset, default)`: like [`lead_by`], with `default` instead of NULL
- `fn` **least**`(expr: X, other: V) -> Expr<X::Scope, X::Type, NotNull>` — The smaller of an expression and a value, row by row (`LEAST(x, v)`; SQLite's scalar `MIN(x, v)`)
- `fn` **length**`(expr: X) -> Expr<X::Scope, i64, X::Null>` — `length(expr)` in characters
- `fn` **lower**`(expr: X) -> Expr<X::Scope, String, X::Null>` — `lower(expr)`
- `fn` **ltrim**`(expr: X) -> Expr<X::Scope, String, X::Null>` — `ltrim(expr)`: the text without its leading spaces
- `fn` **max**`(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable>` — `MAX(expr)`; NULL over no rows
- `fn` **max_distinct**`(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable>` — `MAX(DISTINCT expr)`; NULL over no rows
- `fn` **min**`(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable>` — `MIN(expr)`; NULL over no rows
- `fn` **min_distinct**`(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable>` — `MIN(DISTINCT expr)`; NULL over no rows
- `fn` **ntile**`(buckets: i32) -> WindowFn<(), i32, NotNull>` — `NTILE(n)`: splits the window's rows into `n` ordered buckets, numbered from 1
- `fn` **null**`() -> Expr<(), T, Nullable>` — A typed SQL `NULL` as an expression: `null::<i64>()` is a nullable `i64`, written as the literal…
- `fn` **prefix**`(operator: &str, expr: X) -> Expr<X::Scope, T, Nullable>` — An operator the caller names in front of an expression (Rails `Arel::Nodes::UnaryOperation`)…
- `fn` **rank**`() -> WindowFn<(), i64, NotNull>` — `RANK()`: ties share a rank and leave a gap after it
- `fn` **raw_expr**`(text: &str) -> Expr<(), T, Nullable>` — A raw SQL fragment as a select-list expression (Rails `select("title AS custom_title")`): the text…
- `fn` **rollup**`(dimensions: D) -> GroupingElement<D::Scope>` — `ROLLUP (a, b, ..)`: a group for every prefix of the dimensions (PostgreSQL)
- `fn` **round**`(expr: X, digits: i32) -> Expr<X::Scope, X::Type, X::Null>` — `ROUND(expr, digits)`: the value rounded half away from zero to `digits` places, as SQLite's…
- `fn` **round_mode**`(expr: X, digits: i32, mode: RoundMode) -> Expr<X::Scope, X::Type, X::Null>` — `expr` rounded to `digits` places by `mode`: the modes `round` (half away from zero) does not…
- `fn` **row_number**`() -> WindowFn<(), i64, NotNull>` — `ROW_NUMBER()`: 1, 2, 3 … in the window's order
- `fn` **rtrim**`(expr: X) -> Expr<X::Scope, String, X::Null>` — `rtrim(expr)`: the text without its trailing spaces
- `fn` **sanitize_like**`(text: &str, escape: char) -> String` — Rails `sanitize_sql_like(string, escape_character)`: `%`, `_` and the escape character itself get…
- `fn` **seconds_between**`(later: A, earlier: B) -> Expr<(A::Scope, B::Scope), i64, Nullable>` — Whole seconds from `earlier` to `later`…
- `fn` **sum**`(expr: X) -> Expr<Agg<X::Scope>, X::Type::Sum, Nullable>` — `SUM(expr)`; NULL over no rows
- `fn` **sum_distinct**`(expr: X) -> Expr<Agg<X::Scope>, X::Type::Sum, Nullable>` — `SUM(DISTINCT expr)`: each value counted once
- `fn` **together**`(columns: T) -> Together<T>` — A parenthesised group of columns taken as one dimension of [`cube`], [`rollup`] or [`grouping_sets`]
- `fn` **trim**`(expr: X) -> Expr<X::Scope, String, X::Null>` — `trim(expr)`: the text without leading or trailing spaces
- `fn` **typed_as**`(expr: X) -> Expr<X::Scope, Attr<A>, X::Null>` — Read an expression through an attribute type, with no change to the SQL: Rails types a plucked…
- `fn` **unqualified_column**`(name: &str) -> Expr<(), T, Nullable>` — A column named by a bare symbol that the model does not declare (Rails…
- `fn` **upper**`(expr: X) -> Expr<X::Scope, String, X::Null>` — `upper(expr)`
- `fn` **val**`(value: T) -> Expr<(), T, NotNull>` — A bound value as an expression

### `Alias`

- `fn` **as_**`(self: Self, name: C) -> Expr<Self::Scope, Self::Type, Self::Null>` — `self AS name` in a select list

### `Array`

- `fn` **all**`(self: Self, value: V) -> Cond<V::Out>` — `value = ALL(self)`: every element of the array equals the value (true for an empty array)
- `fn` **any**`(self: Self, value: V) -> Cond<V::Out>` — `value = ANY(self)`: the value is an element of the array
- `fn` **contains**`(self: Self, values: V) -> Cond<V::Out>` — `self @> values`: the array holds every one of the values
- `fn` **overlaps**`(self: Self, values: V) -> Cond<V::Out>` — `self && values`: the array holds at least one of the values

### `ArrayFuncs`

- `fn` **array_append**`(self: Self, value: V) -> Expr<Self::Scope, Self::Type, Self::Null>` — `array_append(self, value)`
- `fn` **array_cat**`(self: Self, other: V) -> Expr<Self::Scope, Self::Type, Self::Null>` — `array_cat(self, other)`
- `fn` **array_prepend**`(self: Self, value: V) -> Expr<Self::Scope, Self::Type, Self::Null>` — `array_prepend(value, self)`
- `fn` **array_remove**`(self: Self, value: V) -> Expr<Self::Scope, Self::Type, Self::Null>` — `array_remove(self, value)`: every element equal to the value goes
- `fn` **cardinality**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — `cardinality(self)`: the number of elements (0 for an empty array)

### `Bits`

- `fn` **bit_and**`(self: Self, v: V) -> Expr<V::Out, Self::Type, Self::Null::Or>` — `self & v`: the bits set in both
- `fn` **bit_not**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `~self`: every bit flipped
- `fn` **bit_or**`(self: Self, v: V) -> Expr<V::Out, Self::Type, Self::Null::Or>` — `self | v`: the bits set in either
- `fn` **bit_xor**`(self: Self, v: V) -> Expr<V::Out, Self::Type, Self::Null::Or>` — The bits set in exactly one of the two: `self # v` on PostgreSQL; SQLite has no XOR operator and…
- `fn` **shift_left**`(self: Self, bits: V) -> Expr<V::Out, Self::Type, Self::Null::Or>` — `self << bits`
- `fn` **shift_right**`(self: Self, bits: V) -> Expr<V::Out, Self::Type, Self::Null::Or>` — `self >> bits`; the sign bit is kept (an arithmetic shift) on both dialects

### `Bound`

- `variant` **CurrentRow** — The current row
- `variant` **Following** — So many rows (or groups, or units of the ordering value) after the current row
- `variant` **Preceding** — So many rows (or groups, or units of the ordering value) before the current row
- `variant` **UnboundedFollowing** — The last row of the partition
- `variant` **UnboundedPreceding** — The first row of the partition

### `Case<S, T, N>`

- `fn` **end**`(self: Self) -> Expr<S, T, Nullable>` — `END` with no `ELSE`: NULL when no arm matches
- `fn` **otherwise**`(self: Self, value: V) -> Expr<V::Out, T, N::Or>` — `ELSE value END`: the value when no arm matches
- `fn` **when**`(self: Self, cond: Cond<C>, value: V) -> Case<(C, V::Out), T, N::Or>` — Another `WHEN cond THEN value`; arms are tried in the order written

### `CaseOf<X, S, T, N>`

- `fn` **end**`(self: Self) -> Expr<S, T, Nullable>` — `END` with no `ELSE`: NULL when no candidate matches
- `fn` **otherwise**`(self: Self, value: V) -> Expr<V::Out, T, N::Or>` — `ELSE value END`: the value when no candidate matches
- `fn` **when**`(self: Self, candidate: W, value: V) -> CaseOf<X, (W::Out, V::Out), T, N::Or>` — Another `WHEN candidate THEN value`; arms are tried in the order written

### `CaseOfStart<X>`

- `fn` **when**`(self: Self, candidate: W, value: V) -> CaseOf<X, (W::Out, V::Scope), V::Type, V::Null>` — `WHEN candidate THEN value`

### `CaseStart`

- `fn` **when**`(self: Self, cond: Cond<C>, value: V) -> Case<(C, V::Scope), V::Type, V::Null>` — `WHEN cond THEN value`

### `Compare`


#### `trait Compare`

- **asc**`(self: Self) -> Sort<Self::Scope, (Self::Type, Self::Null)>`
- **between**`(self: Self, low: A, high: B) -> Cond<Self::Scope>`
- **desc**`(self: Self) -> Sort<Self::Scope, (Self::Type, Self::Null)>`
- **eq**`(self: Self, v: V) -> Cond<V::Out>`
- **ge**`(self: Self, v: V) -> Cond<V::Out>`
- **gt**`(self: Self, v: V) -> Cond<V::Out>`
- **in_list**`(self: Self, values: L) -> Cond<Self::Scope>`
- **in_list_nullable**`(self: Self, values: L) -> Cond<Self::Scope>`
- **in_range**`(self: Self, range: R) -> Cond<Self::Scope>`
- **in_values**`(self: Self, values: L) -> Cond<Self::Scope>`
- **is**`(self: Self, v: Option<V>) -> Cond<Self::Scope>`
- **is_distinct_from**`(self: Self, v: V) -> Cond<V::Out>`
- **is_not_distinct_from**`(self: Self, v: V) -> Cond<V::Out>`
- **is_not_null**`(self: Self) -> Cond<Self::Scope>`
- **is_null**`(self: Self) -> Cond<Self::Scope>`
- **le**`(self: Self, v: V) -> Cond<V::Out>`
- **lt**`(self: Self, v: V) -> Cond<V::Out>`
- **ne**`(self: Self, v: V) -> Cond<V::Out>`
- **not_in_list**`(self: Self, values: L) -> Cond<Self::Scope>`
- **not_in_range**`(self: Self, range: R) -> Cond<Self::Scope>`
- **not_in_values**`(self: Self, values: L) -> Cond<Self::Scope>`

### `Cond<S>`

- `fn` **all_of**`(conditions: L) -> Self` — Every condition of the list (`AND`); an empty list is `always()`
- `fn` **always**`() -> Self` — A condition every row satisfies
- `fn` **any_of**`(conditions: L) -> Self` — Any condition of the list (`OR`); an empty list is `never()`, written `1 = 0` as Rails writes…
- `fn` **never**`() -> Self` — A condition no row satisfies
- `fn` **to_dot**`(self: &Self) -> String` — The Graphviz text of this expression's node tree (Rails `Arel::Visitors::Dot`)

### `Expr<Agg<A>, T, N>`

- `fn` **filter**`(self: Self, cond: Cond<C>) -> Expr<Agg<(A, C)>, T, N>` — A conditional aggregate: `agg FILTER (WHERE cond)`, the aggregate over the rows that satisfy `cond`
- `fn` **over**`(self: Self, window: Window<S>) -> Expr<Over<S>, T, N>` — The aggregate as a window function: `agg OVER (window)`, one value per row instead of one per group

### `Expr<S, T, N>`

- `fn` **to_dot**`(self: &Self) -> String` — The Graphviz text of this expression's node tree (Rails `Arel::Visitors::Dot`)

### `Expr<S, T, NotNull>`

- `fn` **nullable**`(self: Self) -> Expr<S, T, Nullable>` — The same expression read as nullable, for an argument a function takes as nullable (Rails types…

### `Frame`

- `fn` **groups**`(start: Bound, end: Bound) -> Self` — `GROUPS BETWEEN start AND end`: bounds count groups of tied rows
- `fn` **groups_from**`(start: Bound) -> Self` — `GROUPS start`: from `start` to the current row
- `fn` **range**`(start: Bound, end: Bound) -> Self` — `RANGE BETWEEN start AND end`: bounds are distances in the ordering value; rows that tie with the…
- `fn` **range_from**`(start: Bound) -> Self` — `RANGE start`: from `start` to the current row
- `fn` **rows**`(start: Bound, end: Bound) -> Self` — `ROWS BETWEEN start AND end`: bounds count rows
- `fn` **rows_from**`(start: Bound) -> Self` — `ROWS start`: from `start` to the current row

### `JsonDoc`

- `fn` **contains**`(self: Self, doc: V) -> Cond<V::Out>` — `self @> doc`: the stored document contains `doc` (every key and value of `doc`, recursively; an…

### `JsonPath`

- `fn` **bool_at**`(self: Self, path: &[&str]) -> Expr<Self::Scope, bool, Nullable>` — The JSON **boolean** at `path`; NULL when missing or not `true`/`false`, so the string `"true"` is…
- `fn` **number_at**`(self: Self, path: &[&str]) -> Expr<Self::Scope, f64, Nullable>` — The JSON **number** at `path` (object keys, outermost first) as an `f64`; NULL when the key is…
- `fn` **text_at**`(self: Self, path: &[&str]) -> Expr<Self::Scope, String, Nullable>` — The JSON **string** at `path` as text; NULL when missing or not a string

### `LikePattern`

- `fn` **escape**`(self: Self, c: char) -> Self` — `ESCAPE 'c'`: a wildcard that follows `c` in the pattern is matched literally
- `fn` **literal**`(text: &str, escape: char) -> Self` — A pattern that matches `text` literally: `%`, `_` and `escape` in it are escaped with `escape`, and…
- `fn` **new**`(text: impl Trait) -> Self` — A pattern; `%` and `_` are wildcards

### `RawKey`

- `fn` **raw**`(self: Self) -> Expr<Self::Scope, Self::Type::Raw, Self::Null>` — The key as its stored type — `i64` for an `Id<M>` — so that arithmetic, `sum`, `avg` and the…

### `RowCompare`

- `fn` **ge**`(self: Self, values: Self::Values) -> Cond<Self::Scope>` — `(a, b) >= (1, 2)`
- `fn` **gt**`(self: Self, values: Self::Values) -> Cond<Self::Scope>` — `(a, b) > (1, 2)`: the row-value comparison keyset pagination is built on
- `fn` **in_list**`(self: Self, values: L) -> Cond<Self::Scope>` — `(a, b) IN ((1, 2), ..)`
- `fn` **le**`(self: Self, values: Self::Values) -> Cond<Self::Scope>` — `(a, b) <= (1, 2)`
- `fn` **lt**`(self: Self, values: Self::Values) -> Cond<Self::Scope>` — `(a, b) < (1, 2)`
- `fn` **not_in_list**`(self: Self, values: L) -> Cond<Self::Scope>` — `(a, b) NOT IN ((1, 2), ..)`

### `Sort<S, K>`

- `fn` **nulls_first**`(self: Self) -> Self` — NULLs first
- `fn` **nulls_last**`(self: Self) -> Self` — NULLs last

### `Text`

- `fn` **contains**`(self: Self, literal: impl Trait) -> Cond<Self::Scope>` — The text contains `literal` (no wildcards)
- `fn` **ends_with**`(self: Self, literal: impl Trait) -> Cond<Self::Scope>` — The text ends with `literal` (no wildcards)
- `fn` **ilike**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — Case-insensitive `LIKE`: `ILIKE` on PostgreSQL, `lower(self) LIKE lower(pattern)` on SQLite (which…
- `fn` **like**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — `self LIKE pattern`; `%` and `_` are wildcards
- `fn` **not_ilike**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — Case-insensitive `NOT LIKE`: `NOT ILIKE` on PostgreSQL, `lower(self) NOT LIKE lower(pattern)` on…
- `fn` **not_like**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — `self NOT LIKE pattern`
- `fn` **not_regexp**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — `self !~ pattern`
- `fn` **not_regexp_ci**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — Case-insensitive `not_regexp`: `self !~* pattern`
- `fn` **regexp**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — `self ~ pattern`: POSIX regular-expression match (PostgreSQL; rendering on SQLite is…
- `fn` **regexp_ci**`(self: Self, pattern: impl Trait) -> Cond<Self::Scope>` — Case-insensitive `regexp`: `self ~* pattern`
- `fn` **starts_with**`(self: Self, literal: impl Trait) -> Cond<Self::Scope>` — The text starts with `literal` (no wildcards)

### `Window<S>`

- `fn` **frame**`(self: Self, frame: Frame) -> Self` — The frame
- `fn` **named**`(name: &str) -> Self` — A reference to a window the query defines with `window(name, ..)`: `OVER "name"`
- `fn` **named_unquoted**`(name: &str) -> Self` — Like [`Window::named`], with the name written as given instead of quoted: `OVER name` (Arel's…
- `fn` **new**`() -> Self` — The whole result as one partition, in no order: `OVER ()`
- `fn` **order**`(self: Self, order: O) -> Self` — `ORDER BY` inside the window; takes what a query's `order` takes
- `fn` **partition_by**`(self: Self, exprs: X) -> Self` — `PARTITION BY` one expression or a tuple of expressions

### `WindowFn<A, T, N>`

- `fn` **over**`(self: Self, window: Window<S>) -> Expr<Over<S>, T, N>` — `OVER (window)`
## `filter`

- `struct` **AttrFilter** — One `filter_attributes` entry
- `struct` **DefaultFilters** — The guard [`set_default`] returns: dropping it restores the default that was set before
- `fn` **attribute_for_inspect**`(record: &C::Model, column: C) -> String` — The text of a column's value as `Debug` shows it (Rails `attribute_for_inspect`): `[FILTERED]` when…
- `fn` **set_default**`(filters: impl Trait) -> DefaultFilters` — Set the filters every model without its own `filter_attributes` uses (Rails…

### `AttrFilter`

- `fn` **column**`(_column: C) -> Self` — Exactly this column of its model (a typed constant: `AttrFilter::column(User::token)`)
- `fn` **name_contains**`(part: &str) -> Self` — Every column whose name contains `part`, ignoring case (Rails' string or symbol pattern: `"auth"`…
- `fn` **name_where**`(accepts: impl Trait) -> Self` — Every column whose name the predicate accepts (Rails' regexp pattern; bring your own `regex`)
- `fn` **rewrite**`(with: impl Trait) -> Self` — Rewrite the shown value of `M`'s columns (Rails' proc pattern)

### `DefaultFilters`

- `fn` **keep**`(self: Self)` — Leave the default set for the rest of the process
## `fixtures`

- `struct` **Chunking**` { max_rows: Option<usize>, max_bytes: Option<usize> }` — How [`Fixtures::load`] groups rows into `INSERT` statements
- `trait` **Fixture** — Rails' fixture accessor `authors(:david)`: `Author::fixture(&fx, "david").on(&db)` is…
- `struct` **FixtureCache** — Rails' `create_fixtures` cache: a fixture set already loaded into this database, and unchanged…
- `struct` **FixtureFolder** — Every fixture file of a folder, read without models (Rails' `fixtures :all`)
- `type` **FixtureRow** — One row of [`Fixtures::table_rows`]: `(column, value)` in Rails' key order
- `struct` **FixtureSets** — Fixture sets per named database (Rails' fixtures for a multi-database app: each connection pool…
- `struct` **Fixtures** — A set of fixture tables, built up by `table` and written by `load`
- `fn` **all_table_names**`(owner: &str, paths: &[PathBuf], file_fixture_path: Option<&Path>) -> Result<Vec<String>>` — The fixture set names `fixtures :all` loads (Rails `test_fixtures.rb`): every `*.yml` under each of…
- `fn` **binary**`(path: impl Trait) -> Result<String>` — Standard base64 (padding optional, whitespace ignored), for `!binary` values
- `fn` **composite_identify**`(label: &str, width: usize) -> Vec<i64>` — The ids Rails gives a fixture with a composite primary key of `width` columns…
- `fn` **composite_identify_columns**`(label: &str, columns: &[&str]) -> Vec<(&str, i64)>` — [`composite_identify`] with the key columns named, as Rails' answers it: each of `columns` and its…
- `fn` **identify**`(label: &str) -> i64` — The id Rails gives a fixture with this label: `Zlib.crc32(label) % (2^30 - 1)`
- `fn` **identify_uuid**`(label: &str) -> Uuid` — The uuid Rails gives a fixture with this label for a uuid primary key…
- `fn` **insert_fixtures_set**`(db: &E, fixture_set: &[(&str, Vec<FixtureRow>)], tables_to_delete: &[&str]) -> Result<()>` — Rails' `connection.insert_fixtures_set(fixture_set, tables_to_delete)`: write rows as they are…

### `Fixture`

- `fn` **fixture**`(fixtures: &Fixtures, label: &str) -> Run<impl Trait, AnyExec>` — The row of this model labelled `label` ([`Fixtures::get`])

### `FixtureCache`

- `fn` **invalidate**`(self: &Self)` — Forget every loaded set; the next `load` writes again
- `fn` **load**`(self: &Self, fixtures: &Fixtures) -> Run<impl Trait, PrimaryOnly>` — Load `fixtures` unless this cache has already loaded this exact set
- `fn` **loaded**`(self: &Self, fixtures: &Fixtures) -> bool` — Whether `fixtures` would be skipped
- `fn` **new**`() -> Self` — An empty cache

### `FixtureFolder`

- `fn` **get**`(self: &Self, label: &str) -> Run<impl Trait, AnyExec>` — The row labelled `label` (Rails' `posts(:hello)`): found by the `id` the row gives, else by the key…
- `fn` **labels**`(self: &Self, table: &str) -> Vec<&str>` — The labels of `table`, in file order
- `fn` **load**`(self: &Self) -> Run<impl Trait, PrimaryOnly>` — Empty every table of the folder, then write its rows, and return how many were written
- `fn` **read**`(dir: impl Trait) -> Result<Self>` — Read every `*.yml` under `dir`
- `fn` **table_names**`(self: &Self) -> Vec<&str>` — The tables, by name, in file order

### `FixtureSets`

- `fn` **get**`(self: &Self, name: &str) -> Option<&Fixtures>` — The fixtures for `name`
- `fn` **load**`(self: &Self, dbs: &[(&str, &Db)]) -> Result<Vec<(String, usize)>>` — Load each set into the handle of the same name
- `fn` **new**`() -> Self` — No databases yet
- `fn` **on**`(self: Self, name: &str, fixtures: Fixtures) -> Self` — The fixtures for the database called `name`

### `Fixtures`


#### `impl`

- **after_commit**`(self: Self, hook: impl Trait) -> Self`
- **all**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **at**`(self: Self, now: Timestamp) -> Self`
- **chunk_bytes**`(self: Self, bytes: usize) -> Self`
- **chunk_rows**`(self: Self, rows: usize) -> Self`
- **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly>`
- **composite_key**`(self: &Self, label: &str) -> Result<M::Key>`
- **config_model_class**`(self: &Self) -> Option<&str>`
- **encrypted**`(self: Self, column: impl Trait) -> Self`
- **encrypted_document**`(self: Self, _column: impl Trait) -> Self`
- **enum_names**`(self: Self, _column: C, names: &[(&str, E)]) -> Self`
- **enum_names_bool**`(self: Self, _column: C, names: &[(&str, E)]) -> Self`
- **enum_names_nullable**`(self: Self, _column: C, names: &[(&str, Option<E>)]) -> Self`
- **fingerprint**`(self: &Self) -> u64`
- **get**`(self: &Self, label: &str) -> Run<impl Trait, AnyExec>`
- **get_all**`(self: &Self, labels: &[&str]) -> Run<impl Trait, AnyExec>`
- **get_composite**`(self: &Self, label: &str) -> Run<impl Trait, AnyExec>`
- **habtm**`(self: Self, relation: R) -> Self`
- **join_source_ref**`(self: Self, relation: R, key: &str) -> Self`
- **join_table**`(self: Self, relation: R, yaml: &str) -> Result<Self>`
- **join_table_in**`(self: Self, relation: R, dir: impl Trait) -> Result<Self>`
- **join_target_ref**`(self: Self, relation: R, key: &str) -> Self`
- **labels**`(self: &Self) -> Vec<&str>`
- **load**`(self: &Self) -> Run<impl Trait, PrimaryOnly>`
- **load_atomic**`(self: &Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>`
- **load_each**`(self: &Self, dbs: &[(&str, &Db)]) -> Result<Vec<(&str, usize)>>`
- **name**`(self: &Self) -> Option<&str>`
- **names**`(self: &Self) -> Vec<&str>`
- **new**`() -> Self`
- **raw_value**`(self: &Self, label: &str, column: impl Trait) -> Option<Value>`
- **refer**`(self: Self, relation: R) -> Self`
- **refer_morph**`(self: Self, key: &str, morph: P) -> Self`
- **table**`(self: Self, yaml: &str) -> Result<Self>`
- **table_as**`(self: Self, yaml: &str) -> Result<Self>`
- **table_dir**`(self: Self, dir: impl Trait) -> Result<Self>`
- **table_file**`(self: Self, path: impl Trait) -> Result<Self>`
- **table_in**`(self: Self, dir: impl Trait) -> Result<Self>`
- **table_name**`(self: &Self) -> Option<&str>`
- **table_named**`(self: Self, root: impl Trait, name: &str) -> Result<Self>`
- **table_rows**`(self: &Self, now: Timestamp) -> Result<Vec<(&str, Vec<FixtureRow>)>>`
- **with_template**`(self: Self, hook: impl Trait) -> Self`
## `insert_select`

- `struct` **InsertSelect** — An `INSERT … SELECT` waiting to run

### `InsertSelect<M>`

- `fn` **on_conflict_ignore**`(self: Self) -> Self` — Skip the rows that hit a unique constraint: `ON CONFLICT DO NOTHING`
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>` — Run the statement: the number of rows inserted
- `fn` **to_sql**`(self: &Self, dialect: Dialect) -> Result<String>` — The SQL `run` sends, for logs and tests
## `inspect`

- `trait` **Inspect** — What a model changes in its `inspect` text
- `struct` **InspectList** — The guard [`Model::set_attributes_for_inspect`] returns: dropping it restores the list that was set…
- `trait` **OwnText** — The text a record's own `attribute_for_inspect` makes of a value
- `fn` **attribute**`(field: &str, bind: &Bind) -> String` — Rails' `format_for_inspect`: a string longer than 50 characters is cut to 50 and `...`; a NULL is…
- `fn` **float**`(v: f64) -> String` — Ruby's `Float#inspect`
- `fn` **literal**`(bind: &Bind) -> String` — `value.inspect` as Ruby writes the attribute: dates and times are the quoted `to_fs(:inspect)` text
- `fn` **record**`(binds: &[Bind]) -> String` — Rails' `inspect` of a record: `#<Topic id: 1, title: "..">`, the columns…
- `fn` **relation**`(records: &[M]) -> String` — The loaded records of a relation, as Rails' `inspect` of a loaded relation writes them (no query)
- `fn` **relation_pretty_print**`(records: &[M]) -> String` — The loaded records of a relation, as Ruby's `PP.pp` of a loaded relation writes them (no query)
- `fn` **string**`(text: &str) -> String` — Ruby's `String#inspect` of `text`

### `Inspect`

- `fn` **inspect_attribute**`(self: &Self, column: ColumnRef<Self>, shown: String) -> String` — The text `inspect`, `full_inspect` and `pretty_print` show for `column` (Rails…
- `fn` **inspect_override**`(self: &Self) -> Option<String>` — A text that replaces the whole of `inspect` (Rails overriding `inspect`); `pretty_print` then…

### `InspectList<M>`

- `fn` **keep**`(self: Self)` — Leave the list set for the rest of the process

### `OwnText`

- `fn` **own_text**`(self: &Self, column: &str, shown: String) -> String`
## `integration`

- `enum` **CacheFormat** — How a cache key writes its timestamp (Rails `cache_timestamp_format`, `to_fs(:usec)`)
- `trait` **CacheKey** — `model_name.cache_key`, the record's key and its timestamp: Rails' `cache_key`, `cache_version` and…
- `struct` **KeyedRows** — A query's rows read once and kept (Rails `relation.load`): `cache_key` reads them and sends nothing
- `trait` **ToParam** — Rails `to_key` and `to_param` of a stored record
- `fn` **parameterize**`(text: &str) -> String` — Rails `String#parameterize`: lower case, each run outside `a-z 0-9 _` becomes one `-`, no leading…
- `fn` **truncate_words**`(text: &str, length: usize) -> String` — Rails `truncate(length, separator: /-/, omission: "")`: past `length` characters, cut at the last…

### `CacheFormat`

- `variant` **Db** — `2026-01-08 12:34:56` (`:db`)
- `variant` **Nsec** — `20260108123456123456000`: nanoseconds (`:nsec`)
- `variant` **Number** — `20260108123456`: seconds (`:number`)
- `variant` **Usec** — `20260108123456123456`: `%Y%m%d%H%M%S%6N`, Rails' default
- `fn` **format**`(self: Self, at: Timestamp) -> String` — The timestamp as a cache key writes it, in UTC

### `CacheKey`

- `fn` **cache_key**`(self: &Self) -> String` — `"<name>/<id>-<timestamp>"`; with `#[model(cache_versioning)]` or without a timestamp…
- `fn` **cache_key_with_version**`(self: &Self) -> String` — The key and the version, whatever the setting: `"<name>/<id>-<timestamp>"` either way
- `fn` **cache_version**`(self: &Self) -> Option<String>` — The timestamp, only with `#[model(cache_versioning)]` (and a timestamp to write)

### `KeyedRows<M, T>`

- `fn` **cache_key**`(self: &Self) -> String` — `"<name>/query-<digest>-<size>-<timestamp>"` from the rows in memory
- `fn` **cache_version**`(self: &Self) -> Option<String>` — `"<size>-<timestamp>"` with `#[model(collection_cache_versioning)]`
- `fn` **rows**`(self: &Self) -> &[T]` — The rows

### `ToParam`

- `fn` **to_key**`(self: &Self) -> Vec<Bind>` — The key's values (Rails `to_key`): one, or each column's of a composite key
- `fn` **to_param**`(self: &Self) -> String` — The key as text (a composite key joined by `#[model(param_delimiter = ..)]`, `_` by default); with…
## `integrity`

- `fn` **check_all_foreign_keys_valid**`(db: &E) -> Result<()>` — Fail if any row of any table breaks a foreign key (Rails `check_all_foreign_keys_valid!`)…
- `fn` **disable_referential_integrity**`(db: &E, f: F) -> Result<T, Er>` — Run `f` with foreign keys unenforced, then enforce them again
- `fn` **disable_referential_integrity_pinned**`(db: &Db, f: F) -> Result<T, Er>` — [`disable_referential_integrity`] on one connection taken from `db`: the block gets that connection…
## `key_provider`

- `struct` **DerivedSecretKeyProvider** — Keys derived from passwords (Rails `DerivedSecretKeyProvider`)
- `struct` **DeterministicKeyProvider** — The key provider of deterministic attributes: one derived key, which cannot be rotated (Rails…
- `struct` **EnvelopeEncryptionKeyProvider** — A fresh random key for every message, stored in the message encrypted with the primary key (Rails…
- `trait` **KeyProvider** — Where keys come from
- `struct` **StaticKeyProvider** — A fixed list of keys: the last one encrypts, every one decrypts (Rails `KeyProvider.new`)
- `fn` **key_id**`(key: &Key) -> String` — The id of a key: a short fingerprint stored in the message when `store_key_references` is on (Rails…

### `DerivedSecretKeyProvider`

- `fn` **new**`(passwords: &[S], salt: &str) -> Self` — One key per password, oldest first, derived with `salt`
- `fn` **store_key_references**`(self: Self, on: bool) -> Self` — See [`StaticKeyProvider::store_key_references`]
- `fn` **with_digest**`(passwords: &[S], salt: &str, digest: Digest) -> Self` — `new` with the derivation digest (`config.hash_digest_class`)

### `DeterministicKeyProvider`

- `fn` **new**`(passwords: &[S], salt: &str) -> Res<Self>` — A `Configuration` error for more than one password: a rotated key would change the ciphertext of…
- `fn` **with_digest**`(passwords: &[S], salt: &str, digest: Digest) -> Res<Self>` — `new` with the derivation digest

### `EnvelopeEncryptionKeyProvider`

- `fn` **active_primary_key**`(self: &Self) -> Res<Key>` — The primary key that wraps new data keys
- `fn` **new**`(passwords: &[S], salt: &str) -> Self` — Primary keys derived from `passwords` (oldest first) with `salt`
- `fn` **store_key_references**`(self: Self, on: bool) -> Self` — Store the id of the wrapping primary key in each message

### `KeyProvider`

- `fn` **decryption_keys**`(self: &Self, message: &Message) -> Res<Vec<Key>>` — The keys that may decrypt `message`: all of them, or the one the message refers to
- `fn` **encryption_key**`(self: &Self) -> Res<Key>` — The key that encrypts the next value, with its public tags (the headers it adds)

### `StaticKeyProvider`

- `fn` **new**`(keys: Vec<Key>) -> Self` — Keys in rotation order, oldest first
- `fn` **store_key_references**`(self: Self, on: bool) -> Self` — Store the id of the encrypting key in each message, so decryption tries only that key
## `load`

- `type` **CollectionHook** — A `before_add`-style collection callback
- `trait` **CountAlias** — A marker type naming one `with_count_as` count
- `trait` **Counted** — A `has_many` declared with `counter_cache = col`: the owner's count column
- `struct` **Group** — Preloaders for rows of several models, loaded together (`Preloader::also`)
- `trait` **Habtm** — A `has_and_belongs_to_many` relation (Rails `has_and_belongs_to_many`): a many-to-many link read…
- `struct` **Include** — A relation prepared for loading: optionally filtered, ordered and with relations of its own…
- `struct` **LooseMark** — The off switch of strict loading (Rails `strict_loading!(false)` on a record…
- `struct` **MorphLoaded** — A polymorphic reference loaded with relations of its target models…
- `struct` **MorphWith** — A polymorphic reference together with what is loaded under its target models
- `type` **Nested** — A relation loaded with relations of its own, in the flat form [`With`] takes…
- `struct` **OverRows** — A [`Preloader`] over [`Row`]s, some of them loaded already
- `trait` **Participant** — Something a [`Group`] loads: a preloader, or a group of them
- `struct` **Preloader** — Relations to load for rows of one model that are already in hand
- `struct` **RelColumn** — A column a relation names: its table and its name
- `trait` **Relation** — A relation constant such as `Post::comments`
- `struct` **RelationInfo**` { kind: &str, name: &str, model: &str, model_table: &str, source_primary_key: Option<RelColumn>, deprecated: bool, target: &str, target_table: &str, target_path: &str, through: bool, collection: bool, chain: usize, nested: bool, foreign_key: Option<RelColumn>, association_primary_key: Option<RelColumn>, active_record_primary_key: Option<RelColumn>, type_column: Option<RelColumn>, join_table: Option<&str>, counter_cache: Option<RelColumn>, counter_cache_active: bool, autosave: Option<bool>, validates: bool, scoped: bool }` — A relation as the introspection functions describe it
- `trait` **RelationOps** — Methods on a relation constant
- `enum` **Row** — A row handed to [`Preloader::over`]: one that already carries the preloader's relations (the type a…
- `type` **With** — The row type of `M::query().with(a).with(b)`: `With<M, (a, b)>`
- `struct` **WithCount** — The number of rows a `has_many` relation reaches from each parent, loaded next to the parents by…
- `fn` **before_add_count**`(_relation: R) -> usize` — How many `before_add` callbacks the relation declares (Rails `Model.before_add_for_<name>.length`)…
- `fn` **chain_of**`(_relation: R) -> Vec<RelationInfo>` — Rails' `reflection.chain` of `relation`
- `fn` **foreign_key_columns**`(_relation: R) -> Vec<&str>` — The columns that make up a relation's foreign key, in key order (Rails `reflection.foreign_key` of…
- `fn` **foreign_key_of**`(_field: P) -> RelColumn` — The key column of the polymorphic reference `field` (Rails `.foreign_key`)
- `fn` **foreign_type_of**`(_field: P) -> RelColumn` — The kind column of the polymorphic reference `field` (Rails…
- `fn` **habtm_join_table**`(left: &str, right: &str) -> String` — The join table Rails derives for a `has_and_belongs_to_many` between two tables: their names in…
- `fn` **has_inverse**`(relation: R) -> bool` — Whether the relation has an inverse (Rails `reflection.has_inverse?`): declared with `inverse_of`…
- `fn` **inverse_of**`(relation: R) -> Option<RelationInfo>` — The inverse of a relation (Rails `reflection.inverse_of`), declared or found by name, or `None`
- `fn` **klass_of**`(relation: R) -> Result<&str>` — The class a relation targets (Rails `reflection.klass`): an error for a polymorphic `belongs_to`…
- `fn` **set_strict_loading_by_default**`(value: bool)` — `ActiveRecord::Base.strict_loading_by_default = value`, for every model in the process: a lazy…
- `fn` **strict_loading_by_default**`() -> bool` — The process-wide default [`set_strict_loading_by_default`] set

### `Group<A, B>`

- `fn` **also**`(self: Self, other: P) -> Group<Self, P>` — Add another member
- `fn` **run**`(self: Self) -> Run<impl Trait, AnyExec>` — Load every member; includes with an equal statement shape send one statement

### `Include<R, N>`

- `fn` **available**`(self: Self, pool: P) -> Self` — Target rows already in hand (Rails `Preloader.new(.., available_records: pool)`): a parent whose…
- `fn` **eager_load**`(self: Self, spec: E) -> Include<R, (JoinedNested<E::Include>, N)>` — Also join a relation of the target rows into the same statement (`eager_load` of an `eager_load`…
- `fn` **filter**`(self: Self, condition: C) -> Self` — Load only the target rows matching a condition
- `fn` **includes**`(self: Self, preload: P) -> Include<R, (Adopted<R::Target, N, P::Spec>, N)>` — Also load a relation of the target rows
- `fn` **limit_per_parent**`(self: Self, n: u64) -> Self` — At most `n` target rows for each parent, the first `n` in the include's `order` (Active Record has…
- `fn` **only_deleted**`(self: Self) -> Self` — Load only the soft-deleted target rows: `deleted_at IS NOT NULL`
- `fn` **order**`(self: Self, order: O) -> Self` — Order the loaded rows of each parent
- `fn` **strict_loading**`(self: Self) -> Include<R, (StrictMark, N::Out)>` — Mark the rows this include loads `strict_loading` (Rails `strict_loading!` on the children): their…
- `fn` **unscoped**`(self: Self) -> Self` — Load the target rows without the target's default scope (Rails `Target.unscoped { .. }` around a…
- `fn` **via_loaded**`(self: Self, owner: &R::Source, middle: &T) -> Self` — A middle record of a `through` chain already in hand for `owner` (Rails reuses a loaded through…
- `fn` **with_count**`(self: Self, relation: A) -> Include<R, (WithCount<A::Rel>, N)>` — Also count a `has_many` of the target rows, next to them (nested `with_count`)…
- `fn` **with_count_as**`(self: Self, relation: A) -> Include<R, (WithCount<A::Rel, B>, N)>` — `with_count` under a name of its own
- `fn` **with_deleted**`(self: Self) -> Self` — Load the soft-deleted target rows too: the load without `deleted_at IS NULL`

### `MorphLoaded<V, N>`

- `fn` **nested**`(self: &Self) -> Option<&N::Value>` — What was loaded below the `T` record, or `None` when the reference points at another model

### `MorphWith<B, N>`

- `fn` **under**`(self: Self, preload: P) -> MorphWith<B, (Under<T, P::Spec>, N)>` — Also load a relation of the `T` records the reference points at

### `OverRows<M, L>`

- `fn` **also**`(self: Self, other: P) -> Group<Self, P>` — Load this preloader's relations together with another's (see [`Preloader::also`])
- `fn` **run**`(self: Self) -> Run<impl Trait, AnyExec>` — Load the plain rows; the loaded rows are returned untouched

### `Preloader<M, ()>`

- `fn` **loaded**`(rows: Vec<R>) -> Extending<M, R::Set, ()>` — Preload more relations on rows that already carry some (Rails' `Preloader` skips an association a…
- `fn` **on**`(rows: Vec<M>) -> Self` — Preload for `rows`
- `fn` **spec**`(preload: P) -> Preloader<M, (P::Spec, ())>` — The relations first, the rows after: `Preloader::spec(Post::author).over(rows)` takes rows of which…

### `Preloader<M, L>`

- `fn` **also**`(self: Self, other: P) -> Group<Self, P>` — Load this preloader's relations together with another's: includes that read the same target, key…
- `fn` **includes**`(self: Self, preload: P) -> Preloader<M, (P::Spec, L)>` — Load a relation: a relation constant or an [`Include`] (`Post::author.available(authors)`)
- `fn` **over**`(self: Self, rows: Vec<Row<M, L>>) -> OverRows<M, L>` — Preload for `rows`, of which some already carry every relation of this preloader (Rails'…
- `fn` **run**`(self: Self) -> Run<impl Trait, AnyExec>` — Load the relations: one statement per relation, none for a relation whose keys the `available` rows…

### `RelColumn`

- `fn` **name**`(self: Self) -> &str` — The column's name
- `fn` **table**`(self: Self) -> &str` — The table the column is on

### `RelationInfo`

- `fn` **describe**`(_relation: R) -> Self` — The description of `relation` itself
- `fn` **foreign_key_columns**`(_relation: R) -> Vec<RelColumn>` — Every foreign-key column of a direct link, in key order (Rails `reflection.foreign_key` for a…
- `fn` **try_active_record_primary_key**`(self: &Self) -> Result<RelColumn>` — Rails `reflection.active_record_primary_key`, which raises when the model the relation is declared…
- `fn` **try_association_primary_key**`(self: &Self) -> Result<RelColumn>` — Rails `reflection.association_primary_key`, which raises when the target has no primary key…

### `RelationOps`


#### `trait RelationOps`

- **any**`(self: Self, condition: C) -> Cond<Self::Source>`
- **available**`(self: Self, pool: P) -> Include<Self, ()>`
- **count_for**`(self: Self, parents: &[Self::Source]) -> Run<impl Trait, AnyExec>`
- **count_for_keyed**`(self: Self, parents: &[Self::Source]) -> Run<impl Trait, AnyExec>`
- **eager_load**`(self: Self, spec: E) -> Include<Self, (JoinedNested<E::Include>, ())>`
- **exists**`(self: Self) -> Cond<Self::Source>`
- **filter**`(self: Self, condition: C) -> Include<Self, ()>`
- **in_query**`(self: Self, query: Q) -> Result<Cond<Self::Source>>`
- **includes**`(self: Self, preload: P) -> Include<Self, (P::Spec, ())>`
- **is**`(self: Self, target: &Self::Target) -> Result<Cond<Self::Source>>`
- **is_any**`(self: Self, targets: impl Trait) -> Result<Cond<Self::Source>>`
- **is_null**`(self: Self) -> Result<Cond<Self::Source>>`
- **limit_per_parent**`(self: Self, n: u64) -> Include<Self, ()>`
- **missing**`(self: Self) -> Cond<Self::Source>`
- **only_deleted**`(self: Self) -> Include<Self, ()>`
- **order**`(self: Self, order: O) -> Include<Self, ()>`
- **related_count**`(self: Self) -> Expr<Self::Source, i64, NotNull>`
- **related_count_where**`(self: Self, condition: C) -> Expr<Self::Source, i64, NotNull>`
- **strict_loading**`(self: Self) -> Include<Self, (StrictMark, ())>`
- **unscoped**`(self: Self) -> Include<Self, ()>`
- **via_loaded**`(self: Self, owner: &Self::Source, middle: &T) -> Include<Self, ()>`
- **with_count**`(self: Self, relation: A) -> Include<Self, (WithCount<A::Rel>, ())>`
- **with_deleted**`(self: Self) -> Include<Self, ()>`

### `Row`

- `variant` **Loaded** — Carries what the preloader loads; no statement is sent for it
- `variant` **Plain** — A plain record, loaded as `Preloader::on` loads it
## `locale`

- `struct` **Locales** — The catalogues of every locale an application speaks; see the module docs
- `struct` **UnknownLocale** — A locale tag no catalogue was registered under
- `fn` **scoped_locale**`() -> Option<String>` — The tag set by the innermost [`with_locale`], if any
- `fn` **with_locale**`(tag: impl Trait, fut: F) -> F::Output` — Run `fut` with `tag` as the current locale (`I18n.with_locale(tag) { .. }`)
- `fn` **with_locale_sync**`(tag: impl Trait, f: impl Trait) -> R` — [`with_locale`] for code that does not `.await`

### `Locales`

- `fn` **available**`(self: &Self, tag: &str) -> bool` — Whether `tag` has a catalogue (`I18n.locale_available?`)
- `fn` **current**`(self: &Self) -> String` — The locale in force: the innermost [`with_locale`] tag, else the default
- `fn` **current_messages**`(self: &Self) -> Result<Messages, UnknownLocale>` — The catalogue of the locale in force ([`Locales::current`])
- `fn` **default_locale**`(self: Self, tag: impl Trait) -> Self` — `I18n.default_locale = tag`: what [`Locales::current`] reads outside any [`with_locale`]
- `fn` **fallback**`(self: Self, tag: &str, parent: impl Trait) -> Self` — `tag` asks `parent` for a message it has no entry for (`es-MX` falls back to `es`)
- `fn` **in_locale**`(self: &Self, tag: &str) -> Result<Messages, UnknownLocale>` — The catalogue of `tag` with its parent locales attached as fallbacks
- `fn` **locale**`(self: Self, tag: impl Trait, messages: Messages) -> Self` — Register (or replace) the catalogue of `tag`
- `fn` **new**`() -> Self` — No locales and `en` as the default tag; add some with [`Locales::locale`]
- `fn` **record_invalid_message**`(self: &Self, errors: &ValidationErrors) -> Result<String, UnknownLocale>` — [`Messages::record_invalid_message`] in the locale in force
- `fn` **tags**`(self: &Self) -> Vec<&str>` — The registered tags, in registration order
- `fn` **translate**`(self: &Self, errors: &ValidationErrors) -> Result<ValidationErrors, UnknownLocale>` — [`Messages::translate`] in the locale in force
- `fn` **translate_in**`(self: &Self, tag: &str, errors: &ValidationErrors) -> Result<ValidationErrors, UnknownLocale>` — [`Messages::translate`] in `tag`, whatever the locale in force
## `messages`

- `trait` **HumanColumn** — `column_for_attribute(..).human_name`
- `trait` **HumanName** — `Model.model_name.human` and `human_attribute_name`
- `struct` **Messages** — Overrides of the built-in messages and attribute names; see the module docs

### `HumanColumn`

- `fn` **human_name**`(self: Self) -> String` — The column's name as a person reads it (`author_name` is `Author name`)

### `HumanName`

- `fn` **human_name**`() -> String` — The model's name as a person reads it (`PriceEstimate` is `Price estimate`)

### `Messages`


#### `impl`

- **attribute_format**`(self: Self, column: C, text: impl Trait) -> Self`
- **attribute_message**`(self: Self, column: C, kind: &ErrorKind, text: impl Trait) -> Self`
- **attribute_message_at**`(self: Self, path: &str, kind: &ErrorKind, text: impl Trait) -> Self`
- **attribute_name**`(self: Self, column: C, name: impl Trait) -> Self`
- **attribute_name_at**`(self: Self, path: &str, name: impl Trait) -> Self`
- **customize_full_message**`(self: Self) -> Self`
- **customizes_full_message**`(self: &Self) -> bool`
- **default_message**`(self: Self, kind: &ErrorKind, text: impl Trait) -> Self`
- **fallback**`(self: Self, parent: Self) -> Self`
- **format**`(self: Self, text: impl Trait) -> Self`
- **full_message**`(self: &Self, column: C, message: &str) -> String`
- **full_message_at**`(self: &Self, name: &str, message: &str) -> String`
- **full_messages**`(self: &Self, errors: &ValidationErrors) -> Vec<String>`
- **full_messages_for**`(self: &Self, errors: &ValidationErrors, column: C) -> Vec<String>`
- **full_messages_in**`(self: &Self, _relation: R, errors: &ValidationErrors) -> Vec<String>`
- **generate_message**`(self: &Self, column: C, kind: &ErrorKind, message: Option<&str>, value: Option<&str>) -> String`
- **global_attribute_message**`(self: Self, column: C, kind: &ErrorKind, text: impl Trait) -> Self`
- **global_attribute_name**`(self: Self, path: &str, name: impl Trait) -> Self`
- **human_attribute**`(self: &Self, name: &str, default: Option<&str>) -> String`
- **human_attribute_name**`(self: &Self, column: C) -> String`
- **human_model_name**`(self: &Self) -> String`
- **human_model_name_count**`(self: &Self, count: i64) -> String`
- **human_model_name_or**`(self: &Self, default: &str) -> String`
- **inherits**`(self: Self) -> Self`
- **message**`(self: Self, kind: &ErrorKind, text: impl Trait) -> Self`
- **model_format**`(self: Self, text: impl Trait) -> Self`
- **model_message**`(self: Self, kind: &ErrorKind, text: impl Trait) -> Self`
- **model_name**`(self: Self, name: impl Trait) -> Self`
- **model_name_forms**`(self: Self, one: impl Trait, other: impl Trait) -> Self`
- **nested_attribute_name**`(self: Self, _relation: R, column: &str, name: impl Trait) -> Self`
- **nested_format**`(self: Self, path: &str, text: impl Trait) -> Self`
- **new**`() -> Self`
- **path_format**`(self: Self, path: &str, text: impl Trait) -> Self`
- **path_name**`(self: Self, path: &str, name: impl Trait) -> Self`
- **record_invalid**`(self: Self, text: impl Trait) -> Self`
- **record_invalid_message**`(self: &Self, errors: &ValidationErrors) -> String`
- **record_invalid_message_of**`(self: &Self, errors: &ValidationErrors) -> String`
- **relation_format**`(self: Self, _relation: R, format: impl Trait) -> Self`
- **relation_message**`(self: Self, _relation: R, kind: &ErrorKind, text: impl Trait) -> Self`
- **relation_name**`(self: Self, _relation: R, name: impl Trait) -> Self`
- **text**`(self: Self, key: &str, text: impl Trait) -> Self`
- **text_of**`(self: &Self, key: &str) -> Option<&str>`
- **to_json_full**`(self: &Self, errors: &ValidationErrors) -> Map<String, Value>`
- **translate**`(self: &Self, errors: &ValidationErrors) -> ValidationErrors`
- **translate_in**`(self: &Self, _relation: R, errors: &ValidationErrors) -> ValidationErrors`
- **translate_with_values**`(self: &Self, errors: &ValidationErrors, value_of: impl Trait) -> ValidationErrors`
- **try_human_attribute**`(self: &Self, name: &str) -> Result<String>`
## `migrate`

- `trait` **AdapterTask** — Rails `ActiveRecord::Tasks::*DatabaseTasks`: what one adapter does for the database tasks
- `struct` **AdvisoryLock** — The advisory lock a migration run holds, as [`Migrator::with_advisory_lock`] hands it out
- `struct` **Applied**` { version: i64, name: String, direction: Direction, elapsed: Duration }` — One migration that ran
- `struct` **CachedIndex**` { name: String, columns: Vec<String>, unique: bool }` — One index of a [`SchemaCache`]: what `schema_cache.indexes(table)` keeps of an `IndexDefinition`
- `trait` **Change** — One migration
- `struct` **ChangeColumnBuilder** — `change_column`'s result: `.from(|c| …)` gives the old definition and makes it reversible
- `struct` **ChangeNullBuilder** — `change_null`'s result: `.backfill(value)` fills NULLs before `NOT NULL`
- `struct` **CheckSpec**` { name: String, sql: String }` — A named table check
- `enum` **ColType** — A column's logical type, as the migration DSL names it
- `enum` **Collation** — A column collation
- `struct` **ColumnBuilder** — A column's type and modifiers
- `struct` **ColumnSpec**` { name: String, ty: ColumnType, null: bool, default: DefaultValue, primary_key: bool, unique: bool, collation: Option<Collation>, check: Option<String>, comment: Option<String>, generated: Option<String>, generated_virtual: bool }` — A column and its options
- `enum` **ColumnType** — A column's logical type as the migration named it
- `trait` **Columns** — One or more column names: `"a"`, `["a", "b"]`, a `Vec`
- `enum` **Compat** — The Rails release a migration was written for (`ActiveRecord::Migration[x.y]`): the DSL applies…
- `struct` **CopyOptions** — What `copy_migrations` does besides copying
- `struct` **CopyTable**` { temporary: bool, force: bool, rename: Vec<(String, String)> }` — The options of `copy_table`
- `struct` **CreateReport**` { done: Vec<String>, warnings: Vec<String> }` — What `create_all` / `drop_all` did
- `type` **DataFuture** — What a data step returns
- `struct` **DataStep** — One data step: a closure and the name it is shown under
- `struct` **DatabaseTasks** — The database tasks of one app: its `db` directory, and the calls that use it
- `enum` **DatetimeType** — What `datetime` means on PostgreSQL (Rails `PostgreSQLAdapter.datetime_type`)
- `struct` **DbConfig**` { name: String, url: String, schema_dump: SchemaFile, schema_cache_path: Option<String>, database_tasks: bool, seeds: Option<bool>, replica: Option<bool>, query_cache: Option<QueryCacheSetting>, use_metadata_table: bool, root: Option<PathBuf>, ledger_table: Option<String>, internal_metadata_table: Option<String>, create_options: CreateOptions }` — One configured database
- `struct` **DefaultValue** — A column default: a value (`0`, `"draft"`, `true`, …), SQL (`DefaultValue::sql`), or none…
- `enum` **Deferral** — `DEFERRABLE INITIALLY IMMEDIATE` or `DEFERRABLE INITIALLY DEFERRED` (Rails `deferrable: :immediate`…
- `enum` **Direction** — Which way a migration runs
- `struct` **Drift**` { table: String, column: Option<String>, kind: DriftKind, detail: String }` — One difference between a model and its table
- `enum` **DriftKind** — What differs
- `struct` **DumpObject**` { kind: String, name: String, sql: String }` — One database object the dump writes as SQL
- `struct` **DumpOptions** — What to leave out of, or strip from, a dump
- `enum` **DumpSchemas** — Which PostgreSQL schemas a dump covers (Rails `ActiveRecord.dump_schemas`)
- `struct` **EnumValueBuilder** — The options of [`Schema::add_enum_value_with`]
- `struct` **EnvConfigs** — The databases of each environment (Rails `configurations`): `development` holds its `primary` and…
- `enum` **Event** — Progress reported to `on_event` listeners
- `struct` **ExclusionBuilder** — An exclusion constraint (PostgreSQL), added or removed: `using(..)`, `where_(..)`, `name(..)`…
- `struct` **ExclusionSpec**` { table: String, name: String, name_given: bool, expression: String, using: Option<String>, where_: Option<String>, deferrable: Option<Deferral> }` — An exclusion constraint (PostgreSQL)
- `struct` **ForeignKeyBuilder** — A foreign key: `on_delete`, `on_update`, `deferrable`, `deferrable_immediate`, `validate`…
- `struct` **ForeignKeySpec**` { table: String, name: String, columns: Vec<String>, ref_table: String, ref_columns: Vec<String>, on_delete: Option<OnDelete>, on_update: Option<OnDelete>, deferrable: bool, initially_immediate: bool, validate: bool, if_exists: bool }` — A foreign key and its options
- `struct` **ImportedMigration**` { source: String, version: i64, name: String, applied_at: Timestamp }` — One row of `seaql_migrations` and the migration in the code it stands for
- `struct` **IndexBuilder** — An index: `unique`, `name`, `where_`, `expression`, `nulls_not_distinct`, `concurrently`, `using`
- `struct` **IndexSpec**` { table: String, name: String, columns: Vec<String>, expression: Option<String>, unique: bool, where_: Option<String>, nulls_not_distinct: bool, concurrently: bool, using: Option<String>, include: Vec<String>, desc: Vec<String>, lengths: Vec<(String, u32)>, if_exists: bool, comment: Option<String> }` — An index and its options
- `struct` **InternalMetadata** — Where the metadata lives and whether it is kept (Rails `use_metadata_table`)
- `struct` **JoinTable** — `join_table(a, b)`: a join table with options, then `.create(..)` or `.drop(..)`
- `struct` **JoinTableSpec**` { tables: [String; 2], table_name: Option<String>, table: TableSpec }` — A join table: the two tables as given, the `table_name(..)` override, and the table it creates (its…
- `enum` **Mark** — What `repair` records for a dirty migration
- `struct` **MigrateOptions**` { version: Option<String>, scope: Option<String>, verbose: bool }` — What `migrate` runs and prints
- `struct` **MigrateOutcome**` { applied: Vec<Applied>, output: String }` — What `migrate` did
- `struct` **MigrationFile**` { version: i64, name: String, scope: Option<String>, path: PathBuf }` — One migration file: `<version>_<name>[.<scope>].<ext>`, e.g.…
- `struct` **MigrationImport**` { imported: Vec<ImportedMigration>, recorded: Vec<ImportedMigration>, unmatched: Vec<String>, pending: Vec<(i64, String)> }` — What [`Migrator::import_plan`] found and [`Migrator::import`] did
- `enum` **MigrationState** — A migration's state in `status`
- `struct` **Migrations** — The ordered list of an app's migrations; `migrations!` builds it
- `struct` **Migrator** — Applies `Migrations` to one `Db`
- `struct` **MorphBuilder** — The options of `add_morph` / `remove_morph`: the key type (a reference's by default, `bigint`, or…
- `struct` **MorphSpec**` { table: String, name: String, type_column: ColumnSpec, id_column: ColumnSpec, index: Option<IndexSpec> }` — A polymorphic reference: `<name>_type`, `<name>_id` and (unless `index(false)`) an index on both
- `enum` **OnDelete** — A referential action for `on_delete` / `on_update`
- `enum` **Precision** — Fractional-second digits of a `timestamp` / `datetime` / `time` column, or of an array of them
- `struct` **Prepared**` { first: bool, loaded: bool, applied: Vec<Applied> }` — What [`Migrator::prepare`] did
- `enum` **PrimaryKeyPrefix** — Rails' `ActiveRecord::Base.primary_key_prefix_type`: what `t.id()` names the key column of a table…
- `enum` **QueryCacheSetting** — Rails `query_cache:` of a database config: `false`, a size, or a word (`forever`)
- `enum` **RecordedOp** — One recorded operation with its arguments
- `struct` **ReferenceBuilder** — A reference column (`bigint`, NOT NULL) and its index; `foreign_key(true)` adds the foreign key to…
- `struct` **ReferenceSpec**` { table: String, column: ColumnSpec, ref_table: String, index: Option<IndexSpec>, foreign_key: Option<ForeignKeySpec>, if_exists: bool }` — A reference: its column, index (unless `index(false)`) and foreign key (unless `foreign_key(false)`)
- `struct` **ReusedVersion**` { version: i64, applied: String, name: String }` — An applied version that the code gives to a migration of another name ([`Status::reused`])
- `struct` **Reversible** — The two blocks of `Schema::reversible`
- `struct` **Schema** — What a migration's `change` / `up` / `down` writes into
- `struct` **SchemaCache** — Rails `ConnectionAdapters::SchemaCache` with its `BoundSchemaReflection`: a standalone cache of…
- `struct` **SchemaDump**` { dialect: Dialect, force_cascade: bool, datetime_type: DatetimeType, extensions: Vec<String>, schemas: Vec<String>, enums: Vec<DbEnum>, virtual_tables: Vec<DbVirtualTable>, tables: Vec<DbTable>, views: Vec<DbView>, versions: Option<Vec<i64>>, objects: Vec<DumpObject>, not_dumped: Vec<String> }` — A database's schema, read back and ready to render
- `enum` **SchemaFile** — Where a database's schema is dumped (Rails `schema_dump:` in `database.yml`)
- `enum` **SchemaFormat** — What a schema file holds
- `struct` **SchemaMigration** — Where the text versions live: `schema_migrations` unless `table` says otherwise
- `trait` **SelectSource** — A query a table can be created from (`Schema::create_table_as_query`): a `Query` or a `Select`…
- `struct` **Status**` { version: i64, name: String, state: MigrationState, applied_at: Option<Timestamp>, reused: Option<ReusedVersion> }` — One line of `status`
- `struct` **StoppedMigration**` { version: i64, name: String, completed: Vec<String>, remaining: Vec<String>, invalid_indexes: Vec<String>, nothing_ran: bool }` — A migration recorded as stopped half way ([`Migrator::stopped`])
- `struct` **TableBuilder** — The block of `create_table`, `create_join_table`, `drop_table_with` and `change_table` (`t`)
- `struct` **TableNames** — A prefix and a suffix for every table name
- `struct` **TableSpec**` { name: String, columns: Vec<ColumnSpec>, primary_key: Vec<String>, foreign_keys: Vec<ForeignKeySpec>, checks: Vec<CheckSpec>, indexes: Vec<IndexSpec>, if_not_exists: bool, comment: Option<String> }` — A table: columns, composite key, foreign keys, checks and indexes
- `type` **TaskFuture** — The boxed future an [`AdapterTask`] method returns
- `enum` **TaskMessage** — What a create or drop task reports (the text Rails prints)
- `struct` **TimestampsSpec**` { table: String, created_at: ColumnSpec, updated_at: ColumnSpec }` — `created_at` and `updated_at` added to (or removed from) an existing table
- `struct` **UniqueBuilder** — A `UNIQUE` table constraint (PostgreSQL), added or removed: `name(..)`, `deferrable()`…
- `struct` **UniqueSpec**` { table: String, name: String, name_given: bool, columns: Vec<String>, using_index: Option<String>, nulls_not_distinct: bool, deferrable: Option<Deferral> }` — A `UNIQUE` constraint (PostgreSQL)
- `fn` **advisory_lock_id**`(database: &str) -> i64` — Rails' `generate_migrator_advisory_lock_id`: `Zlib.crc32(current_database) * MIGRATOR_SALT`, a…
- `fn` **class_name**`(name: &str) -> String` — `people_have_hobbies` as `PeopleHaveHobbies`
- `fn` **copy_migrations**`(destination: &Path, sources: &[(&str, &Path)], options: CopyOptions) -> Result<Vec<MigrationFile>>` — `ActiveRecord::Migration.copy(destination, sources)`: copy every migration of each source…
- `fn` **create_unlogged_tables**`() -> bool` — The `create_unlogged_tables` setting
- `fn` **datetime_type**`() -> DatetimeType` — The `datetime_type` setting
- `fn` **exclusion_constraint_name**`(table: &str, expression: &str) -> String` — Rails' default name of an exclusion constraint: `excl_rails_` and the first ten hex digits of the…
- `fn` **identifier_limit**`(dialect: Dialect) -> usize` — The longest identifier a dialect takes, in bytes (Rails `max_identifier_length`: PostgreSQL 63…
- `fn` **index_name**`(table: &str, columns: &[String], expression: Option<&str>) -> String` — The name Rails gives an index (`generate_index_name`): `index_<table>_on_<a>_and_<b>`, and for an…
- `fn` **normalize_migration_number**`(number: &str) -> String` — `schema_migration.normalize_migration_number(number)` (`ActiveRecord::Schema`): the number read as…
- `fn` **range_schema_literal**`(range: &PgRange<T>) -> Option<String>` — The Rust expression that builds `range`, as the schema dump writes a range default (Rails'…
- `fn` **scan_migration_files**`(dirs: &[&Path]) -> Result<Vec<MigrationFile>>` — Every migration file under `dir`, in subdirectories too, ordered by version
- `fn` **set_create_unlogged_tables**`(on: bool)` — Rails `PostgreSQLAdapter.create_unlogged_tables = true`: every `create_table` that is not temporary…
- `fn` **set_datetime_type**`(ty: DatetimeType)` — Rails `PostgreSQLAdapter.datetime_type = :timestamptz`: what `datetime` columns become
- `fn` **type_to_sql**`(ty: &ColType, dialect: Dialect) -> Result<String>` — Rails `connection.type_to_sql(type)`: the column type as `dialect` spells it, with the default…
- `fn` **unique_constraint_name**`(table: &str, columns: &[String]) -> String` — Rails' default name of a unique constraint (PostgreSQL): `uniq_rails_` and the first ten hex digits…

### `AdapterTask`

- `fn` **charset**`(self: &Self, config: &DbConfig) -> TaskFuture<String>` — Rails `charset`
- `fn` **collation**`(self: &Self, config: &DbConfig) -> TaskFuture<Option<String>>` — Rails `collation`
- `fn` **create**`(self: &Self, config: &DbConfig) -> TaskFuture<()>` — Rails `create`
- `fn` **drop_db**`(self: &Self, config: &DbConfig) -> TaskFuture<()>` — Rails `drop` (named `drop_db`: `drop` is `Drop`'s method)
- `fn` **purge**`(self: &Self, config: &DbConfig) -> TaskFuture<()>` — Rails `purge`
- `fn` **structure_dump**`(self: &Self, config: &DbConfig, _filename: &str, _extra_flags: Option<&str>) -> TaskFuture<()>` — Rails `structure_dump(filename, extra_flags)`
- `fn` **structure_load**`(self: &Self, config: &DbConfig, _filename: &str, _extra_flags: Option<&str>) -> TaskFuture<()>` — Rails `structure_load(filename, extra_flags)`

### `AdvisoryLock`

- `fn` **id**`(self: &Self) -> i64` — The lock's id ([`advisory_lock_id`])
- `fn` **release**`(self: &Self) -> Pin<Box<dyn Future + Send>>` — Rails `release_advisory_lock(id)` on the migrator's connection: `false` when the lock was not held

### `Change`

- `fn` **change**`(self: &Self, s: &mut Schema)` — The reversible description
- `fn` **compat**`(self: &Self) -> Compat` — The Rails release this migration was written for (`ActiveRecord::Migration[5.2]`): the schema DSL…
- `fn` **down**`(self: &Self, s: &mut Schema)` — What `down` runs; the inverse of `change` by default
- `fn` **transactional**`(self: &Self) -> bool` — `false` runs the migration outside a transaction, recording progress in `schema_migrations` (the…
- `fn` **up**`(self: &Self, s: &mut Schema)` — What `up` runs; `change` by default

### `ChangeColumnBuilder`

- `fn` **cast_as**`(self: &mut Self) -> &mut Self` — PostgreSQL: Rails' `change_column(.., cast_as: type)`, `USING CAST("col" AS <new type>)` (the type…
- `fn` **from**`(self: &mut Self, f: impl Trait) -> &mut Self` — The column as it was before, so the change can be reverted
- `fn` **using**`(self: &mut Self, expr: &str) -> &mut Self` — PostgreSQL: the `USING` expression that converts existing values (Rails…
- `fn` **using_back**`(self: &mut Self, expr: &str) -> &mut Self` — `using` for the reverse direction (needs `.from(..)`)

### `ChangeNullBuilder`

- `fn` **backfill**`(self: &mut Self, value: impl Trait) -> &mut Self` — Replace NULLs with `value` before the column becomes NOT NULL: on the way up when `nullable` is…

### `ColType`

- `variant` **Array** — An array of the element type (PostgreSQL)
- `variant` **BigInt** — `bigint` (8 bytes)
- `variant` **Binary** — Binary data (`blob` / `bytea`)
- `variant` **Bits** — PostgreSQL `bit(n)` / `bit varying(n)`; `Error::Unsupported` on SQLite
- `variant` **Boolean** — `boolean`
- `variant` **Char** — `char(n)`
- `variant` **Date** — A calendar date
- `variant` **DateTime** — Without time zone
- `variant` **Decimal** — `numeric(p, s)`; `None` is unconstrained
- `variant` **Double** — `double` (8 bytes): a Rust `f64` column
- `variant` **EnumInt** — An integer column limited to the listed values
- `variant` **EnumNative** — A PostgreSQL enum type; on SQLite the values (filled in from the replayed `create_enum`) become a…
- `variant` **EnumText** — A text column limited to the listed values
- `variant` **Float** — `float` as Rails spells it: `double precision` on PostgreSQL, `float` on SQLite
- `variant` **Integer** — `integer` (4 bytes)
- `variant` **JoinKey** — A join table's key (`create_join_table`): `bigint`, which SQLite spells `integer` as Rails does
- `variant` **Json** — `json` (Rails `t.json`)
- `variant` **Jsonb** — `jsonb` on PostgreSQL (Rails `t.jsonb`); `json` on SQLite
- `variant` **Pg** — A PostgreSQL value type (range, geometric, money, network, hstore); `Error::Unsupported` on SQLite
- `variant` **Raw** — A declared type kept as the database spelled it
- `variant` **Real** — `real` (4 bytes): a Rust `f32` column
- `variant` **SmallInt** — `smallint` (2 bytes)
- `variant` **String** — `varchar(n)`; `None` is unbounded
- `variant` **Text** — `text`
- `variant` **Time** — A time of day
- `variant` **Timestamp** — With time zone
- `variant` **Uuid** — A UUID
- `variant` **Xml** — PostgreSQL `xml` (`Error::Unsupported` on SQLite)
- `fn` **element**`(self: &Self) -> &Self` — The type of an array's elements; any other type itself
- `fn` **element_mut**`(self: &mut Self) -> &mut Self` — `element`, to change it

### `Collation`

- `variant` **Binary** — PostgreSQL `"C"`, SQLite `BINARY`
- `variant` **Named** — Passed through, quoted: `de_DE`, or `app."german"` with its schema
- `variant` **NoCase** — SQLite `NOCASE`; PostgreSQL `Unsupported`

### `ColumnBuilder`


#### `impl`

- **array**`(self: &mut Self, element: impl Trait) -> &mut Self`
- **bigint**`(self: &mut Self) -> &mut Self`
- **bigserial**`(self: &mut Self) -> &mut Self`
- **binary**`(self: &mut Self) -> &mut Self`
- **bit_unsized**`(self: &mut Self) -> &mut Self`
- **bit_varying_unsized**`(self: &mut Self) -> &mut Self`
- **boolean**`(self: &mut Self) -> &mut Self`
- **box_**`(self: &mut Self) -> &mut Self`
- **char**`(self: &mut Self, length: u32) -> &mut Self`
- **check**`(self: &mut Self, sql: impl Trait) -> &mut Self`
- **cidr**`(self: &mut Self) -> &mut Self`
- **circle**`(self: &mut Self) -> &mut Self`
- **citext**`(self: &mut Self) -> &mut Self`
- **collation**`(self: &mut Self, collation: Collation) -> &mut Self`
- **comment**`(self: &mut Self, text: impl Trait) -> &mut Self`
- **composite**`(self: &mut Self, type_name: &str) -> &mut Self`
- **date**`(self: &mut Self) -> &mut Self`
- **datemultirange**`(self: &mut Self) -> &mut Self`
- **daterange**`(self: &mut Self) -> &mut Self`
- **datetime**`(self: &mut Self) -> &mut Self`
- **decimal**`(self: &mut Self, precision: u32, scale: u32) -> &mut Self`
- **decimal_unbounded**`(self: &mut Self) -> &mut Self`
- **default**`(self: &mut Self, value: impl Trait) -> &mut Self`
- **default_sql**`(self: &mut Self, expr: impl Trait) -> &mut Self`
- **double**`(self: &mut Self) -> &mut Self`
- **enum_int**`(self: &mut Self, values: impl Trait) -> &mut Self`
- **enum_native**`(self: &mut Self, type_name: &str) -> &mut Self`
- **enum_text**`(self: &mut Self, values: I) -> &mut Self`
- **float**`(self: &mut Self) -> &mut Self`
- **generated**`(self: &mut Self, sql: impl Trait) -> &mut Self`
- **hstore**`(self: &mut Self) -> &mut Self`
- **hstore_array**`(self: &mut Self) -> &mut Self`
- **identity**`(self: &mut Self) -> &mut Self`
- **index**`(self: &mut Self) -> &mut Self`
- **inet**`(self: &mut Self) -> &mut Self`
- **int4multirange**`(self: &mut Self) -> &mut Self`
- **int4range**`(self: &mut Self) -> &mut Self`
- **int8multirange**`(self: &mut Self) -> &mut Self`
- **int8range**`(self: &mut Self) -> &mut Self`
- **integer**`(self: &mut Self) -> &mut Self`
- **interval**`(self: &mut Self) -> &mut Self`
- **json**`(self: &mut Self) -> &mut Self`
- **jsonb**`(self: &mut Self) -> &mut Self`
- **limit**`(self: &mut Self, length: u32) -> &mut Self`
- **line**`(self: &mut Self) -> &mut Self`
- **lseg**`(self: &mut Self) -> &mut Self`
- **ltree**`(self: &mut Self) -> &mut Self`
- **macaddr**`(self: &mut Self) -> &mut Self`
- **money**`(self: &mut Self) -> &mut Self`
- **no_comment**`(self: &mut Self) -> &mut Self`
- **no_default**`(self: &mut Self) -> &mut Self`
- **not_null**`(self: &mut Self) -> &mut Self`
- **null**`(self: &mut Self) -> &mut Self`
- **nummultirange**`(self: &mut Self) -> &mut Self`
- **numrange**`(self: &mut Self) -> &mut Self`
- **oid**`(self: &mut Self) -> &mut Self`
- **path**`(self: &mut Self) -> &mut Self`
- **point**`(self: &mut Self) -> &mut Self`
- **polygon**`(self: &mut Self) -> &mut Self`
- **precision**`(self: &mut Self, digits: impl Trait) -> &mut Self`
- **primary_key**`(self: &mut Self) -> &mut Self`
- **real**`(self: &mut Self) -> &mut Self`
- **serial**`(self: &mut Self) -> &mut Self`
- **small_integer**`(self: &mut Self) -> &mut Self`
- **smallserial**`(self: &mut Self) -> &mut Self`
- **string**`(self: &mut Self) -> &mut Self`
- **text**`(self: &mut Self) -> &mut Self`
- **time**`(self: &mut Self) -> &mut Self`
- **timestamp**`(self: &mut Self) -> &mut Self`
- **timestamp_naive**`(self: &mut Self) -> &mut Self`
- **tsmultirange**`(self: &mut Self) -> &mut Self`
- **tsquery**`(self: &mut Self) -> &mut Self`
- **tsrange**`(self: &mut Self) -> &mut Self`
- **tstzmultirange**`(self: &mut Self) -> &mut Self`
- **tstzrange**`(self: &mut Self) -> &mut Self`
- **tsvector**`(self: &mut Self) -> &mut Self`
- **unique**`(self: &mut Self) -> &mut Self`
- **uuid**`(self: &mut Self) -> &mut Self`
- **virtual_as**`(self: &mut Self, sql: impl Trait) -> &mut Self`
- **xml**`(self: &mut Self) -> &mut Self`

### `ColumnType`

- `variant` **Array** — A PostgreSQL array of the element type (Rails `array: true`); unsupported on SQLite
- `variant` **BigInteger** — `bigint`, a Rust `i64` (Rails `t.bigint`); also a join table's key columns
- `variant` **Binary** — `bytea` on PostgreSQL, `blob` on SQLite (Rails `t.binary`)
- `variant` **Bits** — `bit(n)` / `bit varying(n)`
- `variant` **Boolean** — `boolean` (Rails `t.boolean`)
- `variant` **Char** — `char(n)`: fixed length `n`
- `variant` **Date** — `date` (Rails `t.date`)
- `variant` **DateTime** — A timestamp without time zone (Rails `t.datetime`): `timestamp(6)` / SQLite `datetime(6)`
- `variant` **Decimal** — `numeric(precision, scale)`; `None` is unconstrained
- `variant` **Double** — `double precision` on PostgreSQL, `double` on SQLite
- `variant` **EnumInt** — `smallint` limited to these values by `CHECK (col IN (..))`
- `variant` **EnumNative** — A PostgreSQL enum type made by `create_enum`, by type name; `varchar` + `CHECK` on SQLite
- `variant` **EnumText** — `varchar` limited to these values by `CHECK (col IN (..))`
- `variant` **Float** — Rails `t.float`: `double precision` on PostgreSQL, `float` on SQLite
- `variant` **Integer** — `integer`, a Rust `i32` (Rails `t.integer`)
- `variant` **Json** — `json` (Rails `t.json`)
- `variant` **Jsonb** — `jsonb` on PostgreSQL (Rails `t.jsonb`), `json` on SQLite
- `variant` **Pg** — A PostgreSQL value type, by its SQL name
- `variant` **Real** — `real` (4 bytes), a Rust `f32` column
- `variant` **SmallInteger** — `smallint`, a Rust `i16` (Rails `t.integer limit: 2`)
- `variant` **Text** — `text` (Rails `t.text`)
- `variant` **Time** — `time` of day (Rails `t.time`)
- `variant` **Timestamp** — A timestamp with time zone: `timestamp with time zone` on PostgreSQL, `datetime(6)` on SQLite
- `variant` **Uuid** — `uuid` on PostgreSQL, `char(36)` on SQLite
- `variant` **Varchar** — `varchar(limit)` (Rails `:string`, `t.string`); `None` is unbounded
- `variant` **Xml** — PostgreSQL `xml` (Rails `t.xml`); unsupported on SQLite

### `Compat`

- `variant` **V4_2** — `Migration[4.2]`: `references` adds no index, `timestamps` are nullable
- `variant` **V5_0** — `Migration[5.0]`: integer primary keys and references
- `variant` **V5_1** — `Migration[5.1]`
- `variant` **V5_2** — `Migration[5.2]`: `timestamps` and datetime columns have no precision
- `variant` **V6_0** — `Migration[6.0]`
- `variant` **V6_1** — `Migration[6.1]`
- `variant` **V7_0** — `Migration[7.0]`
- `variant` **V7_1** — `Migration[7.1]`
- `variant` **V7_2** — `Migration[7.2]`
- `variant` **V8_0** — `Migration[8.0]`
- `variant` **V8_1** — `Migration[8.1]`
- `fn` **find**`(version: &str) -> Result<Self>` — Rails' `Migration[version]`: `"5.2"` is [`Compat::V5_2`]; an unknown version is the `ArgumentError`…
- `fn` **version**`(self: Self) -> f64` — The Rails release this level is: `Compat::V5_2` is `5.2`, [`Compat::Current`] the release loco-orm…

### `CopyOptions`

- `fn` **at**`(self: Self, now: DateTime<Utc>) -> Self` — The instant new timestamps start from (Rails `travel_to`)
- `fn` **on**`(self: Self, db: &impl Trait) -> Self` — "Now" is `db`'s clock (so a travelled clock numbers the copies)
- `fn` **on_copy**`(self: Self, f: impl Trait) -> Self` — Called with `(scope, copy, original path)` after each copy
- `fn` **on_skip**`(self: Self, f: impl Trait) -> Self` — Called with `(scope, migration)` for a migration left out because the destination has a migration…
- `fn` **sequential**`(self: Self) -> Self` — Number copies `last + 1` instead of by timestamp (Rails `timestamped_migrations = false`)

### `CopyTable`

- `fn` **force**`(self: Self) -> Self` — `force: true`
- `fn` **rename**`(self: Self, from: &str, to: &str) -> Self` — Copy column `from` as `to`
- `fn` **temporary**`(self: Self) -> Self` — `temporary: true`

### `DatabaseTasks`


#### `impl`

- **adapter_collation**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **cache_dump_filename**`(self: &Self, config: &DbConfig, schema_cache_path: Option<&str>) -> PathBuf`
- **charset**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **charset_current**`(self: &Self, configs: &EnvConfigs, environment: &str, name: Option<&str>) -> Pin<Box<dyn Future + Send>>`
- **charset_with**`(self: &Self, config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **check_protected_databases**`(self: &Self, configs: &EnvConfigs, current: &str) -> Pin<Box<dyn Future + Send>>`
- **check_protected_environments**`(self: &Self, db: &Db, current: &str) -> Pin<Box<dyn Future + Send>>`
- **check_schema_file**`(file: &Path) -> Result<()>`
- **check_target_version**`(version: Option<&str>) -> Result<()>`
- **clear_schema_cache**`(path: &Path) -> Result<()>`
- **collation**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **collation_current**`(self: &Self, configs: &EnvConfigs, environment: &str, name: Option<&str>) -> Pin<Box<dyn Future + Send>>`
- **collation_with**`(self: &Self, config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **create**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **create_all**`(configs: &[DbConfig]) -> Pin<Box<dyn Future + Send>>`
- **create_all_with**`(self: &Self, configs: &[DbConfig]) -> Pin<Box<dyn Future + Send>>`
- **create_current**`(configs: &EnvConfigs, environment: &str, skip_test_database: bool) -> Pin<Box<dyn Future + Send>>`
- **create_reported**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **create_with**`(self: &Self, config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **db_dir**`(self: &Self) -> &Path`
- **drop**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **drop_all**`(configs: &[DbConfig]) -> Pin<Box<dyn Future + Send>>`
- **drop_all_checked**`(self: &Self, configs: &EnvConfigs, current: &str) -> Pin<Box<dyn Future + Send>>`
- **drop_all_with**`(self: &Self, configs: &[DbConfig]) -> Pin<Box<dyn Future + Send>>`
- **drop_checked**`(self: &Self, config: &DbConfig, current: &str) -> Pin<Box<dyn Future + Send>>`
- **drop_current**`(configs: &EnvConfigs, environment: &str, skip_test_database: bool) -> Pin<Box<dyn Future + Send>>`
- **drop_current_checked**`(self: &Self, configs: &EnvConfigs, environment: &str, skip_test_database: bool) -> Pin<Box<dyn Future + Send>>`
- **drop_reported**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **drop_with**`(self: &Self, config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **dump_all**`(self: &Self, targets: &[(&Db, &DbConfig)], format: SchemaFormat) -> Pin<Box<dyn Future + Send>>`
- **dump_schema**`(self: &Self, db: &Db, config: &DbConfig, format: SchemaFormat, options: &DumpOptions) -> Pin<Box<dyn Future + Send>>`
- **dump_schema_cache**`(self: &Self, db: &Db, path: &Path) -> Pin<Box<dyn Future + Send>>`
- **migrate**`(self: &Self, db: &Db, migrations: &Migrations, options: &MigrateOptions) -> Pin<Box<dyn Future + Send>>`
- **migrate_status**`(db: &Db, migrations: &Migrations) -> Pin<Box<dyn Future + Send>>`
- **new**`(db_dir: impl Trait) -> Self`
- **protected_environment_names**`(self: &Self) -> &[String]`
- **protected_environments**`(self: Self, names: &[&str]) -> Self`
- **purge**`(config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **purge_all**`(all: &[&DbConfig]) -> Pin<Box<dyn Future + Send>>`
- **purge_all_checked**`(self: &Self, configs: &EnvConfigs, current: &str) -> Pin<Box<dyn Future + Send>>`
- **purge_checked**`(self: &Self, config: &DbConfig, current: &str) -> Pin<Box<dyn Future + Send>>`
- **purge_current**`(configs: &EnvConfigs, environment: &str, skip_test_database: bool) -> Pin<Box<dyn Future + Send>>`
- **purge_current_checked**`(self: &Self, configs: &EnvConfigs, environment: &str, skip_test_database: bool) -> Pin<Box<dyn Future + Send>>`
- **purge_with**`(self: &Self, config: &DbConfig) -> Pin<Box<dyn Future + Send>>`
- **register_task**`(self: Self, pattern: &str, task: Arc<dyn AdapterTask>) -> Self`
- **schema_dump_path**`(self: &Self, config: &DbConfig, format: SchemaFormat, schema_override: Option<&str>) -> Option<PathBuf>`
- **structure_dump**`(self: &Self, config: &DbConfig, filename: &str, extra_flags: Option<&str>) -> Pin<Box<dyn Future + Send>>`
- **structure_load**`(self: &Self, config: &DbConfig, filename: &str, extra_flags: Option<&str>) -> Pin<Box<dyn Future + Send>>`
- **target_version**`(version: Option<&str>) -> Option<i64>`
- **truncate**`(db: &Db, table: &str) -> Pin<Box<dyn Future + Send>>`
- **truncate_all**`(db: &Db) -> Pin<Box<dyn Future + Send>>`
- **truncate_current**`(configs: &EnvConfigs, environment: &str) -> Pin<Box<dyn Future + Send>>`
- **truncate_current_checked**`(self: &Self, configs: &EnvConfigs, environment: &str) -> Pin<Box<dyn Future + Send>>`
- **truncate_model**`(db: &Db) -> Result<()>`
- **truncate_tables**`(db: &Db, tables: &[&str]) -> Pin<Box<dyn Future + Send>>`
- **version_check**`(self: Self, check: _) -> Self`

### `DatetimeType`

- `variant` **Named** — A named PostgreSQL type (a native-database-types entry such as an enum)
- `variant` **Timestamp** — `timestamp` (without time zone), the default
- `variant` **Timestamptz** — `timestamptz`

### `DbConfig`

- `fn` **create_options**`(self: Self, options: CreateOptions) -> Self` — The options `create` and `purge` make the database with (Rails `collation: ja_JP.UTF8` in…
- `fn` **database**`(self: &Self) -> String` — The database's name: the path of a `postgres://` URL, the file of a `sqlite:` one
- `fn` **database_tasks**`(self: &Self) -> bool` — Rails `database_tasks?`
- `fn` **from_url**`(name: &str, url: &str) -> Self` — A database at `url` whose query string carries the Rails config keys (`UrlConfig`): `schema_dump`…
- `fn` **host**`(self: &Self) -> Option<String>` — The host a `postgres://` URL connects to, a `host` or `hostaddr` of its query first; `None` for…
- `fn` **internal_metadata_table**`(self: Self, name: &str) -> Self` — The internal metadata table, affixes included (Rails `internal_metadata_table_name`)
- `fn` **is_local**`(self: &Self) -> bool` — The task may change it: SQLite files and servers on this machine
- `fn` **ledger_table**`(self: Self, name: &str) -> Self` — The table that records the migrations, affixes included, for the tasks that open this database…
- `fn` **named**`(name: &str, url: &str) -> Self` — A database called `name` at `url`
- `fn` **primary**`(url: &str) -> Self` — The primary database at `url`
- `fn` **root**`(self: Self, root: impl Trait) -> Self` — Resolve a relative SQLite file under `root` (Rails `File.join(root, database)`)
- `fn` **schema_cache_path**`(self: Self, path: &str) -> Self` — Where the schema cache is dumped
- `fn` **schema_file**`(self: Self, file: SchemaFile) -> Self` — Where the dump goes
- `fn` **seeds**`(self: &Self) -> bool` — Rails `seeds?`: the `seeds:` setting, else whether this is the `primary` database
- `fn` **sqlite_path**`(self: &Self) -> Option<PathBuf>` — The SQLite file: an absolute path as written, a relative one under `root`
- `fn` **with_database_tasks**`(self: Self, on: bool) -> Self` — Rails `database_tasks:` (`false` leaves the database out of `db:*`)
- `fn` **with_seeds**`(self: Self, on: bool) -> Self` — Rails `seeds:`

### `DefaultValue`

- `fn` **none**`() -> Self` — No default
- `fn` **sql**`(expr: impl Trait) -> Self` — A default computed by SQL, for example `now()` or `CURRENT_TIMESTAMP`

### `Deferral`

- `variant` **Deferred** — `DEFERRABLE INITIALLY DEFERRED`
- `variant` **Immediate** — `DEFERRABLE INITIALLY IMMEDIATE`

### `Direction`

- `variant` **Down** — Revert the migration (`db:rollback`): run `down`, or `change` inverted
- `variant` **Up** — Apply the migration (`db:migrate`): run `up`, or `change` forwards

### `DriftKind`

- `variant` **DefaultMismatch** — The model expects a database default the column does not have
- `variant` **ExtraColumn** — The table has a column the model lacks
- `variant` **KeyMismatch** — The primary key differs
- `variant` **MissingColumn** — The model has a column the table lacks
- `variant` **MissingTable** — The table does not exist
- `variant` **NullabilityMismatch** — `Option<T>` against NOT NULL, or `T` against a nullable column
- `variant` **TypeMismatch** — The column's type does not decode into the field's type

### `DumpOptions`

- `fn` **crate_path**`(self: Self, path: &str) -> Self` — The path the dump imports loco-orm by, `loco_orm` by default
- `fn` **datetime_type**`(self: Self, setting: DatetimeType) -> Self` — Dump as if `datetime_type` were `setting` (Rails' `with_postgresql_datetime_type { dump }`); the…
- `fn` **fk_ignore_where**`(self: Self, unnamed: impl Trait) -> Self` — Dump a foreign key without its name when `unnamed` answers `true` for the name (Rails…
- `fn` **force_cascade**`(self: Self) -> Self` — Write each table as `create_table_force_cascade` (Rails' dump always says `force: :cascade`), so…
- `fn` **ignore**`(self: Self, table: &str) -> Self` — Leave the table out (Rails `ignore_tables = ["x"]`)
- `fn` **ignore_where**`(self: Self, skip: impl Trait) -> Self` — Leave out every table `skip` answers `true` for (Rails `ignore_tables = [/^x/]`)
- `fn` **new**`() -> Self` — Dump everything except `schema_migrations`
- `fn` **only**`(self: Self, tables: &[&str]) -> Self` — Dump only these tables (Rails' `dump_table_schema`): every other table is ignored
- `fn` **schemas**`(self: Self, schemas: DumpSchemas) -> Self` — Dump these PostgreSQL schemas (Rails `dump_schemas`)
- `fn` **table_name**`(self: Self, prefix: &str, suffix: &str) -> Self` — Dump table names without `prefix` and `suffix` (Rails `table_name_prefix` / `table_name_suffix`)…
- `fn` **versions**`(self: Self) -> Self` — Write the migrations the schema holds as `s.versions([..])`, so that loading the dump records those…
- `fn` **without_foreign_keys**`(self: Self) -> Self` — Do not dump foreign keys (Rails `foreign_keys: false`)

### `DumpSchemas`

- `variant` **All** — Every schema except the system ones (`:all`)
- `variant` **Named** — These schemas (`"test_schema,test_schema2"`)
- `variant` **SearchPath** — The schemas on the connection's search path (`:schema_search_path`)

### `EnumValueBuilder`

- `fn` **after**`(self: &mut Self, value: &str) -> &mut Self` — Put the new value after this one
- `fn` **before**`(self: &mut Self, value: &str) -> &mut Self` — Put the new value before this one
- `fn` **if_not_exists**`(self: &mut Self) -> &mut Self` — Do nothing when the type already has the value

### `EnvConfigs`

- `fn` **connect**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>` — Open the first database of `name` (Rails `establish_connection(environment)`)
- `fn` **env**`(self: Self, name: &str, databases: Vec<DbConfig>) -> Self` — The databases of environment `name`
- `fn` **for_env**`(self: &Self, name: &str, database: Option<&str>) -> Vec<&DbConfig>` — The databases of `name` that take part in `db:*` tasks (`database_tasks?`), optionally only the one…
- `fn` **new**`() -> Self` — No environment yet

### `Event`

- `variant` **Message** — The migration wrote a message (`say`, `say_with_time`)
- `variant` **MigrationFailed** — A migration failed
- `variant` **MigrationFinished** — A migration ran (Rails' `migrated` / `reverted` banner)
- `variant` **MigrationStarted** — A migration is about to run (Rails' `== 20240101 CreatePosts: migrating` banner)
- `variant` **MigrationUnknown** — `schema_migrations` records a migration the code does not have: the database is ahead of the code
- `variant` **ObjectLeft** — A migration that is rolled back leaves an object in place
- `variant` **OperationFinished** — One operation ran: `statements` is how many SQL statements it sent (Rails' `assert_queries_count`…
- `variant` **OperationStarted** — One operation of a migration is about to run (Rails' `-- create_table(:posts)` line)

### `ExclusionBuilder`

- `fn` **deferrable**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY DEFERRED`
- `fn` **deferrable_immediate**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY IMMEDIATE`
- `fn` **name**`(self: &mut Self, name: &str) -> &mut Self` — The constraint's name instead of `excl_rails_<hash>`
- `fn` **using**`(self: &mut Self, method: &str) -> &mut Self` — The index method (`gist`)
- `fn` **where_**`(self: &mut Self, sql: impl Trait) -> &mut Self` — A partial constraint: only the rows this predicate selects are checked

### `ForeignKeyBuilder`

- `fn` **column**`(self: &mut Self, columns: impl Trait) -> &mut Self` — The referencing column(s) instead of the inferred ones (Rails `column:`)
- `fn` **deferrable**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY DEFERRED`: checked at commit
- `fn` **deferrable_immediate**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY IMMEDIATE`: checked per statement unless the transaction runs…
- `fn` **if_exists**`(self: &mut Self) -> &mut Self` — `remove_foreign_key`: nothing when the table has no such foreign key; without it that is…
- `fn` **if_not_exists**`(self: &mut Self) -> &mut Self` — `add_foreign_key`: nothing when the migrations already gave the table a foreign key on these…
- `fn` **name**`(self: &mut Self, name: &str) -> &mut Self` — The constraint name instead of `fk_rails_<hash>`
- `fn` **on_delete**`(self: &mut Self, action: OnDelete) -> &mut Self` — `ON DELETE`
- `fn` **on_update**`(self: &mut Self, action: OnDelete) -> &mut Self` — `ON UPDATE`
- `fn` **primary_key**`(self: &mut Self, columns: impl Trait) -> &mut Self` — The referenced column(s) instead of `id` (Rails `primary_key:`)
- `fn` **validate**`(self: &mut Self, validate: bool) -> &mut Self` — `validate(false)` adds the key `NOT VALID` on PostgreSQL: existing rows are not checked

### `IndexBuilder`

- `fn` **comment**`(self: &mut Self, text: impl Trait) -> &mut Self` — `COMMENT ON INDEX` (Rails `comment:`; PostgreSQL, ignored on SQLite)
- `fn` **concurrently**`(self: &mut Self) -> &mut Self` — `CONCURRENTLY` (PostgreSQL): the migration runs outside a transaction
- `fn` **desc**`(self: &mut Self, column: &str) -> &mut Self` — Sort `column` descending in the index (Rails `order: { column: :desc }`); the other columns stay…
- `fn` **expression**`(self: &mut Self, sql: impl Trait) -> &mut Self` — An expression index, for example `lower(email)`; replaces the columns
- `fn` **if_exists**`(self: &mut Self) -> &mut Self` — `remove_index`: nothing when the table has no such index (Rails `if_exists: true`); without it that…
- `fn` **if_not_exists**`(self: &mut Self) -> &mut Self` — `add_index`: nothing when the migrations already gave the table an index of this name (Rails…
- `fn` **include**`(self: &mut Self, columns: impl Trait) -> &mut Self` — `INCLUDE (..)`: columns stored in the index without being part of its key (Rails `include:`…
- `fn` **length**`(self: &mut Self, column: &str, length: u32) -> &mut Self` — A prefix length for `column` (Rails `length: { column: n }`)
- `fn` **name**`(self: &mut Self, name: &str) -> &mut Self` — The index name instead of the default
- `fn` **nulls_not_distinct**`(self: &mut Self) -> &mut Self` — `NULLS NOT DISTINCT` (PostgreSQL 15; SQLite `Unsupported`)
- `fn` **opclass**`(self: &mut Self, column: &str, class: &str) -> &mut Self` — An operator class for `column` (Rails `opclass: { column: :text_pattern_ops }`; PostgreSQL)
- `fn` **order**`(self: &mut Self, column: &str, text: &str) -> &mut Self` — `column`'s order written out (Rails `order: { column: "DESC NULLS LAST" }`, or `:asc` for `ASC`)…
- `fn` **order_all**`(self: &mut Self, text: &str) -> &mut Self` — The same order text for every column (Rails `order: "NULLS FIRST"`); PostgreSQL
- `fn` **unique**`(self: &mut Self) -> &mut Self` — A unique index (named like any other, `index_<table>_on_<cols>`)
- `fn` **using**`(self: &mut Self, method: &str) -> &mut Self` — The index method (PostgreSQL), for example `gin`
- `fn` **where_**`(self: &mut Self, sql: impl Trait) -> &mut Self` — A partial index; `sql` is written as given

### `InternalMetadata`

- `fn` **create_table**`(self: &Self, db: &E) -> Result<()>` — `CREATE TABLE IF NOT EXISTS`: `key`, `value`, `created_at`, `updated_at`
- `fn` **delete_all_entries**`(self: &Self, db: &E) -> Result<()>` — `delete_all_entries`: every key
- `fn` **drop_table**`(self: &Self, db: &E) -> Result<()>` — `DROP TABLE IF EXISTS`
- `fn` **enabled**`(self: Self, enabled: bool) -> Self` — Keep no metadata (Rails `use_metadata_table: false`): nothing is created or written, and every read…
- `fn` **get**`(self: &Self, db: &E, key: &str) -> Result<Option<String>>` — The value stored under `key` (Rails `metadata[:key]`)
- `fn` **is_enabled**`(self: &Self) -> bool` — Whether the metadata is kept
- `fn` **name**`(self: &Self) -> &str` — The table's name
- `fn` **named_with**`(self: Self, prefix: &str, suffix: &str) -> Self` — Table name with `prefix` and `suffix` around it (Rails `table_name_prefix` / `table_name_suffix`)
- `fn` **new**`() -> Self` — `ar_internal_metadata`, enabled
- `fn` **set**`(self: &Self, db: &E, key: &str, value: &str) -> Result<()>` — Store `value` under `key` (Rails `metadata[:key] = value`): added, changed, or left alone when it…
- `fn` **table**`(self: Self, name: &str) -> Self` — Another table name (Rails `internal_metadata_table_name`)
- `fn` **table_exists**`(self: &Self, db: &E) -> Result<bool>` — Whether the table is there
- `fn` **updated_at**`(self: &Self, db: &E, key: &str) -> Result<Option<NaiveDateTime>>` — When `key` was last written (`updated_at`)

### `JoinTable<C>`

- `fn` **columns**`(self: Self, f: D) -> JoinTable<D>` — Options for both reference columns (`bigint NOT NULL` by default)…
- `fn` **create**`(self: Self, f: impl Trait)` — Create the table; inverse `drop`
- `fn` **drop**`(self: Self, f: impl Trait)` — Drop the table, given the same definition as `create`; inverse `create`
- `fn` **if_exists**`(self: Self) -> Self` — `drop_join_table(.., if_exists: true)`: drops nothing when the table is not there
- `fn` **table_name**`(self: Self, name: &str) -> Self` — Name the table (default: the two names sorted, joined with `_`)

### `Mark`

- `variant` **Applied** — The migration's work is done: keep the row, clear `dirty`
- `variant` **Reverted** — The migration's work is undone: delete the row

### `MigrationFile`

- `fn` **class_name**`(self: &Self) -> String` — The name as a type name (`PeopleHaveHobbies`), what Rails calls `migration.name`

### `MigrationState`

- `variant` **Applied** — Run and recorded in `schema_migrations` (`up` in `db:migrate:status`)
- `variant` **Dirty** — A non-transactional migration stopped half way
- `variant` **Missing** — Recorded in the database, absent from the code
- `variant` **Pending** — Not yet run (`down` in `db:migrate:status`)

### `Migrations`

- `fn` **add**`(self: Self, version: i64, name: &str, migration: impl Trait) -> Self` — Add a migration
- `fn` **add_scoped**`(self: Self, version: i64, name: &str, scope: &str, migration: impl Trait) -> Self` — `add` for a migration in a scope: `DatabaseTasks::migrate` runs it only when that scope is given…
- `fn` **check_reversible**`(self: &Self) -> Result<()>` — Check, without a database, that every migration's `down` can run: the first operation without an…
- `fn` **column_types**`(self: &Self, dialect: Dialect) -> Result<BTreeMap<(String, String), ColType>>` — The type each column has after every migration, by table and column, read from the recorded…
- `fn` **from_dir**`(dir: impl Trait) -> Result<Self>` — The migrations of a directory of files (`MigrationContext.new(path).migrations`)
- `fn` **from_dir_in**`(base: impl Trait, dir: impl Trait) -> Result<Self>` — `from_dir` for `dir` read relative to `base` (an absolute `dir` is used as it is): no test or tool…
- `fn` **from_dirs**`(dirs: &[&Path]) -> Result<Self>` — The migrations of several directories, merged in version order
- `fn` **in_scope**`(self: &Self, scope: Option<&str>) -> Self` — The migrations of one scope (`None`: the unscoped ones), in the order they were added
- `fn` **is_empty**`(self: &Self) -> bool` — True when there are none
- `fn` **len**`(self: &Self) -> usize` — Number of migrations
- `fn` **list**`(self: &Self) -> Vec<(i64, String)>` — `(version, name)` of every migration, in version order
- `fn` **new**`() -> Self` — An empty list
- `fn` **operations**`(self: &Self, version: i64, direction: Direction) -> Result<Vec<String>>` — The recorded operations of one migration (`add_column posts.title`, …)
- `fn` **recorded**`(self: &Self, version: i64, direction: Direction) -> Result<Vec<RecordedOp>>` — The recorded operations of one migration with their arguments
- `fn` **table_names**`(self: Self, names: &TableNames) -> Self` — Put `names`' prefix and suffix around every table the migrations name (Rails `table_name_prefix` /…

### `Migrator`


#### `impl`

- **advisory_lock_id**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **check_all_pending**`(migrators: &[Migrator]) -> Pin<Box<dyn Future + Send>>`
- **check_imported**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **check_pending**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **current_version**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **down**`(self: &Self, steps: u32) -> Pin<Box<dyn Future + Send>>`
- **down_matching**`(self: &Self, keep: impl Trait) -> Result<Vec<Applied>>`
- **down_to**`(self: &Self, version: i64) -> Pin<Box<dyn Future + Send>>`
- **drop_invalid_indexes**`(self: &Self, stopped: &StoppedMigration) -> Pin<Box<dyn Future + Send>>`
- **environment**`(self: Self, name: &str) -> Self`
- **for_one_command**`(self: Self) -> Self`
- **forward**`(self: &Self, steps: u32) -> Pin<Box<dyn Future + Send>>`
- **import**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **import_plan**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **internal_metadata**`(self: Self, metadata: InternalMetadata) -> Self`
- **ledger_table**`(self: Self, name: &str) -> Self`
- **ledger_table_name**`(self: &Self) -> &str`
- **load_schema**`(self: &Self, schema: _) -> Pin<Box<dyn Future + Send>>`
- **lock_timeout**`(self: Self, d: Duration) -> Self`
- **messages**`(self: &Self) -> Vec<String>`
- **new**`(db: &Db, migrations: Migrations) -> Self`
- **on_event**`(self: Self, f: F) -> Self`
- **plan**`(self: &Self, direction: Direction, dialect: Dialect) -> Result<Vec<String>>`
- **prepare**`(self: &Self, schema: Option<_>, own_tables: &[&str]) -> Pin<Box<dyn Future + Send>>`
- **redo**`(self: &Self, steps: u32) -> Pin<Box<dyn Future + Send>>`
- **repair**`(self: &Self, version: i64, mark: Mark) -> Pin<Box<dyn Future + Send>>`
- **reset**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **run**`(self: &Self, version: i64, direction: Direction) -> Pin<Box<dyn Future + Send>>`
- **status**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **status_table**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **stopped**`(self: &Self, direction: Direction) -> Pin<Box<dyn Future + Send>>`
- **table_names**`(self: Self, names: &TableNames) -> Self`
- **take_messages**`(self: &Self) -> Vec<String>`
- **timestamped_migrations**`(self: Self, on: bool) -> Self`
- **unconverted_columns**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **up**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **up_matching**`(self: &Self, keep: impl Trait) -> Result<Vec<Applied>>`
- **up_to**`(self: &Self, version: i64) -> Pin<Box<dyn Future + Send>>`
- **validate_migration_timestamps**`(self: Self, on: bool) -> Self`
- **verbose**`(self: Self, verbose: bool) -> Self`
- **with_advisory_lock**`(self: &Self, f: impl Trait) -> Result<T>`

### `MorphBuilder`

- `fn` **if_exists**`(self: &mut Self) -> &mut Self` — `remove_reference(.., polymorphic: true, if_exists: true)`: each part is skipped when it is not…
- `fn` **if_not_exists**`(self: &mut Self) -> &mut Self` — `add_reference(.., polymorphic: true, if_not_exists: true)`: each column and the index are skipped…
- `fn` **index**`(self: &mut Self, index: bool) -> &mut Self` — Whether the pair gets an index (default `true`)
- `fn` **index_with**`(self: &mut Self, f: impl Trait) -> &mut Self` — The index with options (Rails `index: { name: "by_author", unique: true }`)…
- `fn` **key**`(self: &mut Self, f: impl Trait) -> &mut Self` — The type and options of `<name>_id` (Rails `type:`, `limit:`)…
- `fn` **null**`(self: &mut Self) -> &mut Self` — Both columns accept NULL
- `fn` **string**`(self: &mut Self) -> &mut Self` — A `varchar` key
- `fn` **type_default**`(self: &mut Self, value: impl Trait) -> &mut Self` — The `_type` column's default (`"Photo"`)
- `fn` **uuid**`(self: &mut Self) -> &mut Self` — A `uuid` key, for tables keyed by `uuid_id()`

### `OnDelete`

- `variant` **Cascade** — `ON DELETE CASCADE` (Rails `:cascade`)
- `variant` **NoAction** — `NO ACTION`, the database default
- `variant` **Restrict** — `ON DELETE RESTRICT` (Rails `:restrict`)
- `variant` **SetDefault** — `SET DEFAULT`: the column falls back to its default
- `variant` **SetNull** — `ON DELETE SET NULL` (Rails `:nullify`)

### `Precision`

- `variant` **Default** — Six digits for timestamps (Rails' default); the database's own for `time`
- `variant` **Digits** — An explicit number of fractional-second digits
- `variant` **Unset** — No precision in the type (Rails `precision: nil`)

### `PrimaryKeyPrefix`

- `variant` **Id** — `id`
- `variant` **TableName** — `<table>id` (`:table_name`): `testingid`
- `variant` **TableNameWithUnderscore** — `<table>_id` (`:table_name_with_underscore`): `testing_id`

### `QueryCacheSetting`

- `variant` **Named** — Any other word
- `variant` **Off** — `query_cache: false`
- `variant` **Size** — `query_cache: 42`

### `RecordedOp`

- `variant` **AddCheck** — `add_check_constraint`: a named `CHECK`; the inverse is `remove_check_constraint`
- `variant` **AddColumn** — `add_column`, with the index the column's `index()` asks for
- `variant` **AddColumns** — The inverse of `remove_columns` with a definition
- `variant` **AddEnumValue** — `add_enum_value` (PostgreSQL `ALTER TYPE .. ADD VALUE`): irreversible
- `variant` **AddExclusionConstraint** — `add_exclusion_constraint` (PostgreSQL): an `EXCLUDE USING ..` constraint
- `variant` **AddForeignKey** — `add_foreign_key`: the foreign key constraint it adds
- `variant` **AddIndex** — `add_index`: the definition of the index it creates
- `variant` **AddMorph** — `add_morph`: a polymorphic reference, `<name>_type` and `<name>_id` plus their index
- `variant` **AddReference** — `add_reference`: the reference column (`t.references`) with its index and foreign key options
- `variant` **AddTimestamps** — `add_timestamps`: the `created_at` / `updated_at` columns added to an existing table
- `variant` **AddUniqueConstraint** — `add_unique_constraint` (PostgreSQL): a named `UNIQUE` constraint rather than an index
- `variant` **ChangeColumn** — `from` is the previous definition, when given
- `variant` **ChangeColumnComment** — `change_column_comment`
- `variant` **ChangeDefault** — `from` is the previous default, when given (`change_column_default_to` does not)
- `variant` **ChangeNull** — `change_column_null`: add or drop `NOT NULL`; the inverse flips `null`
- `variant` **ChangeTable** — `change_table(table, bulk: true) { .. }`: the operations of the block, which run as one statement…
- `variant` **ChangeTableComment** — `change_table_comment`: `from` and `to` (`None` is no comment)
- `variant` **CreateDomain** — `create_domain` (PostgreSQL `CREATE DOMAIN name AS base`); inverse `drop_domain`
- `variant` **CreateEnum** — `create_enum` (PostgreSQL `CREATE TYPE .. AS ENUM`; nothing on SQLite); inverse `drop_enum`
- `variant` **CreateJoinTable** — `create_join_table`: the two-key table behind a `has_and_belongs_to_many` association
- `variant` **CreateRangeType** — `create_range_type` (PostgreSQL `CREATE TYPE .. AS RANGE`); inverse `drop_range_type`
- `variant` **CreateSchema** — `create_schema`; the inverse is `drop_schema`
- `variant` **CreateTable** — `create_table`: the table with its columns, keys, checks and indexes
- `variant` **CreateTableAs** — `create_table(name, as: query)`; `sql` is the query as PostgreSQL reads it (SQLite's text when only…
- `variant` **CreateType** — `create_type` (PostgreSQL composite, `CREATE TYPE .. AS (..)`); inverse `drop_type`
- `variant` **CreateView** — `create_view` (`CREATE VIEW name AS sql`); inverse `drop_view`
- `variant` **CreateVirtualTable** — `create_virtual_table`; the inverse is `drop_virtual_table` with the definition
- `variant` **Data** — `run(|db| ..)` / `run_with_down(up, down)`: a Rust data step
- `variant` **DisableExtension** — `disable_extension` (`cascade` is Rails' `force: :cascade`); the inverse is `enable_extension`
- `variant` **DropDomain** — `drop_domain`; the base type is given so the inverse can create it again
- `variant` **DropEnum** — `drop_enum`; the values are given so the inverse can create it again
- `variant` **DropJoinTable** — `drop_join_table`: the join table it drops, by the same definition
- `variant` **DropRangeType** — `drop_range_type`; the definition is given so the inverse can create it again
- `variant` **DropSchema** — `drop_schema`; the inverse is `create_schema`
- `variant` **DropTable** — `definition` is given by `drop_table_with`
- `variant` **DropType** — `drop_type`; the fields are given so the inverse can create it again
- `variant` **DropView** — `drop_view`; the SQL is given so the inverse can create it again
- `variant` **DropVirtualTable** — `drop_virtual_table`; `definition` (module and values) is given by `drop_virtual_table_with`, and…
- `variant` **EnableExtension** — `enable_extension`; the inverse is `disable_extension`
- `variant` **Execute** — `down` is given by `execute_with_down`
- `variant` **Irreversible** — The inverse of an operation that has none; running it fails with `Error::Irreversible` before any…
- `variant` **RemoveCheck** — `remove_check_constraint`; the inverse is `add_check_constraint`
- `variant` **RemoveColumn** — `column` is given by `remove_column_with` (or by inverting `add_column`)
- `variant` **RemoveColumns** — `remove_columns`: the inverse, `AddColumns`, needs the definition
- `variant` **RemoveConstraint** — `remove_constraint`: a constraint of any kind by its name; no inverse
- `variant` **RemoveExclusionConstraint** — `remove_exclusion_constraint`: the exclusion constraint it drops
- `variant` **RemoveForeignKey** — `remove_foreign_key`: the foreign key constraint it drops
- `variant` **RemoveIndex** — `remove_index`: the definition of the index it drops
- `variant` **RemoveMorph** — `remove_morph`: drops a polymorphic reference's `<name>_type`, `<name>_id` and index
- `variant` **RemoveReference** — `remove_reference`: the definition of the reference column it drops
- `variant` **RemoveTimestamps** — `remove_timestamps`: drops the `created_at` / `updated_at` columns
- `variant` **RemoveUniqueConstraint** — `remove_unique_constraint`: the unique constraint it drops
- `variant` **RenameColumn** — `rename_column(table, from, to)`; the inverse swaps the names
- `variant` **RenameEnum** — `rename_enum`; the inverse swaps the names
- `variant` **RenameEnumValue** — `rename_enum_value`; the inverse swaps `from` and `to`
- `variant` **RenameIndex** — `rename_index`; the inverse swaps the names
- `variant` **RenameSchema** — `rename_schema`; the inverse renames back
- `variant` **RenameTable** — `rename_table(from, to)`; the inverse swaps the names
- `variant` **Reversible** — `reversible(|dir| …)`: the operations `dir.up` recorded run up, those `dir.down` recorded run down…
- `variant` **Say** — `say`: writes a message; its inverse is itself
- `variant` **SayWithTime** — One end of a `say_with_time` block: the message, or the time the block took
- `variant` **UpOnly** — What the default `Change::change` records: a migration that defines only `up`
- `variant` **UpOnlyBlock** — `up_only(|s| …)`: runs going up and records nothing to run going down
- `variant` **ValidateCheck** — `validate_check_constraint`: no inverse
- `variant` **ValidateConstraint** — `validate_constraint`: no inverse
- `variant` **ValidateForeignKey** — `validate_foreign_key`: no inverse
- `fn` **is_irreversible**`(self: &Self) -> bool` — True for the inverse of an operation that has none
- `fn` **verb**`(self: &Self) -> &str` — The Rails-style verb: `create_table`, `add_index`, … (an `Irreversible` operation keeps its own…

### `ReferenceBuilder`

- `fn` **deferrable**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY DEFERRED`
- `fn` **deferrable_immediate**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY IMMEDIATE`
- `fn` **foreign_key**`(self: &mut Self, foreign_key: bool) -> &mut Self` — Whether the column gets a foreign key constraint (default `false`, as Rails' `ReferenceDefinition`…
- `fn` **if_exists**`(self: &mut Self) -> &mut Self` — `remove_reference(.., if_exists: true)`: every part is skipped when it is not there
- `fn` **if_not_exists**`(self: &mut Self) -> &mut Self` — `add_reference(.., if_not_exists: true)`: every part (column, index, key) is skipped when it is…
- `fn` **index**`(self: &mut Self, index: bool) -> &mut Self` — Whether the column gets an index (default `true`)
- `fn` **index_with**`(self: &mut Self, f: impl Trait) -> &mut Self` — The index with options (Rails `index: { name: "by_author", unique: true }`)…
- `fn` **key**`(self: &mut Self, f: impl Trait) -> &mut Self` — The type and options of the reference column (Rails `type:`, `limit:`)…
- `fn` **name**`(self: &mut Self, name: &str) -> &mut Self` — The foreign key's name
- `fn` **null**`(self: &mut Self) -> &mut Self` — Accept NULL
- `fn` **on_delete**`(self: &mut Self, action: OnDelete) -> &mut Self` — `ON DELETE`
- `fn` **on_update**`(self: &mut Self, action: OnDelete) -> &mut Self` — `ON UPDATE`
- `fn` **primary_key**`(self: &mut Self, column: &str) -> &mut Self` — The referenced column instead of `id` (Rails `foreign_key: { primary_key: :code }`), for the key…
- `fn` **uuid**`(self: &mut Self) -> &mut Self` — A `uuid` reference, for a table keyed by `uuid_id()`

### `Reversible`

- `fn` **down**`(self: &mut Self, f: impl Trait)` — What runs when the migration goes down (or when a reverted block goes up)
- `fn` **up**`(self: &mut Self, f: impl Trait)` — What runs when the migration goes up (or when a reverted block goes down)

### `Schema`


#### `impl`

- **add_check_constraint**`(self: &mut Self, table: &str, name: &str, sql: &str)`
- **add_check_constraint_if_not_exists**`(self: &mut Self, table: &str, name: &str, sql: &str)`
- **add_check_constraint_not_valid**`(self: &mut Self, table: &str, name: &str, sql: &str)`
- **add_column**`(self: &mut Self, table: &str, name: &str, f: impl Trait)`
- **add_column_if_not_exists**`(self: &mut Self, table: &str, name: &str, f: impl Trait)`
- **add_enum_value**`(self: &mut Self, name: &str, value: &str)`
- **add_enum_value_with**`(self: &mut Self, name: &str, value: &str, f: impl Trait)`
- **add_exclusion_constraint**`(self: &mut Self, table: &str, expression: &str) -> &mut ExclusionBuilder`
- **add_foreign_key**`(self: &mut Self, table: &str, ref_table: &str) -> &mut ForeignKeyBuilder`
- **add_index**`(self: &mut Self, table: &str, columns: impl Trait) -> &mut IndexBuilder`
- **add_morph**`(self: &mut Self, table: &str, name: &str, f: impl Trait)`
- **add_reference**`(self: &mut Self, table: &str, name: &str, ref_table: &str) -> &mut ReferenceBuilder`
- **add_timestamps**`(self: &mut Self, table: &str)`
- **add_timestamps_with**`(self: &mut Self, table: &str, f: impl Trait)`
- **add_unique_constraint**`(self: &mut Self, table: &str, columns: impl Trait) -> &mut UniqueBuilder`
- **add_unique_constraint_using_index**`(self: &mut Self, table: &str, index: &str) -> &mut UniqueBuilder`
- **change_column**`(self: &mut Self, table: &str, name: &str, f: impl Trait) -> &mut ChangeColumnBuilder`
- **change_column_comment**`(self: &mut Self, table: &str, column: &str, from: Option<&str>, to: Option<&str>)`
- **change_column_default**`(self: &mut Self, table: &str, name: &str, from: impl Trait, to: impl Trait)`
- **change_column_default_to**`(self: &mut Self, table: &str, name: &str, to: impl Trait)`
- **change_column_null**`(self: &mut Self, table: &str, name: &str, nullable: bool) -> &mut ChangeNullBuilder`
- **change_table**`(self: &mut Self, name: &str, f: impl Trait)`
- **change_table_bulk**`(self: &mut Self, name: &str, f: impl Trait)`
- **change_table_comment**`(self: &mut Self, table: &str, from: Option<&str>, to: Option<&str>)`
- **column_exists**`(self: &Self, table: &str, column: &str) -> bool`
- **compat**`(self: &mut Self, compat: Compat) -> &mut Self`
- **compat_level**`(self: &Self) -> Compat`
- **create_domain**`(self: &mut Self, name: &str, base: ColType)`
- **create_enum**`(self: &mut Self, name: &str, values: I)`
- **create_join_table**`(self: &mut Self, a: &str, b: &str, f: impl Trait)`
- **create_materialized_view**`(self: &mut Self, name: &str, sql: &str)`
- **create_range_type**`(self: &mut Self, name: &str, subtype: ColType, subtype_diff: Option<&str>, collation: Option<&str>)`
- **create_schema**`(self: &mut Self, name: &str)`
- **create_schema_force**`(self: &mut Self, name: &str)`
- **create_schema_if_not_exists**`(self: &mut Self, name: &str)`
- **create_schema_with**`(self: &mut Self, name: &str, force: bool, if_not_exists: bool)`
- **create_table**`(self: &mut Self, name: &str, f: impl Trait)`
- **create_table_as**`(self: &mut Self, name: &str, sql: &str)`
- **create_table_as_query**`(self: &mut Self, name: &str, query: &impl Trait)`
- **create_table_force**`(self: &mut Self, name: &str, f: impl Trait)`
- **create_table_force_cascade**`(self: &mut Self, name: &str, f: impl Trait)`
- **create_table_if_not_exists**`(self: &mut Self, name: &str, f: impl Trait)`
- **create_type**`(self: &mut Self, name: &str, fields: I)`
- **create_view**`(self: &mut Self, name: &str, sql: &str)`
- **create_virtual_table**`(self: &mut Self, name: &str, module: &str, values: I)`
- **datetime_type**`(self: &mut Self, setting: DatetimeType) -> &mut Self`
- **disable_extension**`(self: &mut Self, name: &str)`
- **disable_extension_cascade**`(self: &mut Self, name: &str)`
- **drop_domain**`(self: &mut Self, name: &str, base: ColType)`
- **drop_enum**`(self: &mut Self, name: &str, values: I)`
- **drop_enum_if_exists**`(self: &mut Self, name: &str, values: I)`
- **drop_join_table**`(self: &mut Self, a: &str, b: &str, f: impl Trait)`
- **drop_materialized_view**`(self: &mut Self, name: &str, sql: &str)`
- **drop_range_type**`(self: &mut Self, name: &str, subtype: ColType, subtype_diff: Option<&str>, collation: Option<&str>)`
- **drop_schema**`(self: &mut Self, name: &str)`
- **drop_schema_if_exists**`(self: &mut Self, name: &str)`
- **drop_table**`(self: &mut Self, name: &str)`
- **drop_table_if_exists**`(self: &mut Self, name: &str)`
- **drop_table_with**`(self: &mut Self, name: &str, f: impl Trait)`
- **drop_table_with_if_exists**`(self: &mut Self, name: &str, f: impl Trait)`
- **drop_tables_if_exists**`(self: &mut Self, names: impl Trait)`
- **drop_type**`(self: &mut Self, name: &str, fields: I)`
- **drop_view**`(self: &mut Self, name: &str, sql: &str)`
- **drop_virtual_table**`(self: &mut Self, name: &str)`
- **drop_virtual_table_with**`(self: &mut Self, name: &str, module: &str, values: I)`
- **enable_extension**`(self: &mut Self, name: &str)`
- **execute**`(self: &mut Self, sql: &str)`
- **execute_with_down**`(self: &mut Self, up_sql: &str, down_sql: &str)`
- **index_exists**`(self: &Self, table: &str, columns: impl Trait) -> bool`
- **index_exists_with**`(self: &Self, table: &str, columns: impl Trait, with: impl Trait) -> bool`
- **join_table**`(self: &mut Self, a: &str, b: &str) -> JoinTable`
- **new**`() -> Self`
- **on**`(self: &mut Self, dialect: Dialect, f: impl Trait)`
- **operations**`(self: &Self) -> Vec<String>`
- **primary_key_prefix**`(self: &mut Self, prefix: PrimaryKeyPrefix)`
- **recorded**`(self: &Self) -> Vec<RecordedOp>`
- **remove_check_constraint**`(self: &mut Self, table: &str, name: &str, sql: &str)`
- **remove_check_constraint_if_exists**`(self: &mut Self, table: &str, name: &str, sql: &str)`
- **remove_column**`(self: &mut Self, table: &str, name: &str)`
- **remove_column_if_exists**`(self: &mut Self, table: &str, name: &str)`
- **remove_column_with**`(self: &mut Self, table: &str, name: &str, f: impl Trait)`
- **remove_columns**`(self: &mut Self, table: &str, columns: impl Trait)`
- **remove_columns_with**`(self: &mut Self, table: &str, columns: impl Trait, f: impl Trait)`
- **remove_constraint**`(self: &mut Self, table: &str, name: &str)`
- **remove_exclusion_constraint**`(self: &mut Self, table: &str, expression: &str) -> &mut ExclusionBuilder`
- **remove_exclusion_constraint_named**`(self: &mut Self, table: &str, name: &str)`
- **remove_foreign_key**`(self: &mut Self, table: &str, ref_table: &str) -> &mut ForeignKeyBuilder`
- **remove_foreign_key_named**`(self: &mut Self, table: &str, name: &str) -> &mut ForeignKeyBuilder`
- **remove_foreign_key_on**`(self: &mut Self, table: &str, columns: impl Trait) -> &mut ForeignKeyBuilder`
- **remove_index**`(self: &mut Self, table: &str, columns: impl Trait) -> &mut IndexBuilder`
- **remove_index_named**`(self: &mut Self, table: &str, name: &str) -> &mut IndexBuilder`
- **remove_morph**`(self: &mut Self, table: &str, name: &str, f: impl Trait)`
- **remove_reference**`(self: &mut Self, table: &str, name: &str, ref_table: &str) -> &mut ReferenceBuilder`
- **remove_timestamps**`(self: &mut Self, table: &str)`
- **remove_timestamps_with**`(self: &mut Self, table: &str, f: impl Trait)`
- **remove_unique_constraint**`(self: &mut Self, table: &str, columns: impl Trait) -> &mut UniqueBuilder`
- **remove_unique_constraint_named**`(self: &mut Self, table: &str, name: &str)`
- **rename_column**`(self: &mut Self, table: &str, from: &str, to: &str)`
- **rename_enum**`(self: &mut Self, from: &str, to: &str)`
- **rename_enum_value**`(self: &mut Self, name: &str, from: &str, to: &str)`
- **rename_index**`(self: &mut Self, table: &str, from: &str, to: &str)`
- **rename_schema**`(self: &mut Self, from: &str, to: &str)`
- **rename_table**`(self: &mut Self, from: &str, to: &str)`
- **reversible**`(self: &mut Self, f: impl Trait)`
- **revert**`(self: &mut Self, f: impl Trait)`
- **revert_migration**`(self: &mut Self, migration: &M)`
- **run**`(self: &mut Self, up: F)`
- **run_with_down**`(self: &mut Self, up: U, down: D)`
- **say**`(self: &mut Self, message: &str)`
- **say_subitem**`(self: &mut Self, message: &str)`
- **say_with_time**`(self: &mut Self, message: &str, f: impl Trait)`
- **set_schema_search_path**`(self: &mut Self, schemas: &[&str])`
- **suppress_messages**`(self: &mut Self, f: impl Trait)`
- **transaction**`(self: &mut Self, f: impl Trait)`
- **up_only**`(self: &mut Self, f: impl Trait)`
- **validate_check_constraint**`(self: &mut Self, table: &str, name: &str)`
- **validate_constraint**`(self: &mut Self, table: &str, name: &str)`
- **validate_foreign_key**`(self: &mut Self, table: &str, ref_table: &str) -> &mut ForeignKeyBuilder`
- **validate_foreign_key_named**`(self: &mut Self, table: &str, name: &str)`
- **validate_foreign_key_on**`(self: &mut Self, table: &str, columns: impl Trait)`
- **versions**`(self: &mut Self, versions: impl Trait)`

### `SchemaCache`

- `fn` **add**`(self: &mut Self, db: &Db, table: &str) -> Pin<Box<dyn Future + Send>>` — Rails `add(table)`: read everything about one table into the cache
- `fn` **add_all**`(self: &mut Self, db: &Db) -> Pin<Box<dyn Future + Send>>` — Rails `add_all`: `add` every table the database has
- `fn` **cached**`(self: &Self, table: &str) -> bool` — Rails `cached?(table)`: whether the cache holds the table's columns
- `fn` **clear**`(self: &mut Self)` — Rails `clear!`
- `fn` **clear_data_source_cache**`(self: &mut Self, table: &str)` — Rails `clear_data_source_cache!(name)`: forget what is known of one table (the next read asks again)
- `fn` **columns**`(self: &mut Self, db: &Db, table: &str) -> Pin<Box<dyn Future + Send>>` — Rails `columns(table)` / `columns_hash(table)`
- `fn` **data_source_exists**`(self: &mut Self, db: &Db, table: &str) -> Pin<Box<dyn Future + Send>>` — Rails `data_source_exists?(name)`: `None` for an ignored table
- `fn` **dump_to**`(self: &mut Self, db: &Db, path: &Path) -> Pin<Box<dyn Future + Send>>` — Rails `dump_to(filename)`: fill a fresh cache from `db` (`add_all`) and write it to `path` with the…
- `fn` **fetch_cast_type**`(self: &mut Self, db: &Db, table: &str, column: &str) -> Pin<Box<dyn Future + Send>>` — Rails `column.fetch_cast_type(connection)` of a cached column: the type symbol the adapter's type…
- `fn` **ignored_table**`(self: &Self, table: &str) -> bool` — Rails `schema_cache_ignored_table?`
- `fn` **ignoring**`(self: Self, tables: &[&str]) -> Self` — Rails `ActiveRecord.schema_cache_ignored_tables`: tables a dump leaves out and the cache answers as…
- `fn` **indexes**`(self: &mut Self, db: &Db, table: &str) -> Pin<Box<dyn Future + Send>>` — Rails `indexes(table)`: empty for a table that does not exist or is ignored
- `fn` **load**`(path: &Path) -> Result<Self>` — Rails `load!` of a dump file (gunzipped when the path ends in `.gz`), whatever schema version it…
- `fn` **load_current**`(db: &Db, path: &Path) -> Pin<Box<dyn Future + Send>>` — `load` for `db`, as Rails' `load!` with `check_schema_cache_dump_version`: `None`, with a warning…
- `fn` **new**`() -> Self` — An empty cache
- `fn` **primary_keys**`(self: &mut Self, db: &Db, table: &str) -> Pin<Box<dyn Future + Send>>` — Rails `primary_keys(table)`: the key columns, `None` for a table that does not exist or has none
- `fn` **size**`(self: &Self) -> usize` — Rails `size`: how many entries the cache holds
- `fn` **version**`(self: &Self) -> Option<i64>` — Rails `schema_cache.schema_version`: the schema version the cache was dumped at, for one that came…
- `fn` **write_to**`(self: &Self, path: &Path) -> Result<()>` — Write what the cache holds now to `path`, as `dump_to` does after filling it

### `SchemaDump`

- `fn` **render**`(self: &Self) -> String` — The dump as migration source, ending in a newline

### `SchemaFile`

- `variant` **Default** — `schema.rs`, or `<name>_schema.rs` for a database that is not `primary`
- `variant` **Disabled** — `schema_dump: false`
- `variant` **Named** — A file name under the database directory, or a path that already includes it

### `SchemaFormat`

- `variant` **Source** — Loco migration source, `schema.rs` (Rails `:ruby`, `schema.rb`)
- `variant` **Sql** — The database's own DDL, `structure.sql`

### `SchemaMigration`

- `fn` **create_table**`(self: &Self, db: &E) -> Result<()>` — `CREATE TABLE IF NOT EXISTS (version varchar NOT NULL PRIMARY KEY)`
- `fn` **create_version**`(self: &Self, db: &E, version: &str) -> Result<String>` — Record `version` (Rails `create_version`) and return it
- `fn` **delete_version**`(self: &Self, db: &E, version: &str) -> Result<bool>` — Forget `version` (Rails `delete_version`): whether a row went
- `fn` **drop_table**`(self: &Self, db: &E) -> Result<()>` — `DROP TABLE IF EXISTS`
- `fn` **name**`(self: &Self) -> &str` — The table's name
- `fn` **named_with**`(self: Self, prefix: &str, suffix: &str) -> Self` — Table name with `prefix` and `suffix` around it (Rails `table_name_prefix` / `table_name_suffix`)
- `fn` **new**`() -> Self` — `schema_migrations`
- `fn` **table**`(self: Self, name: &str) -> Self` — Another table name (Rails `schema_migrations_table_name`)
- `fn` **table_exists**`(self: &Self, db: &E) -> Result<bool>` — Whether the table is there
- `fn` **version_exists**`(self: &Self, db: &E, version: &str) -> Result<bool>` — Whether `version` is recorded (Rails `exists?(version:)`)
- `fn` **versions**`(self: &Self, db: &E) -> Result<Vec<String>>` — Every recorded version, as text, in version order (Rails `versions`)

### `SelectSource`

- `fn` **select_sql**`(self: &Self, dialect: Dialect) -> Result<String>` — The statement's SQL for `dialect`, values written in place

### `Status`

- `fn` **table**`(all: &[Self]) -> String` — The table [`Migrator::status_table`] prints, of what [`Migrator::status`] has read

### `TableBuilder`


#### `impl`

- **array**`(self: &mut Self, name: &str, element: impl Trait) -> &mut ColumnBuilder`
- **bigint**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **bigserial**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **binary**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **bit**`(self: &mut Self, name: &str, length: u32) -> &mut ColumnBuilder`
- **bit_unsized**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **bit_varying**`(self: &mut Self, name: &str, length: u32) -> &mut ColumnBuilder`
- **bit_varying_unsized**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **boolean**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **box_**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **change**`(self: &mut Self, name: &str, f: impl Trait) -> &mut ChangeColumnBuilder`
- **change_default**`(self: &mut Self, name: &str, from: impl Trait, to: impl Trait)`
- **change_default_to**`(self: &mut Self, name: &str, to: impl Trait)`
- **change_null**`(self: &mut Self, name: &str, nullable: bool) -> &mut ChangeNullBuilder`
- **char**`(self: &mut Self, name: &str, length: u32) -> &mut ColumnBuilder`
- **check_constraint**`(self: &mut Self, name: &str, sql: impl Trait)`
- **check_constraint_exists**`(self: &Self, name: &str) -> bool`
- **check_constraint_not_valid**`(self: &mut Self, name: &str, sql: impl Trait)`
- **cidr**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **circle**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **citext**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **column_exists**`(self: &Self, column: &str) -> bool`
- **comment**`(self: &mut Self, text: impl Trait)`
- **composite**`(self: &mut Self, name: &str, type_name: &str) -> &mut ColumnBuilder`
- **date**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **datemultirange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **daterange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **datetime**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **decimal**`(self: &mut Self, name: &str, precision: u32, scale: u32) -> &mut ColumnBuilder`
- **decimal_unbounded**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **double**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **enum_int**`(self: &mut Self, name: &str, values: impl Trait) -> &mut ColumnBuilder`
- **enum_native**`(self: &mut Self, name: &str, type_name: &str) -> &mut ColumnBuilder`
- **enum_text**`(self: &mut Self, name: &str, values: I) -> &mut ColumnBuilder`
- **exclusion_constraint**`(self: &mut Self, expression: &str) -> &mut ExclusionBuilder`
- **float**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **foreign_key**`(self: &mut Self, ref_table: &str) -> &mut ForeignKeyBuilder`
- **foreign_key_exists**`(self: &Self, to_table: &str) -> bool`
- **foreign_key_exists_on**`(self: &Self, column: &str) -> bool`
- **foreign_key_name_exists**`(self: &Self, name: &str) -> bool`
- **hstore**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **hstore_array**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **id**`(self: &mut Self) -> &mut ColumnBuilder`
- **index**`(self: &mut Self, columns: impl Trait) -> &mut IndexBuilder`
- **index_exists**`(self: &Self, columns: impl Trait) -> bool`
- **index_exists_with**`(self: &Self, columns: impl Trait, with: impl Trait) -> bool`
- **inet**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **int4multirange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **int4range**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **int8multirange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **int8range**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **integer**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **interval**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **json**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **jsonb**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **line**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **lock_version**`(self: &mut Self) -> &mut ColumnBuilder`
- **lseg**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **ltree**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **macaddr**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **money**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **morph**`(self: &mut Self, name: &str) -> &mut MorphBuilder`
- **nummultirange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **numrange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **oid**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **options**`(self: &mut Self, options: &str) -> &mut Self`
- **path**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **point**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **polygon**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **primary_key**`(self: &mut Self, columns: impl Trait)`
- **real**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **references**`(self: &mut Self, name: &str, table: &str) -> &mut ReferenceBuilder`
- **remove**`(self: &mut Self, name: &str)`
- **remove_check_constraint**`(self: &mut Self, name: &str, sql: impl Trait)`
- **remove_columns**`(self: &mut Self, columns: impl Trait)`
- **remove_columns_with**`(self: &mut Self, columns: impl Trait, f: impl Trait)`
- **remove_exclusion_constraint**`(self: &mut Self, expression: &str) -> &mut ExclusionBuilder`
- **remove_exclusion_constraint_named**`(self: &mut Self, name: &str)`
- **remove_foreign_key**`(self: &mut Self, ref_table: &str) -> &mut ForeignKeyBuilder`
- **remove_foreign_key_named**`(self: &mut Self, name: &str) -> &mut ForeignKeyBuilder`
- **remove_foreign_key_on**`(self: &mut Self, columns: impl Trait) -> &mut ForeignKeyBuilder`
- **remove_index**`(self: &mut Self, columns: impl Trait) -> &mut IndexBuilder`
- **remove_index_named**`(self: &mut Self, name: &str) -> &mut IndexBuilder`
- **remove_morph**`(self: &mut Self, name: &str) -> &mut MorphBuilder`
- **remove_reference**`(self: &mut Self, name: &str, table: &str) -> &mut ReferenceBuilder`
- **remove_timestamps**`(self: &mut Self) -> &mut TimestampsBuilder`
- **remove_unique_constraint**`(self: &mut Self, columns: impl Trait) -> &mut UniqueBuilder`
- **remove_unique_constraint_named**`(self: &mut Self, name: &str)`
- **rename**`(self: &mut Self, from: &str, to: &str)`
- **rename_index**`(self: &mut Self, from: &str, to: &str)`
- **serial**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **small_integer**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **smallserial**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **soft_delete**`(self: &mut Self) -> &mut ColumnBuilder`
- **string**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **table_name**`(self: &Self) -> &str`
- **temporary**`(self: &mut Self) -> &mut Self`
- **text**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **time**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **timestamp**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **timestamp_naive**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **timestamps**`(self: &mut Self) -> &mut TimestampsBuilder`
- **tsmultirange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **tsquery**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **tsrange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **tstzmultirange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **tstzrange**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **tsvector**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **unique**`(self: &mut Self, columns: impl Trait) -> &mut IndexBuilder`
- **unique_constraint**`(self: &mut Self, columns: impl Trait) -> &mut UniqueBuilder`
- **unlogged**`(self: &mut Self) -> &mut Self`
- **uuid**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`
- **uuid_id**`(self: &mut Self) -> &mut ColumnBuilder`
- **validate_check_constraint**`(self: &mut Self, name: &str)`
- **validate_constraint**`(self: &mut Self, name: &str)`
- **xml**`(self: &mut Self, name: &str) -> &mut ColumnBuilder`

### `TableNames`

- `fn` **is_empty**`(self: &Self) -> bool` — True when both affixes are empty
- `fn` **new**`(prefix: &str, suffix: &str) -> Self` — `prefix` before and `suffix` after every table name
- `fn` **table**`(self: &Self, name: &str) -> String` — `name` with the affixes around it (Rails `proper_table_name`)

### `TableSpec`

- `fn` **column**`(self: &Self, name: &str) -> Option<&ColumnSpec>` — The column called `name`

### `TaskMessage`

- `variant` **AlreadyExists** — `Database 'name' already exists` (stderr)
- `variant` **Created** — `Created database 'name'` (Rails writes it to stdout)
- `variant` **Dropped** — `Dropped database 'name'` (stdout)
- `fn` **is_error**`(self: &Self) -> bool` — Rails writes this one to stderr

### `UniqueBuilder`

- `fn` **deferrable**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY DEFERRED` (Rails `deferrable: :deferred`)
- `fn` **deferrable_immediate**`(self: &mut Self) -> &mut Self` — `DEFERRABLE INITIALLY IMMEDIATE` (Rails `deferrable: :immediate`)
- `fn` **name**`(self: &mut Self, name: &str) -> &mut Self` — The constraint's name instead of `uniq_rails_<hash>`
- `fn` **nulls_not_distinct**`(self: &mut Self) -> &mut Self` — `NULLS NOT DISTINCT`: a null equals another null (PostgreSQL 15)
## `migrate::reflect`

- `enum` **DbAction** — What a foreign key does when the referenced row changes
- `struct` **DbCheck**` { name: Option<String>, table: String, expression: String, validated: bool }` — One `CHECK` constraint
- `struct` **DbColumn**` { name: String, sql_type: String, ty: DbColumnType, array: bool, null: bool, default: Option<DbDefault>, limit: Option<u32>, precision: Option<u32>, scale: Option<u32>, primary_key: bool, auto_increment: bool, comment: Option<String>, collation: Option<String>, generated: Option<String>, generated_virtual: bool, identity: bool, serial: bool, default_sql: Option<String>, domain_base: Option<String> }` — One column of a table or view, in table order
- `enum` **DbColumnType** — A column's type, as the database reports it
- `enum` **DbDefault** — A column default: a literal, or an expression the database evaluates
- `struct` **DbEnum**` { name: String, values: Vec<String> }` — A PostgreSQL enum type
- `struct` **DbExclusion**` { name: String, table: String, expression: String, where_clause: Option<String>, using: String, deferrable: bool, initially_deferred: bool }` — One exclusion constraint (PostgreSQL)
- `struct` **DbForeignKey**` { name: Option<String>, from_table: String, to_table: String, columns: Vec<String>, primary_keys: Vec<String>, on_delete: DbAction, on_update: DbAction, deferrable: bool, initially_deferred: bool, validated: bool }` — One foreign key
- `struct` **DbIndex**` { name: String, table: String, columns: Vec<String>, expressions: Vec<String>, unique: bool, where_clause: Option<String>, comment: Option<String>, using: Option<String>, desc: Vec<String>, order: Vec<(String, String)>, opclass: Vec<(String, String)>, nulls_not_distinct: bool, include: Vec<String>, valid: bool }` — One index (the primary key's is not listed), columns in key order
- `struct` **DbTable**` { name: String, comment: Option<String>, options: Option<String>, columns: Vec<DbColumn>, indexes: Vec<DbIndex>, foreign_keys: Vec<DbForeignKey>, checks: Vec<DbCheck>, uniques: Vec<DbUnique>, exclusions: Vec<DbExclusion>, key_order: Vec<String> }` — One table with everything the catalog says about it: what `db.schema().table(name)` returns and…
- `struct` **DbUnique**` { name: String, table: String, columns: Vec<String>, deferrable: bool, initially_deferred: bool, nulls_not_distinct: bool }` — One `UNIQUE` constraint (PostgreSQL; SQLite's are indexes)
- `struct` **DbView**` { name: String, sql: String, materialized: bool }` — A view read back: the name and the `SELECT` it is defined by
- `struct` **DbVirtualTable**` { name: String, module: String, values: Vec<String> }` — A SQLite virtual table: `CREATE VIRTUAL TABLE name USING module(values)`
- `enum` **PgKind** — A PostgreSQL-only column type the typed API has a value type for: what [`DbColumn::pg_kind`]…
- `struct` **PgType**` { oid: u32, name: String, delimiter: char }` — One entry of the PostgreSQL type map, read from `pg_type` / `pg_range`
- `struct` **PkSequence**` { column: String, sequence: Option<QualifiedName> }` — A primary key's column and the sequence behind it, if it has one (Rails' `pk_and_sequence_for`)
- `trait` **Reflect** — `db.schema()` on any executor: a pool, a transaction, a connection
- `struct` **SchemaReader** — The reader behind `db.schema()`
- `fn` **sqlite_cast_decimal**`(sql_type: &str, value: f64) -> Option<Decimal>` — Rails `connection.type_map.lookup(sql_type).cast(value)` for a SQLite `decimal(p, s)` /…
- `fn` **sqlite_lookup_limit**`(sql_type: &str) -> Option<u32>` — Rails `connection.type_map.lookup(sql_type).send(:_limit)` for SQLite: `bigint` is an 8-byte…
- `fn` **sqlite_lookup_type**`(sql_type: &str) -> Option<&str>` — Rails `connection.type_map.lookup(sql_type).type` for SQLite, whose declared types are looked up by…

### `DbAction`

- `variant` **Cascade** — `CASCADE` (Rails `:cascade`)
- `variant` **NoAction** — `NO ACTION`, the database default; the dump writes no option for it
- `variant` **Restrict** — `RESTRICT` (Rails `:restrict`)
- `variant` **SetDefault** — `SET DEFAULT`
- `variant` **SetNull** — `SET NULL` (Rails `:nullify`)

### `DbColumn`

- `fn` **default_bool**`(self: &Self) -> Option<bool>` — A boolean column's literal default
- `fn` **default_expression**`(self: &Self) -> Option<&str>` — The default expression's text, when it is one (`now()`)
- `fn` **default_function**`(self: &Self) -> Option<&str>` — Rails' `column.default_function` (PostgreSQL): the catalog's default text when the column has no…
- `fn` **default_text**`(self: &Self) -> Option<&str>` — The default as Rails' `column.default`: the literal's text, `None` for no default or for an…
- `fn` **pg_kind**`(self: &Self) -> Option<PgKind>` — Which PostgreSQL-only type this column is (`point`, `inet`, `int4range`, `hstore`, ..), `None` for…
- `fn` **rails_sql_type**`(self: &Self) -> &str` — Rails `column.sql_type`: the declared type without the array suffix (`character varying(255)` for a…
- `fn` **rails_type**`(self: &Self) -> String` — Rails' `column.type`: the symbol the adapter's type map gives the declared type (`:string`…

### `DbColumnType`

- `variant` **BigInt** — `bigint` / `int8` (Rails `:bigint`)
- `variant` **Blob** — `bytea` / `blob` (Rails `:binary`)
- `variant` **Boolean** — `boolean` (Rails `:boolean`)
- `variant` **Day** — `date` (Rails `:date`)
- `variant` **Double** — `double precision` / `float8` (Rails `:float`)
- `variant` **Guid** — `uuid` (Rails `:uuid`)
- `variant` **Integer** — `integer` / `int4` (Rails `:integer`)
- `variant` **JsonBinary** — `jsonb` (Rails `:jsonb`)
- `variant` **JsonPlain** — `json` (Rails `:json`)
- `variant` **LongText** — `text` / `clob` (Rails `:text`)
- `variant` **Moment** — `timestamp` / `datetime`, without a zone
- `variant` **MomentTz** — `timestamptz`
- `variant` **Numeric** — `numeric` / `decimal`; `precision` and `scale` carry its digits (Rails `:decimal`)
- `variant` **Other** — Anything else; `DbColumn::sql_type` has the declared text
- `variant` **Real** — `real` / `float4` (Rails `:float`)
- `variant` **SmallInt** — `smallint` / `int2` (Rails `:integer, limit: 2`)
- `variant` **TimeOfDay** — `time` without a zone (Rails `:time`); `precision` carries its fractional digits
- `variant` **Varchar** — `varchar(n)` / `character varying`

### `DbDefault`

- `variant` **Expression** — `now()`, `CURRENT_TIMESTAMP`, `nextval(..)`
- `variant` **Literal** — `'hello'`, `0`, `true`: the value without quotes or a cast

### `DbForeignKey`

- `fn` **column**`(self: &Self) -> &str` — The single column of a one-column key

### `DbTable`

- `fn` **primary_key**`(self: &Self) -> Vec<&str>` — The primary key columns, in key order (column order when the key order is unknown)

### `DbVirtualTable`

- `fn` **parse**`(name: &str, sql: &str) -> Option<Self>` — The table a `CREATE VIRTUAL TABLE name USING module(args)` statement defines (SQLite's…

### `PgKind`

- `variant` **Bit** — `bit(n)`
- `variant` **Box** — `box`
- `variant` **Cidr** — `cidr` (a network address)
- `variant` **Circle** — `circle`
- `variant` **Citext** — `citext` (the `citext` extension's case-insensitive text)
- `variant` **DateRange** — `daterange`
- `variant` **Hstore** — `hstore` (the `hstore` extension's key-value type)
- `variant` **Inet** — `inet` (a host address with an optional netmask)
- `variant` **Int4Range** — `int4range`
- `variant` **Int8Range** — `int8range`
- `variant` **Interval** — `interval`
- `variant` **LSeg** — `lseg` (a line segment)
- `variant` **Line** — `line`
- `variant` **MacAddr** — `macaddr`
- `variant` **Money** — `money` (fixed-point, scale 2)
- `variant` **NumRange** — `numrange`
- `variant` **Path** — `path`
- `variant` **Point** — `point`
- `variant` **Polygon** — `polygon`
- `variant` **TsRange** — `tsrange` (timestamps without a zone)
- `variant` **TsTzRange** — `tstzrange` (timestamps with a zone)
- `variant` **VarBit** — `bit varying(n)`
- `fn` **parse**`(sql_type: &str) -> Option<Self>` — The kind a declared type text names (`int4range`, `character varying` is none)

### `PgType`

- `fn` **delimiter**`(self: &Self) -> char` — Rails `OID::Array#delimiter`
- `fn` **serialize_integer_array**`(self: &Self, values: &[i64]) -> Result<String>` — Rails `type.serialize(array)` for an array of integers: `{1,2}`; a value past the element type's…
- `fn` **serialize_integer_range**`(self: &Self, lo: i64, hi: i64, exclude_end: bool) -> Result<String>` — Rails `type.serialize(lo..hi)` for an integer range: `[lo,hi]` (`[lo,hi)` when `exclude_end`)

### `Reflect`

- `fn` **schema**`(self: &Self) -> SchemaReader` — Read the live schema

### `SchemaReader`


#### `impl`

- **all_tables**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **check_coded_columns**`(self: &Self) -> Result<()>`
- **check_constraint_exists_with**`(self: &Self, table: &str, with: impl Trait) -> Result<bool>`
- **check_constraint_name_exists**`(self: &Self, table: &str, name: &str) -> Pin<Box<dyn Future + Send>>`
- **check_constraints**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **check_constraints_of**`(self: &Self) -> Result<Vec<DbCheck>>`
- **client_min_messages**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **collation**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **column**`(self: &Self, table: &str, name: &str) -> Pin<Box<dyn Future + Send>>`
- **column_exists**`(self: &Self, table: &str, name: &str) -> Pin<Box<dyn Future + Send>>`
- **column_exists_of**`(self: &Self, column: C) -> Result<bool>`
- **column_exists_with**`(self: &Self, table: &str, name: &str, with: impl Trait) -> Result<bool>`
- **column_of**`(self: &Self, _column: C) -> Result<Option<DbColumn>>`
- **columns**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **columns_of**`(self: &Self) -> Result<Vec<DbColumn>>`
- **copy_table**`(self: &Self, from: &str, to: &str, options: &CopyTable) -> Pin<Box<dyn Future + Send>>`
- **ctype**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **current_database**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **current_schema**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **data_source_exists**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>`
- **data_sources**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **database_version**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **default_sequence_name**`(self: &Self, table: &str, pk: &str) -> Pin<Box<dyn Future + Send>>`
- **encoding**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **enums**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **exclusion_constraints**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **extension_enabled**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>`
- **extensions**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **foreign_key_exists**`(self: &Self, table: &str, to_table: &str) -> Pin<Box<dyn Future + Send>>`
- **foreign_key_exists_of**`(self: &Self, _column: C) -> Result<bool>`
- **foreign_key_exists_on**`(self: &Self, table: &str, column: &str) -> Pin<Box<dyn Future + Send>>`
- **foreign_key_exists_with**`(self: &Self, table: &str, with: impl Trait) -> Result<bool>`
- **foreign_key_name_exists**`(self: &Self, table: &str, name: &str) -> Pin<Box<dyn Future + Send>>`
- **foreign_keys**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **foreign_keys_of**`(self: &Self) -> Result<Vec<DbForeignKey>>`
- **foreign_table_exists**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>`
- **foreign_tables**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **index_exists**`(self: &Self, table: &str, columns: &[&str]) -> Pin<Box<dyn Future + Send>>`
- **index_exists_of**`(self: &Self, _column: C) -> Result<bool>`
- **index_exists_with**`(self: &Self, table: &str, columns: &[&str], with: impl Trait) -> Result<bool>`
- **index_name_exists**`(self: &Self, table: &str, name: &str) -> Pin<Box<dyn Future + Send>>`
- **index_named**`(self: &Self, table: &str, name: &str) -> Pin<Box<dyn Future + Send>>`
- **indexes**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **indexes_of**`(self: &Self) -> Result<Vec<DbIndex>>`
- **pg_type**`(self: &Self, oid: u32) -> Pin<Box<dyn Future + Send>>`
- **pk_and_sequence_for**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **primary_key**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **primary_key_of**`(self: &Self) -> Result<Vec<String>>`
- **reset_pk_sequence**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **reset_pk_sequence_named**`(self: &Self, table: &str, primary_key: &str, sequence: &str) -> Pin<Box<dyn Future + Send>>`
- **schema_exists**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>`
- **schema_names**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **sequence_name**`(self: &Self) -> Result<Option<String>>`
- **serial_sequence**`(self: &Self, table: &str, column: &str) -> Pin<Box<dyn Future + Send>>`
- **set_pk_sequence**`(self: &Self, table: &str, value: i64) -> Pin<Box<dyn Future + Send>>`
- **table**`(self: &Self, name: &str) -> Pin<Box<dyn Future + Send>>`
- **table_alias_length**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **table_exists**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **table_exists_of**`(self: &Self) -> Result<bool>`
- **tables**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **unique_constraints**`(self: &Self, table: &str) -> Pin<Box<dyn Future + Send>>`
- **view_exists**`(self: &Self, view: &str) -> Pin<Box<dyn Future + Send>>`
- **views**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
- **virtual_tables**`(self: &Self) -> Pin<Box<dyn Future + Send>>`
## `model`

- `trait` **AbstractModel** — Rails `self.abstract_class = true`: a parent that maps no table
- `struct` **Base** — `ActiveRecord::Base`: the root every model descends from
- `struct` **ByKey** — A stored record compared the way Rails compares records (`==`, `eql?`, `hash` and `<=>`): by model…
- `trait` **Callbacks** — The points where application code joins a write, one function each
- `trait` **Column** — A typed column constant such as `Post::title`
- `struct` **DelegatedInfo**` { role: &str, types: &[&str], foreign_type: &str, foreign_key: &str }` — One `#[delegated_type]` declaration, as reflection reads it: the role, the typed set of delegate…
- `struct` **Draft** — The values a `before_*` hook sees and may change: the columns the create shape or the changeset…
- `struct` **DynColumn** — One column of `M`, found by its name
- `trait` **ExecutorGuards** — The guard constructors of an executor: Rails' `Model.no_touching { .. }` and…
- `trait` **FixtureRecord** — What `Fixtures::get` answers: the model itself, or for a model declared `strict_loading_by_default`…
- `trait` **GeneratesTokens** — `generate_token_for`, `find_by_token_for` and `find_by_token_for!` (Rails `ActiveRecord::TokenFor`)
- `trait` **Instantiable** — A class that can be instantiated (Rails `new`): every writable `#[model]`
- `trait` **Keyed** — A model that has a primary key (Rails `primary_key`): `Key` is the type of that key (an `Id<Self>`…
- `trait` **Model** — A struct that maps to one table
- `struct` **NPlusOneRecord** — A record in Rails' `strict_loading!(mode: :n_plus_one_only)`
- `trait` **Ordered** — A model whose unordered `first`, `last`, `first_n`, `last_n`, `nth` and `nth_last` have an order to…
- `trait` **Record** — Operations on one stored record
- `trait` **Required** — `.required()` on the result of a finder (`find_by`, `first`, `last`): `Ok(None)` becomes…
- `trait` **SecureToken** — A `String` column declared `#[column(secure_token)]`: the token length, and the columns…
- `trait` **SignedId** — `signed_id`, `find_signed` and `find_signed!` (Rails `ActiveRecord::SignedId`)
- `trait` **SoftDelete** — A model with `#[soft_delete] deleted_at: Option<Timestamp>`: `delete` and `delete_all` set the…
- `trait` **StiWithin** — `Self` is a single-table-inheritance model whose query may be read as a query of `N`: `N` is `Self`…
- `trait` **TokenFor** — One `generates_token_for` definition of model `M`, declared as a type with `token_for!` (or…
- `trait` **Writable** — A model that can be created; `New` is its create shape with nothing set
- `fn` **bind_is_blank**`(bind: &Bind) -> bool` — Whether a bound value is a blank string (Rails `blank?`: empty or only whitespace): a secure token…
- `fn` **instantiate**`() -> M::Shape` — `M.new` through [`Instantiable`]: compiles only for a class that can be instantiated
- `fn` **secure_token**`() -> String` — A random base58 token of `N` characters (24 unless the column says `secure_token(length = n)`)

### `AbstractModel`

- `fn` **abstract_class**`() -> bool` — Rails `abstract_class?`
- `fn` **base_class**`() -> bool` — Rails `base_class?`
- `fn` **base_class_name**`() -> &str` — Rails `base_class`: an abstract class is its own base

### `Base`

- `fn` **abstract_class**`() -> bool` — Rails `ActiveRecord::Base.abstract_class?`

### `Callbacks`

- `fn` **after_commit**`(self: &Self, _op: Op)` — After the enclosing transaction commits, in the order the writes were made
- `fn` **after_commit_in**`(self: &Self, _op: Op, _db: &Db) -> impl Trait` — After the outermost transaction committed, on the pool, once per row, in the order the writes were…
- `fn` **after_rollback**`(self: &Self, _op: Op)` — After the write was undone: the transaction rolled back or failed to commit, or a savepoint around…
- `fn` **after_validation_in**`(_draft: &mut Draft<Self>, _db: &E) -> impl Trait` — The chain's `after_validation` that may read and write: it receives the executor the write runs on
- `fn` **after_write**`(self: &Self, _op: Op, _db: &E) -> impl Trait` — After the statement, on the same transaction: an `Err` fails the call, so the block that holds the…
- `fn` **after_write_in**`(self: &Self, _op: Op, _db: &E) -> impl Trait` — `after_write` that may take a row lock: it receives a [`Lockable`] primary executor, so the hook…
- `fn` **before_commit_in**`(self: &Self, _op: Op, _tx: &Transaction) -> impl Trait` — Just before the outermost transaction commits, inside it, once per row (Rails…
- `fn` **before_create**`(_new: &mut Draft<Self>) -> Result<()>` — Normalise or reject a row about to be inserted
- `fn` **before_destroy**`(self: &Self) -> Result<()>` — Stop or allow a delete
- `fn` **before_destroy_in**`(self: &Self, _db: &E) -> impl Trait` — `before_destroy` that may read: it receives the executor the delete runs on, so a hook can look at…
- `fn` **before_save_in**`(_draft: &mut Draft<Self>, _op: Op, _db: &E) -> impl Trait` — `before_create` / `before_update` that may read and write: it receives the executor the write runs…
- `fn` **before_update**`(_changes: &mut Draft<Self>) -> Result<()>` — Normalise or reject the changes about to be written; `Draft::record` is the row they apply to
- `fn` **callbacks**`(_chain: &mut Chain<Self>)` — Register callbacks: any number per point (`before_validation`, `before_save`, `around_save`…
- `fn` **validate_in**`(_draft: &Draft<Self>, _errors: &mut ValidationErrors, _db: &E) -> impl Trait` — A rule that reads the database (Rails `validate :author_is_active`, with a query in it): it…

### `Draft<M>`

- `fn` **clear**`(self: &mut Self, _column: C)` — Set a nullable column to NULL
- `fn` **current**`(self: &Self, _column: C) -> Option<C::Type>` — What the record holds in the column once this write is applied: the value the write sets, else the…
- `fn` **get**`(self: &Self, _column: C) -> Option<C::Type>` — The value this write gives the column; `None` when it sets none, sets NULL, or (in an update) sets…
- `fn` **is_set**`(self: &Self, _column: C) -> bool` — Whether this write sets the column (to a value, an expression or NULL)
- `fn` **record**`(self: &Self) -> Option<&M>` — The stored row an update applies to; `None` while creating
- `fn` **set**`(self: &mut Self, _column: C, value: impl Trait)` — Give the column a value, replacing what the write set before

### `DynColumn<M>`

- `fn` **eq**`(self: Self, value: V) -> Cond<M>` — `column = value`
- `fn` **eq_text**`(self: Self, value: &str) -> Cond<M>` — `column = value` for a text value, as `find_by("name" => "Dune")` writes it
- `fn` **info**`(self: &Self) -> &ColumnInfo` — What is known about the column
- `fn` **name**`(self: &Self) -> &str` — The column's database name
- `fn` **named**`(name: &str) -> Option<Self>` — The column named `name` (its database name or its field name), or `None`

### `ExecutorGuards`

- `fn` **is_preventing_writes**`(self: &Self) -> bool` — Rails `connection.preventing_writes?`
- `fn` **no_touching**`(self: &Self) -> NoTouch<Self>` — Rails `Model.no_touching { .. }` as a value: an executor on which `touch`, `touch_later` and…
- `fn` **no_touching_all**`(self: &Self) -> NoTouch<Self>` — `ActiveRecord::Base.no_touching { .. }`: no table is touched through the guard
- `fn` **no_touching_for**`(self: &Self) -> bool` — Rails `Model.no_touching?`: whether a guard on this executor covers `M`
- `fn` **preventing_writes**`(self: &Self) -> PreventWrites<Self>` — Rails `ActiveRecord::Base.while_preventing_writes { .. }` as a value: an executor on which every…
- `fn` **suppress**`(self: &Self) -> Suppressed<Self>` — Rails `Model.suppress { .. }` as a value: `create` and `update` of `M` through the returned…

### `GeneratesTokens`

- `fn` **find_by_token_for**`(token: &str) -> Run<impl Trait, AnyExec>` — `Model.find_by_token_for(:purpose, token)`
- `fn` **find_by_token_for_or_fail**`(token: &str) -> Run<impl Trait, AnyExec>` — `Model.find_by_token_for!(:purpose, token)`
- `fn` **generate_token_for**`(self: &Self) -> Result<String>` — `record.generate_token_for(:purpose)`

### `Instantiable`

- `fn` **instantiate**`() -> Self::Shape` — `Model.new` (the same as the model's own `new()`)

### `Keyed`

- `fn` **find**`(key: impl Trait) -> Run<impl Trait, AnyExec>` — The row with this key, or `Error::NotFound`
- `fn` **find_many**`(keys: impl Trait) -> Run<impl Trait, AnyExec>` — The rows with these keys, in the order given
- `fn` **find_present**`(keys: impl Trait) -> Run<impl Trait, AnyExec>` — The rows with these keys that exist (Rails `where(id: ids)`): a missing key is no row, not an…
- `fn` **ids**`() -> Run<impl Trait, AnyExec>` — The key of every row
- `fn` **key**`(self: &Self) -> Self::Key` — This record's key
- `fn` **query_constraints_list**`() -> Option<&[&str]>` — The columns rows are addressed by when they are not the primary key (Rails…

### `Model`


#### `trait Model`

- **abstract_class**`() -> bool`
- **all**`() -> Run<impl Trait, AnyExec>`
- **attribute_for_inspect**`(self: &Self, column: C) -> String`
- **attribute_inspect**`(self: &Self, _column: C) -> String`
- **attributes_for_inspect**`() -> Option<Vec<ColumnRef<Self>>>`
- **average**`(expr: X) -> Run<impl Trait, AnyExec>`
- **base_class**`() -> bool`
- **base_class_name**`() -> &str`
- **becomes**`(self: &Self) -> Result<T>`
- **becomes_as**`(self: &Self) -> Result<T>`
- **becomes_as_changes**`(self: &Self) -> Result<T::Changes>`
- **column_named**`(name: &str) -> Option<DynColumn<Self>>`
- **content_columns**`() -> Vec<&ColumnInfo>`
- **count**`() -> Run<impl Trait, AnyExec>`
- **count_for**`(relation: A, parents: &[Self]) -> Run<impl Trait, AnyExec>`
- **count_for_keyed**`(relation: A, parents: &[Self]) -> Run<impl Trait, AnyExec>`
- **counter_cache_columns**`() -> Vec<&str>`
- **create**`(new: N) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **declared_query_constraints**`() -> Option<&[&str]>`
- **delete_by**`(condition: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **descends_from_base**`() -> bool`
- **destroy_all**`() -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **destroy_by**`(condition: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **deterministic_encrypted_attributes**`() -> Vec<&str>`
- **encrypted_attributes**`() -> Vec<&str>`
- **exists**`() -> Run<impl Trait, AnyExec>`
- **fifth**`() -> Run<impl Trait, AnyExec>`
- **filter**`(condition: C) -> Query<Self, Self::QueryScope, Self::DefaultLoads>`
- **filter_attributes**`() -> Vec<String>`
- **find_by**`(condition: C) -> Run<impl Trait, AnyExec>`
- **find_or_create_by**`(new: N) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **first**`() -> Run<impl Trait, AnyExec>`
- **fourth**`() -> Run<impl Trait, AnyExec>`
- **full_inspect**`(self: &Self) -> String`
- **group**`(keys: G) -> Grouped<Self::QueryScope, Self, G::Output>`
- **has_attribute**`(name: &str) -> bool`
- **inspect**`(self: &Self) -> String`
- **inspect_class**`() -> Run<impl Trait, AnyExec>`
- **joins**`(relation: J) -> Query<Self, J::Inner, Self::DefaultLoads>`
- **last**`() -> Run<impl Trait, AnyExec>`
- **left_joins**`(relation: J) -> Query<Self, J::Outer, Self::DefaultLoads>`
- **left_outer_joins**`(relation: J) -> Query<Self, J::Outer, Self::DefaultLoads>`
- **maximum**`(expr: X) -> Run<impl Trait, AnyExec>`
- **minimum**`(expr: X) -> Run<impl Trait, AnyExec>`
- **none**`() -> Query<Self, Self::QueryScope, Self::DefaultLoads>`
- **normalize_value_for**`(column: C, value: V) -> Option<C::Type>`
- **paginate**`(page: u64, page_size: u64) -> Run<impl Trait, AnyExec>`
- **pretty_print**`(self: &Self) -> String`
- **query**`() -> Query<Self, Self::QueryScope, Self::DefaultLoads>`
- **routed**`(registry: &Registry, scope: &Scope) -> Result<Routed>`
- **second**`() -> Run<impl Trait, AnyExec>`
- **second_to_last**`() -> Run<impl Trait, AnyExec>`
- **set_attributes_for_inspect**`(columns: impl Trait) -> InspectList<Self>`
- **set_attributes_for_inspect_all**`() -> InspectList<Self>`
- **sole**`() -> Run<impl Trait, AnyExec>`
- **sti_name**`() -> String`
- **sum**`(expr: X) -> Run<impl Trait, AnyExec>`
- **take_n**`(n: u64) -> Run<impl Trait, AnyExec>`
- **third**`() -> Run<impl Trait, AnyExec>`
- **third_to_last**`() -> Run<impl Trait, AnyExec>`
- **unscoped**`() -> Query<Self>`
- **validators**`() -> &[RuleInfo]`
- **validators_on**`(_column: C) -> Vec<&RuleInfo>`
- **where_attribute**`(name: &str, value: &str) -> Result<Cond<Self>>`

### `NPlusOneRecord<T>`

- `fn` **is_strict_loading**`(self: &Self) -> bool` — The record is strict-loading (Rails `strict_loading?`) though its own reads are allowed
- `fn` **is_strict_loading_all**`(self: &Self) -> bool` — Rails `strict_loading_all?`: not the mode of this record
- `fn` **is_strict_loading_n_plus_one_only**`(self: &Self) -> bool` — Rails `strict_loading_n_plus_one_only?`: the mode of this record
- `fn` **related**`(self: &Self, relation: R) -> R::Card::RowsInN` — [`Record::related`] for this mode: a collection comes back with every row strict, a single row in…
- `fn` **related_through**`(self: &Self, relation: R) -> Query<R::Target, R::Scope, (CollectionMark, LazyLoads<R>)>` — [`Record::related_through`] for this mode
- `fn` **related_unscoped**`(self: &Self, relation: R) -> R::Card::RowsInN` — [`Record::related_unscoped`] for this mode
- `fn` **reload**`(self: &Self) -> Run<impl Trait, AnyExec>` — Rails `reload`: the row read again, in the mode, with nothing loaded

### `Record`


#### `trait Record`

- **assoc**`(self: &Self, _relation: R) -> R::Proxy`
- **change**`(self: &Self) -> Self::Changes`
- **decrement**`(self: &Self, column: C, by: i64) -> Result<Self::Changes>`
- **decrement_now**`(self: &Self, column: C, by: i64) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **delete**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **destroy**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **destroy_saved**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **destroy_with**`(self: Self, _relation: R, parent: &R::Target) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **increment**`(self: &Self, column: C, by: i64) -> Result<Self::Changes>`
- **increment_now**`(self: &Self, column: C, by: i64) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **into_change**`(self: Self) -> Self::Changes`
- **is_strict_loading**`(self: &Self) -> bool`
- **is_strict_loading_all**`(self: &Self) -> bool`
- **is_strict_loading_n_plus_one_only**`(self: &Self) -> bool`
- **lock**`(self: &Self) -> Run<impl Trait, Locking>`
- **readonly**`(self: Self) -> Readonly<Self>`
- **regenerate**`(self: &Self, column: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **related**`(self: &Self, relation: R) -> R::Card::RowsIn`
- **related_through**`(self: &Self, relation: R) -> Query<R::Target, R::Scope, LazyLoads<R>>`
- **related_unscoped**`(self: &Self, relation: R) -> R::Card::RowsIn`
- **reload**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **reload_unscoped**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **strict_loading**`(self: Self) -> Self::Loaded`
- **strict_loading_n_plus_one**`(self: Self) -> NPlusOneRecord<Self::Loaded>`
- **strict_loading_off**`(self: Self) -> Self::Loaded`
- **toggle**`(self: &Self, column: C) -> Self::Changes`
- **toggle_now**`(self: &Self, column: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch_at**`(self: &Self, time: Timestamp) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch_columns**`(self: &Self, columns: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch_columns_at**`(self: &Self, columns: C, time: Timestamp) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch_columns_later**`(self: &Self, columns: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch_later**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **touch_saved**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **try_destroy**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **update**`(self: &Self, changes: C) -> Run<impl Trait, PrimaryOnly<Self::Write>>`
- **valid**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **valid_in**`(self: &Self, context: impl Trait) -> Result<(), ValidationErrors>`
- **valid_in_with**`(self: &Self, context: impl Trait, children: impl Trait) -> Result<(), ValidationErrors>`
- **valid_with**`(self: &Self, children: impl Trait) -> Result<(), ValidationErrors>`
- **valid_without_queries**`(self: &Self) -> Result<(), ValidationErrors>`
- **with_lock**`(self: &Self, f: F) -> Run<impl Trait, PrimaryOnly>`

### `Required`

- `fn` **required**`(self: Self) -> Result<M>` — The row, or `Error::NotFound`

### `SignedId`

- `fn` **find_signed**`(token: &str) -> Run<impl Trait, AnyExec>` — `Model.find_signed(token)`: the record, or `None` for a token that does not verify or a record that…
- `fn` **find_signed_or_fail**`(token: &str) -> Run<impl Trait, AnyExec>` — `Model.find_signed!(token)`: `Error::InvalidSignature` for a token that does not verify…
- `fn` **find_signed_or_fail_with**`(token: &str, options: Signing) -> Run<impl Trait, AnyExec>` — `Model.find_signed!(token, purpose: .., on_rotation: ..)`
- `fn` **find_signed_with**`(token: &str, options: Signing) -> Run<impl Trait, AnyExec>` — `Model.find_signed(token, purpose: .., on_rotation: ..)`
- `fn` **signed_id**`(self: &Self) -> Result<String>` — `record.signed_id`: a token for this record's key, signed with the process-wide verifiers (or those…
- `fn` **signed_id_with**`(self: &Self, options: Signing) -> Result<String>` — `record.signed_id(purpose: .., expires_in: .., expires_at: ..)`

### `SoftDelete`

- `fn` **force_destroy**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>` — Really delete the row (paranoia's `really_destroy!`): `destroy` on a plain model (hooks…
- `fn` **restore**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Write>>` — Clear the deletion marker and set `updated_at`, as an update: its hooks run, no validation does

### `TokenFor`

- `fn` **data**`(record: &M) -> Self::Data` — The block (`password_digest.to_s[-(31 + 22), 10]`)

### `Writable`

- `fn` **insert_select**`(columns: C, query: Select<S, T>) -> InsertSelect<Self>` — `INSERT INTO table (columns) SELECT …`: copy what a typed select returns into this model's table in…
## `model::access`

- `trait` **Access** — Rails `ActiveModel::Access` for every model
- `trait` **Attributes** — A column, or a tuple of columns, read from a record in the order given

### `Access`

- `fn` **slice**`(self: &Self, columns: A) -> Vec<(&str, Bind)>` — The columns' names and values, in the order asked for (Rails `record.slice(:z, :x)`)
- `fn` **values_at**`(self: &Self, columns: A) -> A::Values` — The columns' values, in the order asked for (Rails `record.values_at(:z, :x)`)
## `model::naming`

- `trait` **Conversion** — Rails `ActiveModel::Naming` and `ActiveModel::Conversion` for every model
- `struct` **ModelName**` { name: String, singular: String, plural: String, element: String, human: String, collection: String, singular_route_key: String, route_key: String, param_key: String, i18n_key: String, uncountable: bool }` — Rails `ActiveModel::Name`: every field is derived from the name and can be replaced

### `Conversion`

- `fn` **model_name**`() -> ModelName` — The model's name in every form (Rails `Post.model_name`)
- `fn` **to_model**`(self: &Self) -> &Self` — The record itself (Rails `to_model`)
- `fn` **to_partial_path**`(self: &Self) -> String` — The path of the partial that renders one record: `posts/post`

### `ModelName`

- `fn` **in_namespace**`(name: &str, namespace: &str) -> Self` — The forms of a name in an isolated namespace: routes and parameters leave the namespace out (Rails…
- `fn` **new**`(name: &str) -> Self` — The forms of `name`; `::` separates a namespace, as in Ruby
- `fn` **with_inflections**`(name: &str, namespace: Option<&str>, plural_of: impl Trait, singular_of: impl Trait) -> Self` — The forms with another language's plural and singular rules (Rails' `locale` argument)
## `model_callbacks`

- `enum` **Kind** — When a callback runs
- `struct` **ModelCallbacks** — The steps of `T` and the callbacks around them
- `type` **Rest** — The rest of the run, which an `around` callback calls (Ruby's `yield`)
- `enum` **Stop** — Why a `before` callback ends the run

### `Kind`

- `variant` **After** — After the step, unless a callback stopped it or it answered `false`
- `variant` **Around** — Around the step: it calls the step itself
- `variant` **Before** — Before the step; it may stop it

### `ModelCallbacks<T>`

- `fn` **after**`(self: &mut Self, step: &str, callback: impl Trait) -> Result<&mut Self>` — Registers a callback that runs after the step
- `fn` **around**`(self: &mut Self, step: &str, callback: impl Trait) -> Result<&mut Self>` — Registers a callback that runs around the step: it is given the rest of the run and calls it
- `fn` **before**`(self: &mut Self, step: &str, callback: impl Trait) -> Result<&mut Self>` — Registers a callback that runs before the step
- `fn` **define**`(self: &mut Self, step: &str) -> &mut Self` — Rails `define_model_callbacks :create`: a step that takes callbacks of every kind
- `fn` **define_only**`(self: &mut Self, step: &str, kinds: &[Kind]) -> &mut Self` — Rails `define_model_callbacks :initialize, only: :after`: a step that takes callbacks of these…
- `fn` **new**`() -> Self` — No steps
- `fn` **responds_to**`(self: &Self, name: &str) -> bool` — Whether a callback can be registered under `name`, such as `before_create`
- `fn` **run**`(self: &Self, step: &str, model: &mut T, block: impl Trait) -> Result<bool>` — Rails `run_callbacks :create do .. end`: runs `block` between the callbacks of `step`, and answers…

### `Stop`

- `variant` **Abort** — Rails `throw :abort`: the step and the `after` callbacks do not run, and [`ModelCallbacks::run`]…
- `variant` **Failed** — An error, which [`ModelCallbacks::run`] returns
## `msgpack`

- `trait` **BinaryScheme** — Which keys a binary attribute uses (see `Scheme`)
- `struct` **EncryptedBinary** — A `bytea`/`blob` column holding an encrypted binary value, as `MessagePack`
- `struct` **MessagePackSerializer** — Serializes a [`Message`] as `MessagePack` (Rails `MessagePackMessageSerializer`)

### `BinaryScheme`

- `fn` **encryptor**`() -> &Encryptor` — The key set
- `fn` **key_provider**`() -> Option<&dyn KeyProvider>` — This attribute's own key provider

### `EncryptedBinary<S>`

- `fn` **new**`(bytes: impl Trait) -> Self` — Wrap plaintext bytes for a write or an equality filter

### `MessagePackSerializer`

- `fn` **dump**`(message: &Message) -> Vec<u8>` — The `MessagePack` bytes of `message`
- `fn` **load**`(bytes: &[u8]) -> Res<Message>` — Parse a message
## `msgpack::wire`

- `const` **EXT_BINARY** — `ActiveModel::Type::Binary::Data`
- `const` **EXT_RECORD** — `ActiveRecord::Base`
- `const` **EXT_TIME_OF_DAY** — The `MessagePack` extension types Rails registers (`ActiveRecord::MessagePack::Extensions`)
- `struct` **MessagePackRecord** — `ActiveRecord::MessagePack`: a record as `MessagePack`
- `struct` **RailsYaml** — Rails' YAML text of a record (`active_record_yaml_version: 2`)

### `MessagePackRecord`

- `fn` **dump**`(row: &T) -> Result<Vec<u8>>` — The bytes of the record: extension 120 holding `[class, new_record, {column => value}]`, and a…
- `fn` **dump_as**`(class: &str, row: &T) -> Result<Vec<u8>>` — `dump` under another class name (a record whose class has since been removed)
- `fn` **dump_unsaved**`(record: &Unsaved<M>) -> Result<Vec<u8>>` — The bytes of a record that is not saved (`Post::new().unsaved(&db)`)
- `fn` **extension_types**`(bytes: &[u8]) -> Vec<i8>` — The extension types `dump` uses for `record`, sorted: Rails' `registered_types`
- `fn` **load**`(bytes: &[u8]) -> Result<T>` — The record the bytes hold
- `fn` **load_unsaved**`(bytes: &[u8]) -> Result<Unsaved<M>>` — The new record of `dump_unsaved`: still not saved, and unchanged, as the format holds no earlier…

### `RailsYaml`

- `fn` **dump**`(record: &M) -> Result<String>` — `YAML.dump(record)`
- `fn` **dump_binds**`(binds: &[Bind], new_record: bool) -> Result<String>` — The YAML of column values in column order (`new_record` is true for a record not yet saved)
- `fn` **dump_list**`(records: impl Trait) -> Result<String>` — `YAML.dump` of a list of records, such as the rows of a query (Rails `[Topic.all].to_yaml`)
- `fn` **dump_partial**`(record: &Partial<M>) -> Result<String>` — `YAML.dump` of a record that was loaded with some of its columns…
- `fn` **dump_tracked**`(record: &Tracked<M>) -> Result<String>` — `YAML.dump(record)` of a record with changes: each changed column has its value and the one it was…
- `fn` **dump_unsaved**`(record: &Unsaved<M>) -> Result<String>` — `YAML.dump(Model.new(..))`: a record that is not saved
- `fn` **dump_with_values**`(row: &WithValues<M, V>) -> Result<String>` — `YAML.dump` of a record with values beside its columns (…
- `fn` **load**`(text: &str) -> Result<M>` — `YAML.unsafe_load(text)` of a record dumped by Active Record 6.0 (the `attributes` format) or 7+
- `fn` **load_binds**`(text: &str) -> Result<Vec<Bind>>` — The column values (in column order) a document holds, for a record that is not saved and so is not…
- `fn` **load_list**`(text: &str) -> Result<Vec<M>>` — The records of `dump_list`
- `fn` **load_partial**`(text: &str) -> Result<Partial<M>>` — The record of `dump_partial`: it has the columns the document has
- `fn` **load_tracked**`(text: &str) -> Result<Tracked<M>>` — The record of `dump_tracked`, with its changes
- `fn` **load_unsaved**`(text: &str) -> Result<Unsaved<M>>` — The new record of `dump_unsaved`: still not saved
- `fn` **load_with_values**`(text: &str) -> Result<WithValues<M, V>>` — The record of `dump_with_values`, with its values
## `password`

- `enum` **Algorithm** — How a `#[column(secure_password)]` column makes its digests
- `const` **DEFAULT_COST** — The bcrypt cost of a `#[column(secure_password)]` without a `cost` (Rails'…
- `const` **MAX_ARGON2_PASSWORD_BYTES** — The longest password an argon2id column takes, in bytes
- `const` **MAX_PASSWORD_BYTES** — The longest password bcrypt reads, in bytes
- `const` **MAX_VERIFY_COST** — The highest cost `verify` accepts in a stored digest
- `const` **MIN_COST** — The lowest cost bcrypt takes (Rails' `BCrypt::Engine::MIN_COST`): what [`set_min_cost`] turns on
- `struct` **PasswordInput**` { password: Option<&str>, confirmation: Option<&str>, challenge: Option<&str> }` — What an assignment of the virtual `password`, `password_confirmation` and `password_challenge`…
- `struct` **Passwords** — The passwords `authenticate_by` checks; build with [`password`] and [`Passwords::and`]
- `struct` **ResetToken** — The password-reset token of a [`ResetsPassword`] column: a signed token that carries the last ten…
- `trait` **ResetsPassword** — A `#[column(secure_password)]` column that has a reset token (every one, unless it says…
- `trait` **Secret** — A password value: `&str`, `String`, or an `Option` of either
- `trait` **SecurePassword** — A `String` digest column declared `#[column(secure_password)]` (Rails `has_secure_password`)
- `fn` **cost**`() -> u32` — The cost of a new digest whose column declares none (Rails `BCrypt::Engine.cost`)
- `fn` **min_cost**`() -> bool` — Whether [`set_min_cost`] is on (Rails `ActiveModel::SecurePassword.min_cost`)
- `fn` **password**`(column: C, secret: impl Trait) -> Passwords<C::Model>` — One password to check against `column` (Rails `authenticate_by(password: ..)`)
- `fn` **set_cost**`(cost: u32)` — Set the cost of a new digest whose column declares none (Rails `BCrypt::Engine.cost = n`)…
- `fn` **set_min_cost**`(on: bool)` — Make every new digest cost [`MIN_COST`], whatever its column declares (Rails…
- `fn` **validate_password**`(digest: Option<&str>, digest_was: Option<&str>, input: PasswordInput) -> Vec<(&str, &str)>` — Rails' `has_secure_password` validations, as `(attribute, message)` pairs in Rails' order
- `fn` **verify**`(stored: &str, plain: &str) -> bool` — Whether `stored` is a bcrypt or argon2id digest of `plain`

### `Algorithm`

- `variant` **Argon2id** — argon2id, a memory-hard hash (19 MiB, 2 passes, 1 lane: OWASP's parameters)
- `variant` **Bcrypt** — bcrypt, as Rails: the default
- `fn` **max_password_bytes**`(self: Self) -> usize` — The longest password the algorithm takes, in bytes

### `Passwords<M>`

- `fn` **and**`(self: Self, _column: C, secret: impl Trait) -> Self` — Another password that must match too (`recovery_password: ..`)

### `ResetsPassword`

- `fn` **find_by_reset_token**`(self: Self, token: &str) -> Run<impl Trait, AnyExec>` — Rails `Model.find_by_password_reset_token(token)`: the record, or `None` for a bad, expired or…
- `fn` **find_by_reset_token_or_fail**`(self: Self, token: &str) -> Run<impl Trait, AnyExec>` — Rails `Model.find_by_password_reset_token!(token)`
- `fn` **reset_token**`(self: Self, record: &Self::Model) -> Result<String>` — Rails `record.password_reset_token`

### `Secret`

- `fn` **secret**`(self: &Self) -> Option<String>` — The text; `None` for NULL or empty

### `SecurePassword`

- `fn` **authenticate**`(self: Self, record: &Self::Model, plain: &str) -> Option<&Self::Model>` — Rails `authenticate(password)`: the record when its digest matches, `None` otherwise (also for a…
- `fn` **digest**`(self: Self, plain: &str) -> Result<String, ValidationErrors>` — The digest of `plain`: the value to write to the column (Rails `password=`)
- `fn` **salt**`(self: Self, record: &Self::Model) -> Option<String>` — The salt of the stored digest, `None` when the digest is blank (Rails `password_salt`)
## `pg`

- `trait` **AreaOps** — `area(self)`: boxes, paths (closed) and circles
- `trait` **BitOps** — Bit-string operators and functions of a `bit` / `bit varying` expression
- `struct` **BitString** — A `bit(n)` or `bit varying(n)` value: a string of bits, written `0` and `1`
- `struct` **Box2D**` { upper_right: Point, lower_left: Point }` — A `box`, stored by PostgreSQL as its upper-right and lower-left corners
- `trait` **BoxOps** — `width` / `height` of a `box`
- `trait` **CenterOps** — Centre and size of a `circle` / `box`
- `struct` **Cidr**` { addr: IpAddr, prefix: u8 }` — A `cidr`: a network, whose host bits are zero
- `struct` **Circle**` { center: Point, radius: f64 }` — A `circle`
- `trait` **CircleOps** — `radius` / `diameter` of a `circle`
- `struct` **Citext** — A `citext` value: text that PostgreSQL compares case-insensitively
- `struct` **Composite** — A column of the composite type `C`; the value is `.0`
- `trait` **CompositeType** — How a value is stored in a column of a user-defined composite type (…
- `struct` **CustomRange** — A bound of the user-defined range type `R`
- `trait` **CustomRangeType** — A user-defined range type (`CREATE TYPE floatrange AS RANGE (subtype = float8)`), Rails'…
- `trait` **GeometricOps** — Operators of a geometric column
- `struct` **Hstore** — An `hstore`: text keys, each with a text value or `NULL`
- `struct` **HstoreArray** — An `hstore[]` column: a one-dimensional array of stores, each possibly `NULL`
- `trait` **HstoreEdit** — The key tests and edits PostgreSQL has over an `hstore`, beyond [`HstoreOps`]
- `trait` **HstoreOps** — Operators of an `hstore` column
- `struct` **Inet**` { addr: IpAddr, prefix: u8 }` — An `inet`: a host address with an optional netmask length
- `enum` **Infinitable** — A date or timestamp that may be `-infinity` or `infinity`, which `chrono` cannot hold
- `struct` **IntervalArray** — An `interval[]` column: a one-dimensional array of intervals, each possibly `NULL`
- `trait` **IntervalOps** — Arithmetic and functions of an `interval` expression
- `struct` **IntervalText** — A string attribute over an `interval` column (Rails `attribute :legacy_term, :string`)
- `struct` **LSeg**` { start: Point, end: Point }` — An `lseg`, a line segment
- `trait` **LengthOps** — `length(self)`: segments and paths
- `struct` **Line**` { a: f64, b: f64, c: f64 }` — A `line`, the infinite line `a*x + b*y + c = 0`
- `trait` **LineRelations** — Relations of two `lseg` or `line` values
- `struct` **Ltree** — An `ltree`: a dot-separated label path such as `1.2.3.4`
- `trait` **LtreeOps** — Operators of an `ltree` column
- `const` **MULTIRANGE_MARK** — Marks a `RETURNING` name as a multirange column
- `struct` **MacAddr** — A `macaddr`
- `trait` **MacOps** — Functions of a `macaddr` expression
- `struct` **Money** — A `money` amount
- `trait` **MoneyOps** — Arithmetic and functions of a `money` expression
- `trait` **MultirangeOps** — Operators of a multirange column (`int4multirange` and the others)
- `trait` **NetFuncs** — Functions and arithmetic of an `inet` or `cidr` expression
- `trait` **NetOps** — Operators of an `inet` or `cidr` column
- `struct` **Oid** — An `oid`: PostgreSQL's unsigned 32-bit object identifier (Rails' `:oid`)
- `struct` **ParseError**` { kind: &str, input: String }` — A text form that is not a value of the type: `"nonsense".parse::<Point>()`
- `struct` **Path**` { closed: bool, points: Vec<Point> }` — A `path`, open or closed
- `trait` **PathOps** — `isclosed` / `isopen` of a `path`
- `struct` **PgInterval**` { months: i32, days: i32, micros: i64 }` — An `interval`, PostgreSQL's three-part duration: months, days and microseconds
- `struct` **PgMultirange** — A PostgreSQL multirange of `T`: an ordered set of disjoint ranges (`int4multirange` is…
- `enum` **PgNumeric** — A `numeric` value that may be `NaN` or (PostgreSQL 14+) infinite, which a [`Decimal`] cannot hold…
- `enum` **PgRange** — A PostgreSQL range of `T`: `int4range` (`PgRange<i32>`), `int8range` (`i64`), `numrange`…
- `struct` **Point**` { x: f64, y: f64 }` — A `point`
- `struct` **Polygon**` { points: Vec<Point> }` — A `polygon`
- `trait` **RangeOps** — Operators of a range column (`int4range` and the others)
- `trait` **RangePointOps** — The operators of a range column that name its element: `contains_value`, `lower_bound`…
- `trait` **RangeSubtype** — A subtype a user-defined range can be over (`float8`, `text`)
- `trait` **ShapeRelations** — Relations between two shapes of the same type, and moving a shape
- `trait` **TimestampShift** — `timestamp ± interval`
- `struct` **TsQuery** — A `tsquery` (full-text search query), held in PostgreSQL's text form
- `trait` **TsQueryOps** — Operators of a `tsquery` expression that combine queries
- `struct` **Tsvector** — A `tsvector` value (full-text search document), held in PostgreSQL's text form: `'text' 'vector'`…
- `trait` **TsvectorMore** — More functions of a `tsvector` expression
- `trait` **TsvectorOps** — Operators and functions of a `tsvector` expression
- `trait` **VertexOps** — Vertex counts and the path's open/closed state
- `enum` **Weight** — A lexeme weight for [`TsvectorOps::set_weight`]
- `struct` **Xml** — An `xml` value: the document text, as `xml_in` accepts and `xml_out` returns it
- `trait` **XmlOps** — Queries into an `xml` expression
- `trait` **XmlText** — `xml_is_well_formed(self)` of a text expression
- `fn` **advisory_unlock**`(key: X) -> Expr<X::Scope, bool, NotNull>` — `pg_advisory_unlock(key)`: release a session-level advisory lock taken on this session; `false`…
- `fn` **columns_for_distinct**`(columns: &str, orders: &[&str]) -> String` — The select list of a `SELECT DISTINCT` that is ordered (Rails PostgreSQL…
- `fn` **columns_for_distinct_by**`(columns: &str, orders: impl Trait) -> Result<String>` — [`columns_for_distinct`] with typed order terms (Rails takes Arel nodes as well as text)…
- `fn` **composite_text**`(fields: &[Option<String>]) -> String` — The composite literal PostgreSQL writes for these fields (`record_out`): a field is quoted when it…
- `fn` **parse_blank_as_none**`(s: &str) -> Result<Option<T>, ParseError>` — `parse` that reads a blank string as no value, the way Rails reads `""` for a column
- `fn` **phraseto_tsquery**`(config: &str, text: &str) -> Expr<(), TsQuery, NotNull>` — `phraseto_tsquery(config, text)`: the words of `text` as one phrase (`<->`)
- `fn` **plainto_tsquery**`(config: &str, text: &str) -> Expr<(), TsQuery, NotNull>` — `plainto_tsquery(config, text)`: every word of `text`, `ANDed`; no operators
- `fn` **read_node**`(node: Node, logical: LogicalType) -> Node` — The select node for a column or expression of `logical`: a multirange is wrapped so it reads as an…
- `fn` **returning_name**`(name: &str, logical: LogicalType) -> &str` — The name a `RETURNING` list uses for a column: marked when it is a multirange
- `fn` **to_tsquery**`(config: &str, text: &str) -> Expr<(), TsQuery, NotNull>` — `to_tsquery(config, text)`: `text` is tsquery syntax (`rust & (db | database)`)
- `fn` **to_tsvector**`(config: &str, doc: X) -> Expr<X::Scope, Tsvector, X::Null>` — `to_tsvector(config, doc)`: the document as a `tsvector` under a text search configuration…
- `fn` **try_advisory_lock**`(key: X) -> Expr<X::Scope, bool, NotNull>` — `pg_try_advisory_lock(key)`: take the session-level advisory lock `key` without waiting; the value…
- `fn` **ts_headline**`(config: &str, doc: X, query: Q, options: &str) -> Expr<(X::Scope, Q::Scope), String, X::Null>` — `ts_headline(config, doc, query, options)`: the document with the matches marked
- `fn` **websearch_to_tsquery**`(config: &str, text: &str) -> Expr<(), TsQuery, NotNull>` — `websearch_to_tsquery(config, text)`: search-box syntax: words `ANDed`, `"a phrase"`, `or`, and…

### `AreaOps`

- `fn` **area**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — The area

### `BitOps`

- `fn` **bit_and**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self & other`
- `fn` **bit_count**`(self: Self) -> Expr<Self::Scope, i64, Self::Null>` — `bit_count(self)`: the number of set bits (PostgreSQL 14 and later)
- `fn` **bit_length**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — `bit_length(self)`: the number of bits
- `fn` **bit_not**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `~ self`: every bit flipped
- `fn` **bit_or**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self | other`
- `fn` **bit_xor**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self # other`: exclusive or
- `fn` **concat_bits**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self || other`: concatenated
- `fn` **get_bit**`(self: Self, n: V) -> Expr<V::Out, i32, Self::Null>` — `get_bit(self, n)`: bit `n` (counted from the left, from 0) as 0 or 1
- `fn` **set_bit**`(self: Self, n: N, value: B) -> Expr<Self::Scope, Self::Type, Self::Null>` — `set_bit(self, n, value)`: a copy with bit `n` set to 0 or 1
- `fn` **shift_left**`(self: Self, n: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self << n`: shifted left, the length kept
- `fn` **shift_right**`(self: Self, n: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self >> n`: shifted right, the length kept

### `BitString`

- `fn` **bits**`(self: &Self) -> &[bool]` — The bits, most significant first
- `fn` **from_bits**`(bits: impl Trait) -> Self` — From the bits, most significant first
- `fn` **is_empty**`(self: &Self) -> bool` — Whether there are no bits
- `fn` **len**`(self: &Self) -> usize` — The number of bits
- `fn` **parse**`(text: &str) -> Option<Self>` — Parse `"0101"`; `None` when a character is not `0` or `1`

### `Box2D`

- `fn` **from_corners**`(p: Point, q: Point) -> Self` — The box with two opposite corners, kept as PostgreSQL keeps it: upper right, lower left

### `BoxOps`

- `fn` **height**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — `height(self)`
- `fn` **width**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — `width(self)`

### `CenterOps`

- `fn` **center**`(self: Self) -> Expr<Self::Scope, Point, Self::Null>` — `@@ self`: the centre point (`center(self)`)

### `Cidr`

- `fn` **masked**`(addr: IpAddr, prefix: u8) -> Self` — The network of `addr` under `prefix`: host bits are cleared (`192.168.1.7/24` is `192.168.1.0/24`)…

### `CircleOps`

- `fn` **diameter**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — `diameter(self)`
- `fn` **radius**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — `radius(self)`

### `Citext`

- `fn` **as_str**`(self: &Self) -> &str` — The text, in the case it was written
- `fn` **eq_ignore_case**`(self: &Self, other: &Self) -> bool` — Whether two values are equal the way PostgreSQL compares `citext` (ignoring case)
- `fn` **new**`(text: impl Trait) -> Self` — A value from text

### `CompositeType`

- `fn` **dump**`(value: &Self::Value) -> String` — The composite literal for a value, as the database parses it: `(Paris,"Rue Basse")`
- `fn` **load**`(fields: &[Option<String>]) -> Result<Self::Value, String>` — The value for the fields of a row of this type, text fields as UTF-8 text

### `GeometricOps`

- `fn` **contained_by**`(self: Self, other: V) -> Cond<V::Out>` — `self <@ other`: the whole of this shape lies in `other`
- `fn` **contains**`(self: Self, other: V) -> Cond<V::Out>` — `self @> other`: this shape holds the whole of `other`
- `fn` **contains_point**`(self: Self, point: V) -> Cond<V::Out>` — `self @> point`: the point lies in this shape
- `fn` **distance**`(self: Self, other: V) -> Expr<V::Out, f64, Self::Null>` — `self <-> other`: the distance between the two
- `fn` **lies_in**`(self: Self, shape: V) -> Cond<V::Out>` — `self <@ shape`: this point lies in a `box`, circle or polygon (the mirror of `contains_point`); a…
- `fn` **overlaps**`(self: Self, other: V) -> Cond<V::Out>` — `self && other`: the two shapes overlap

### `Hstore`

- `fn` **contains_key**`(self: &Self, key: &str) -> bool` — Whether the key is present (its value may be `NULL`)
- `fn` **from_text**`(text: &str) -> Result<Self>` — Rails `OID::Hstore#deserialize`: read the text form of an hstore (`"1"=>"2", "k"=>NULL`): keys and…
- `fn` **get**`(self: &Self, key: &str) -> Option<&str>` — The value of a key; `None` when the key is absent or its value is `NULL`
- `fn` **is_empty**`(self: &Self) -> bool` — Whether there are no keys
- `fn` **len**`(self: &Self) -> usize` — The number of keys
- `fn` **merge**`(self: Self, other: Self) -> Self` — The keys of `other` added over this store's
- `fn` **new**`() -> Self` — An empty store
- `fn` **to_text**`(self: &Self) -> String` — The text form the database reads (`"hi"=>"hi"`), as Rails' hstore type serialises a hash
- `fn` **with**`(self: Self, key: &str, value: &str) -> Self` — Set a key to a value
- `fn` **with_null**`(self: Self, key: &str) -> Self` — Set a key to `NULL`
- `fn` **without**`(self: Self, key: &str) -> Self` — The store without a key

### `HstoreArray`

- `fn` **of**`(stores: impl Trait) -> Self` — An array of non-null stores

### `HstoreEdit`

- `fn` **has_all_keys**`(self: Self, keys: &[&str]) -> Cond<Self::Scope>` — `self ?& keys`: every key is present (an empty list is true)
- `fn` **has_any_key**`(self: Self, keys: &[&str]) -> Cond<Self::Scope>` — `self ?| keys`: at least one key is present (an empty list is false)
- `fn` **merge**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self || other`: the keys of `other` win
- `fn` **without_key**`(self: Self, key: &str) -> Expr<Self::Scope, Self::Type, Self::Null>` — `self - key`: the store without a key

### `HstoreOps`

- `fn` **contained_by**`(self: Self, other: V) -> Cond<V::Out>` — `self <@ other`: every key and value of this store is in `other`
- `fn` **contains**`(self: Self, other: V) -> Cond<V::Out>` — `self @> other`: every key and value of `other` is in this store
- `fn` **has_key**`(self: Self, key: &str) -> Cond<Self::Scope>` — `self ? key`: the key is present
- `fn` **value**`(self: Self, key: &str) -> Expr<Self::Scope, String, Nullable>` — `self -> key`: the value of a key, NULL when the key is absent or its value is NULL

### `Inet`

- `fn` **host**`(addr: IpAddr) -> Self` — A host address (`/32` or `/128`)

### `Infinitable`

- `variant` **Finite** — An ordinary value
- `variant` **Infinity** — `infinity`, after every date
- `variant` **NegInfinity** — `-infinity`, before every date

### `Infinitable<T>`

- `fn` **finite**`(self: &Self) -> Option<&T>` — The finite value, when there is one
- `fn` **is_infinite**`(self: &Self) -> bool` — Whether this is `infinity` or `-infinity`
- `fn` **map**`(self: Self, finite: impl Trait) -> Infinitable<U>` — The infinities as they are, a finite value changed by `finite`

### `IntervalArray`

- `fn` **of**`(items: impl Trait) -> Self` — An array of non-null intervals

### `IntervalOps`

- `fn` **divided_by**`(self: Self, divisor: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self / divisor`
- `fn` **epoch_seconds**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — `EXTRACT(EPOCH FROM self)`: the length in seconds (a month counts as 30 days)
- `fn` **justify**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `justify_interval(self)`: both of the above, with signs aligned
- `fn` **justify_days**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `justify_days(self)`: 30 days become a month
- `fn` **justify_hours**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `justify_hours(self)`: 24 hours become a day
- `fn` **minus**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self - other`
- `fn` **negate**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `- self`
- `fn` **plus**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self + other`
- `fn` **times**`(self: Self, factor: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self * factor`: each part scaled

### `IntervalText`

- `fn` **new**`(text: impl Trait) -> Self` — A text value

### `LengthOps`

- `fn` **shape_length**`(self: Self) -> Expr<Self::Scope, f64, Self::Null>` — The length (a path's, closed or open, a segment's)

### `Line`

- `fn` **through**`(p: Point, q: Point) -> Result<Self, ParseError>` — The line through two points, as PostgreSQL builds it (`[(0,0),(1,1)]` is `{1,-1,0}`)

### `LineRelations`

- `fn` **parallel**`(self: Self, other: V) -> Cond<V::Out>` — `self ?|| other`: parallel
- `fn` **perpendicular**`(self: Self, other: V) -> Cond<V::Out>` — `self ?-| other`: perpendicular

### `Ltree`

- `fn` **as_str**`(self: &Self) -> &str` — The path as text
- `fn` **labels**`(self: &Self) -> impl Trait` — The labels of the path, root first
- `fn` **parse**`(text: &str) -> Option<Self>` — The label path `text`; `None` when a label is empty or has a character `ltree` rejects

### `LtreeOps`

- `fn` **ancestor_of**`(self: Self, other: V) -> Cond<V::Out>` — `self @> other`: this path is an ancestor of `other` (or equal to it)
- `fn` **descendant_of**`(self: Self, other: V) -> Cond<V::Out>` — `self <@ other`: this path is a descendant of `other` (or equal to it)

### `MacOps`

- `fn` **bit_and**`(self: Self, mask: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self & mask`
- `fn` **bit_not**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `~ self`: every bit flipped
- `fn` **bit_or**`(self: Self, mask: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self | mask`
- `fn` **trunc**`(self: Self) -> Expr<Self::Scope, Self::Type, Self::Null>` — `trunc(self)`: the last three bytes set to zero (the manufacturer prefix)

### `Money`

- `fn` **cast**`(input: &str) -> Self` — Rails' `OID::Money#cast` over a string: `$`, `,` or `.` thousands separators, either decimal mark…

### `MoneyOps`

- `fn` **cash_words**`(self: Self) -> Expr<Self::Scope, String, Self::Null>` — `cash_words(self)`: the amount spelled out, `One hundred dollars and five cents`
- `fn` **divided_by**`(self: Self, divisor: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self / divisor`, rounded to whole cents
- `fn` **minus**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self - other`
- `fn` **plus**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self + other`
- `fn` **ratio**`(self: Self, other: V) -> Expr<V::Out, f64, Self::Null>` — `self / other`: how many times `other` fits, as a double
- `fn` **times**`(self: Self, factor: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self * factor`, rounded to whole cents

### `MultirangeOps`

- `fn` **adjacent_to**`(self: Self, other: V) -> Cond<V::Out>` — `self -|- other`: the two touch without overlapping
- `fn` **contained_by**`(self: Self, other: V) -> Cond<V::Out>` — `self <@ other`: the whole of this multirange lies in `other`
- `fn` **contains**`(self: Self, other: V) -> Cond<V::Out>` — `self @> other`: this multirange holds the whole of `other`
- `fn` **contains_range**`(self: Self, range: V) -> Cond<V::Out>` — `self @> range`: one range lies inside the multirange
- `fn` **contains_value**`(self: Self, value: V) -> Cond<V::Out>` — `self @> value`: the value lies in one of the ranges
- `fn` **difference**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self - other`: this multirange without the points `other` covers
- `fn` **intersection**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self * other`: the points both share
- `fn` **is_empty**`(self: Self) -> Cond<Self::Scope>` — `isempty(self)`: the multirange holds no point
- `fn` **lower_bound**`(self: Self) -> Expr<Self::Scope, Self::Type::Item, Nullable>` — `lower(self)`: the lowest bound, NULL when unbounded or empty
- `fn` **merged**`(self: Self) -> Expr<Self::Scope, Self::Type::Member, Self::Null>` — `range_merge(self)`: the smallest single range holding every member
- `fn` **overlaps**`(self: Self, other: V) -> Cond<V::Out>` — `self && other`: the two share a point
- `fn` **overlaps_range**`(self: Self, range: V) -> Cond<V::Out>` — `self && range`: the multirange shares a point with one range
- `fn` **range_count**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — How many member ranges there are: `cardinality` of the unnested array (PostgreSQL has no…
- `fn` **strictly_left_of**`(self: Self, other: V) -> Cond<V::Out>` — `self << other`: this multirange ends before `other` starts
- `fn` **strictly_right_of**`(self: Self, other: V) -> Cond<V::Out>` — `self >> other`: this multirange starts after `other` ends
- `fn` **union**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self + other`: every point of either
- `fn` **upper_bound**`(self: Self) -> Expr<Self::Scope, Self::Type::Item, Nullable>` — `upper(self)`: the highest bound, NULL when unbounded or empty

### `NetFuncs`

- `fn` **abbrev**`(self: Self) -> Expr<Self::Scope, String, Self::Null>` — `abbrev(self)`: the short text form
- `fn` **bit_and**`(self: Self, mask: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self & mask`: bitwise AND of two addresses
- `fn` **bit_or**`(self: Self, mask: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self | mask`: bitwise OR of two addresses
- `fn` **broadcast**`(self: Self) -> Expr<Self::Scope, Inet, Self::Null>` — `broadcast(self)`: the broadcast address of the network
- `fn` **diff**`(self: Self, other: V) -> Expr<V::Out, i64, Self::Null>` — `self - other`: how many addresses apart the two are
- `fn` **family**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — `family(self)`: 4 or 6
- `fn` **host_text**`(self: Self) -> Expr<Self::Scope, String, Self::Null>` — `host(self)`: the address as text, without the prefix length
- `fn` **hostmask**`(self: Self) -> Expr<Self::Scope, Inet, Self::Null>` — `hostmask(self)`
- `fn` **masklen**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — `masklen(self)`: the prefix length
- `fn` **minus**`(self: Self, n: V) -> Expr<V::Out, Inet, Self::Null>` — `self - n`: the address `n` steps down
- `fn` **netmask**`(self: Self) -> Expr<Self::Scope, Inet, Self::Null>` — `netmask(self)`
- `fn` **network**`(self: Self) -> Expr<Self::Scope, Cidr, Self::Null>` — `network(self)`: the network this address lies in, as a `cidr`
- `fn` **plus**`(self: Self, n: V) -> Expr<V::Out, Inet, Self::Null>` — `self + n`: the address `n` steps up
- `fn` **set_masklen**`(self: Self, bits: V) -> Expr<V::Out, Self::Type, Self::Null>` — `set_masklen(self, bits)`: the same address under a new prefix length
- `fn` **strictly_holds**`(self: Self, other: V) -> Cond<V::Out>` — `self >> other`: strictly holds the address or network (not equal to it)
- `fn` **strictly_within**`(self: Self, network: V) -> Cond<V::Out>` — `self << network`: strictly inside the network (not equal to it)

### `NetOps`

- `fn` **holds**`(self: Self, other: V) -> Cond<V::Out>` — `self >>= other`: this network holds the address or network (or is it)
- `fn` **overlaps**`(self: Self, other: V) -> Cond<V::Out>` — `self && other`: either holds the other
- `fn` **within**`(self: Self, network: V) -> Cond<V::Out>` — `self <<= network`: this address lies in the network (or is it)

### `PathOps`

- `fn` **is_closed**`(self: Self) -> Cond<Self::Scope>` — Whether the path is closed
- `fn` **is_open**`(self: Self) -> Cond<Self::Scope>` — Whether the path is open

### `PgInterval`

- `fn` **days**`(n: i32) -> Self` — `n` days
- `fn` **from_seconds**`(seconds: f64) -> Option<Self>` — The interval a number of seconds is (Rails `Duration.build`, which an `interval` attribute assigned…
- `fn` **hours**`(n: i64) -> Self` — `n` hours
- `fn` **iso8601**`(self: Self) -> String` — The ISO 8601 duration of this interval (`P1Y2M3DT4H5M6.234567S`); zero is `PT0S`
- `fn` **minutes**`(n: i64) -> Self` — `n` minutes
- `fn` **months**`(n: i32) -> Self` — `n` months
- `fn` **new**`(months: i32, days: i32, micros: i64) -> Self` — An interval of the three parts
- `fn` **parse_iso8601**`(text: &str) -> Option<Self>` — Parse an ISO 8601 duration (`P1Y2M3DT4H5M6.5S`); `None` for anything else (Rails casts a string…
- `fn` **plus**`(self: Self, other: Self) -> Self` — The sum of two intervals, part by part
- `fn` **seconds**`(n: i64) -> Self` — `n` seconds
- `fn` **time**`(self: Self) -> Duration` — The microsecond part as a `chrono::Duration`
- `fn` **years**`(n: i32) -> Self` — `n` years

### `PgMultirange<T>`

- `fn` **is_empty**`(self: &Self) -> bool` — Whether there are no member ranges
- `fn` **new**`(ranges: Vec<PgRange<T>>) -> Self` — A multirange from its member ranges
- `fn` **ranges**`(self: &Self) -> &[PgRange<T>]` — The member ranges

### `PgNumeric`

- `variant` **Finite** — An ordinary `numeric` value, exactly as stored (Rails `BigDecimal`)
- `variant` **Infinity** — PostgreSQL 14+ `Infinity` (Rails `BigDecimal("Infinity")`)
- `variant` **NaN** — The special `NaN` value (Rails `BigDecimal("NaN")`); it equals itself, as in PostgreSQL
- `variant` **NegInfinity** — PostgreSQL 14+ `-Infinity` (Rails `BigDecimal("-Infinity")`)
- `fn` **finite**`(self: &Self) -> Option<Decimal>` — The finite value, `None` for `NaN` and the infinities
- `fn` **is_nan**`(self: &Self) -> bool` — Rails `nan?`

### `PgRange`

- `variant` **Bounded** — A range with a bound at each end
- `variant` **Empty** — The empty range

### `PgRange<T>`

- `fn` **empty**`() -> Self` — The empty range
- `fn` **is_empty**`(self: &Self) -> bool` — Whether this is the empty range
- `fn` **lower**`(self: &Self) -> Option<&Bound<T>>` — The lower bound, when the range is not empty
- `fn` **new**`(lower: Bound<T>, upper: Bound<T>) -> Self` — A range from its two bounds
- `fn` **upper**`(self: &Self) -> Option<&Bound<T>>` — The upper bound, when the range is not empty

### `Point`

- `fn` **cast**`(value: &Value) -> Result<Option<Self>, ParseError>` — Rails' `OID::Point#cast` over a value of any shape: a string (`"(1, 2)"`, blank is `None`), an…
- `fn` **new**`(x: f64, y: f64) -> Self` — A point

### `RangeOps`

- `fn` **adjacent_to**`(self: Self, other: V) -> Cond<V::Out>` — `self -|- other`: the ranges touch without overlapping
- `fn` **contained_by**`(self: Self, other: V) -> Cond<V::Out>` — `self <@ other`: the whole of this range lies in `other`
- `fn` **contains**`(self: Self, other: V) -> Cond<V::Out>` — `self @> other`: this range holds the whole of `other`
- `fn` **difference**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self - other`: this range without the part `other` covers
- `fn` **intersection**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self * other`: the part both ranges share
- `fn` **is_empty**`(self: Self) -> Cond<Self::Scope>` — `isempty(self)`: the range holds no point
- `fn` **merge**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `range_merge(self, other)`: the smallest range holding both
- `fn` **overlaps**`(self: Self, other: V) -> Cond<V::Out>` — `self && other`: the two ranges share a point
- `fn` **strictly_left_of**`(self: Self, other: V) -> Cond<V::Out>` — `self << other`: this range ends before `other` starts
- `fn` **strictly_right_of**`(self: Self, other: V) -> Cond<V::Out>` — `self >> other`: this range starts after `other` ends
- `fn` **union**`(self: Self, other: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self + other`: the union of two ranges that touch or overlap

### `RangePointOps`

- `fn` **contains_value**`(self: Self, value: V) -> Cond<V::Out>` — `self @> value`: the value lies in the range
- `fn` **lower_bound**`(self: Self) -> Expr<Self::Scope, Self::Type::Item, Nullable>` — `lower(self)`: the lower bound, NULL when unbounded or empty
- `fn` **upper_bound**`(self: Self) -> Expr<Self::Scope, Self::Type::Item, Nullable>` — `upper(self)`: the upper bound, NULL when unbounded or empty

### `RangeSubtype`

- `fn` **bound_text**`(self: &Self) -> String` — The bound as PostgreSQL text
- `fn` **infinity**`(self: &Self) -> Option<bool>` — `Some(true)` for positive infinity, `Some(false)` for negative infinity
- `fn` **parse_text**`(_text: &str) -> Option<Self>` — A bound from its text (range `FromStr`); `None` when the text is not a value
- `fn` **read_bound**`(bytes: &[u8], index: usize) -> Result<Self>` — A bound from its binary form

### `ShapeRelations`

- `fn` **intersects**`(self: Self, other: V) -> Cond<V::Out>` — `self ?# other`: the shapes intersect
- `fn` **same_as**`(self: Self, other: V) -> Cond<V::Out>` — `self ~= other`: the same shape
- `fn` **strictly_left_of**`(self: Self, other: V) -> Cond<V::Out>` — `self << other`: strictly left of
- `fn` **strictly_right_of**`(self: Self, other: V) -> Cond<V::Out>` — `self >> other`: strictly right of
- `fn` **translated_by**`(self: Self, offset: V) -> Expr<V::Out, Self::Type, Self::Null>` — `self + offset`: moved by a point

### `TimestampShift`

- `fn` **shifted_back_by**`(self: Self, by: V) -> Expr<V::Out, Timestamp, Self::Null>` — `self - interval`
- `fn` **shifted_by**`(self: Self, by: V) -> Expr<V::Out, Timestamp, Self::Null>` — `self + interval`

### `TsQuery`

- `fn` **as_str**`(self: &Self) -> &str` — The text form
- `fn` **new**`(text: impl Trait) -> Self` — A query from its text form

### `TsQueryOps`

- `fn` **and**`(self: Self, other: V) -> Expr<(Self::Scope, V::Scope), TsQuery, Self::Null>` — `self && other`: both queries must match
- `fn` **contains**`(self: Self, other: V) -> Cond<(Self::Scope, V::Scope)>` — `self @> other`: every document `other` matches, this query matches too
- `fn` **negate**`(self: Self) -> Expr<Self::Scope, TsQuery, Self::Null>` — `!! self`: the query must not match
- `fn` **or**`(self: Self, other: V) -> Expr<(Self::Scope, V::Scope), TsQuery, Self::Null>` — `self || other`: either query may match

### `Tsvector`

- `fn` **as_str**`(self: &Self) -> &str` — The text form
- `fn` **new**`(text: impl Trait) -> Self` — A value from tsvector text, such as `'a' 'b':2`

### `TsvectorMore`

- `fn` **lexeme_count**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — `length(self)`: the number of lexemes
- `fn` **strip**`(self: Self) -> Expr<Self::Scope, Tsvector, Self::Null>` — `strip(self)`: the lexemes without positions or weights

### `TsvectorOps`

- `fn` **concat_vector**`(self: Self, other: V) -> Expr<(Self::Scope, V::Scope), Tsvector, Self::Null>` — `self || other`: the two vectors joined (positions of `other` shift past `self`)
- `fn` **matches**`(self: Self, query: Q) -> Cond<(Self::Scope, Q::Scope)>` — `self @@ query`: the document matches the query
- `fn` **rank**`(self: Self, query: Q) -> Expr<(Self::Scope, Q::Scope), f64, Self::Null>` — `ts_rank(self, query)` as a double: how well the document matches, by term frequency
- `fn` **rank_cd**`(self: Self, query: Q) -> Expr<(Self::Scope, Q::Scope), f64, Self::Null>` — `ts_rank_cd(self, query)` as a double: the cover-density rank, which also weighs how close the…
- `fn` **set_weight**`(self: Self, weight: Weight) -> Expr<Self::Scope, Tsvector, Self::Null>` — `setweight(self, 'A')`: every lexeme labelled with the weight

### `VertexOps`

- `fn` **npoints**`(self: Self) -> Expr<Self::Scope, i32, Self::Null>` — `npoints(self)`: the number of vertices

### `Weight`

- `variant` **A** — The heaviest
- `variant` **B** — `B`
- `variant` **C** — `C`
- `variant` **D** — The lightest, and the default of an unweighted vector

### `Xml`

- `fn` **as_str**`(self: &Self) -> &str` — The document text
- `fn` **new**`(text: impl Trait) -> Self` — A value from text

### `XmlOps`

- `fn` **xpath**`(self: Self, path: &str) -> Expr<Self::Scope, Vec<Xml>, Self::Null>` — `xpath(path, self)`: the selected nodes, one `xml` value each
- `fn` **xpath_exists**`(self: Self, path: &str) -> Cond<Self::Scope>` — `xpath_exists(path, self)`: the `XPath` expression selects at least one node

### `XmlText`

- `fn` **is_well_formed_xml**`(self: Self) -> Cond<Self::Scope>` — Whether the text parses as an XML document or fragment
## `present`

- `trait` **Attribute** — A value an attribute predicate can be asked about: every column type and `Option` of one
- `trait` **Attributes** — `row.present(Topic::title)` and `row.predicate(Topic::title)` on any record

### `Attribute`

- `fn` **predicate**`(self: &Self) -> bool` — Rails `attr?`: `false` for NULL, `false`, zero and a blank string, `true` otherwise
- `fn` **present**`(self: &Self) -> bool` — Rails `attribute_present?`: the value is not NULL and not empty (`false` and `0` are present)

### `Attributes`

- `fn` **predicate**`(self: &Self, column: C) -> bool` — Rails `title?`
- `fn` **present**`(self: &Self, column: C) -> bool` — Rails `attribute_present?(:title)`
## `query`

- `trait` **Extension** — A named query extension (Rails `extending(Mod)`): a marker the application declares next to the…
- `trait` **ExtensionSet** — What [`Query::extending`] takes: one [`Extension`], a tuple of them, or `()`
- `struct` **Grouped** — A grouped query waiting for its projection
- `struct` **InBatches** — A walk over a query in cursor order, `of` rows at a time
- `struct` **LoadedBatches** — A walk over rows already in memory (Rails `loaded_relation.in_batches`): no executor is taken, so…
- `trait` **MergedInto** — What [`Query::merge`] takes: a [`Query`] or a [`ReadonlyQuery`] over the same model
- `trait` **MergedIntoGroup** — What [`Grouped::merge`] takes: a [`Query`] over the same model, or a [`Grouped`] with the same type…
- `enum` **OrNew** — What `first_or_initialize` / `find_or_initialize_by` return: the row found, or an unsaved row to…
- `struct` **Page**` { items: Vec<T>, page: u64, page_size: u64, total_items: u64, total_pages: u64 }` — One page of rows
- `struct` **Query** — A query for `M` rows over scope `S` with the relations `L` loaded
- `struct` **QueryValues**` { joins: Vec<&str>, left_outer_joins: Vec<&str>, references: Vec<String>, extending: Vec<&str>, annotate: Vec<&str>, optimizer_hints: Vec<&str>, unscope: Vec<Clause>, limit: Option<u64>, offset: Option<u64>, readonly: Option<bool>, distinct: Option<bool>, lock: Option<bool>, reordering: Option<bool>, skip_query_cache: Option<bool>, strict_loading: Option<bool>, reverse_order: Option<bool>, with: Vec<&str>, none: bool }` — A snapshot of what a [`Query`] holds (Rails `relation.values`): changing it does not touch the query
- `struct` **RowStream** — The rows of [`Query::stream`], one at a time
- `struct` **ScopeForCreate** — The column values a new row of a query starts with (Rails `scope_for_create`): the query's equality…
- `struct` **Select** — A query returning typed rows that are not whole records
- `trait` **Writes** — An executor that may run a write of `M`: the pool (which opens a transaction when `M`'s write needs…
- `fn` **explain_collected**`(registry: &ExplainRegistry) -> Run<impl Trait>` — The database's plan for every statement `registry` collected (Rails `relation.explain.count`…
- `fn` **explain_collected_with**`(registry: &ExplainRegistry, options: &ExplainOptions) -> Run<impl Trait>` — [`explain_collected`] with options (`relation.includes(:posts).explain(:analyze)`): every collected…

### `ExtensionSet`

- `fn` **names**`(out: &mut Vec<&str>)` — Append the names not already in `out`

### `Grouped<S, M, K>`


#### `impl`

- **average**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **count**`(self: Self) -> Run<impl Trait, AnyExec>`
- **exists**`(self: Self) -> Run<impl Trait, AnyExec>`
- **group_values**`(self: &Self) -> Vec<String>`
- **having**`(self: Self, condition: C) -> Self`
- **is_empty**`(self: Self) -> Run<impl Trait, AnyExec>`
- **limit**`(self: Self, n: u64) -> Self`
- **maximum**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **merge**`(self: Self, other: O) -> Self`
- **minimum**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **offset**`(self: Self, n: u64) -> Self`
- **order**`(self: Self, order: O) -> Self`
- **records**`(self: Self) -> Query<M, S>`
- **regroup**`(self: Self, keys: G) -> Grouped<S, M, G::Output>`
- **select**`(self: Self, projection: P) -> Select<S, P::Output>`
- **select_as**`(self: Self) -> Select<S, T>`
- **size**`(self: Self) -> Run<impl Trait, AnyExec>`
- **sum**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **to_sql_with_binds**`(self: &Self, dialect: Dialect) -> Result<(String, Vec<Value>)>`
- **unscope**`(self: Self, what: U) -> Self`
- **unscope_group**`(self: Self) -> Query<M, S>`

#### `impl where M: SoftDelete + Writable`

- **force_delete_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`

#### `impl where M: Writable`

- **change**`(self: Self) -> M::Changes`
- **delete_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`

### `Grouped<S, S, K>`

- `fn` **or**`(self: Self, other: Self) -> Self` — `self` or `other`: Rails `or` over grouped relations (`groups.having(a).or(groups.having(b))`)

### `InBatches<M, S, L, C>`


#### `impl where M: Keyed + Writable, L: Send + Sync, C: Cursor<M> + Send + Sync`

- **delete_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **destroy_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **touch_all**`(self: Self, time: Option<Timestamp>) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **update_all**`(self: Self, set: F) -> Run<impl Trait, PrimaryOnly<M::Write>>`

#### `impl where M: Keyed, L: Send + Sync, C: Cursor<M> + Send + Sync`

- **all**`(self: Self) -> Run<impl Trait, AnyExec>`
- **batch_count**`(self: Self) -> Run<impl Trait, AnyExec>`
- **batch_size**`(self: &Self) -> u64`
- **cursor**`(self: Self, _columns: C2) -> InBatches<M, S, L, C2>`
- **each**`(self: Self, each: impl Trait) -> Run<impl Trait, AnyExec>`
- **each_record**`(self: Self, each: impl Trait) -> Run<impl Trait, AnyExec>`
- **error_on_ignore**`(self: Self, error: bool) -> Self`
- **finish**`(self: Self, key: impl Trait) -> Self`
- **finish_at**`(self: &Self) -> Option<&C::Key>`
- **first**`(self: Self) -> Run<impl Trait, AnyExec>`
- **first_n**`(self: Self, n: u64) -> Run<impl Trait, AnyExec>`
- **load**`(self: Self, load: bool) -> Self`
- **order**`(self: Self, order: BatchOrder) -> Self`
- **orders**`(self: Self, orders: impl Trait) -> Self`
- **record_count**`(self: Self) -> Run<impl Trait, AnyExec>`
- **relation**`(self: &Self) -> Query<M, S, L>`
- **start**`(self: Self, key: impl Trait) -> Self`
- **start_at**`(self: &Self) -> Option<&C::Key>`
- **use_ranges**`(self: Self, ranges: bool) -> Self`

### `LoadedBatches<M>`

- `fn` **all**`(self: Self) -> Vec<Vec<M>>` — The batches, each a slice of at most `of` rows
- `fn` **finish**`(self: Self, key: impl Trait) -> Self` — End at this key, inclusive (`finish:`), in walk order
- `fn` **order**`(self: Self, order: BatchOrder) -> Self` — Walk every key column in this direction (`order:`)
- `fn` **orders**`(self: Self, orders: impl Trait) -> Self` — One direction per key column (`order: [:desc, :asc]`)
- `fn` **start**`(self: Self, key: impl Trait) -> Self` — Start at this key, inclusive (`start:`), in walk order

### `OrNew`

- `variant` **Found** — A row matched
- `variant` **New** — Nothing matched; the row starts as the query would create it

### `OrNew<M>`

- `fn` **get**`(self: &Self, column: C) -> Option<C::Type>` — The value the row holds for the column; `None` when it holds NULL or the unsaved row sets none
- `fn` **new_record**`(self: &Self) -> bool` — Whether nothing matched (Rails `new_record?`)
- `fn` **persisted**`(self: &Self) -> bool` — Whether a row matched (Rails `persisted?`): the opposite of `new_record`
- `fn` **validate**`(self: &Self) -> Result<(), ValidationErrors>` — Rails `valid?`: a found row passes without being checked (it was written, and its rules are not run…

### `Page<T>`

- `fn` **map**`(self: Self, f: impl Trait) -> Page<U>` — The same page with each item converted (the DTO of a model page)
- `fn` **try_map**`(self: Self, f: impl Trait) -> Result<Page<U>, E>` — `map` with a conversion that can fail; the first error is returned

### `Query<M, M, ()>`

- `fn` **ancestors_of**`(key: K, parent: P, root: V) -> Self` — The row with key `root` and every row above it (`self_and_ancestors`): as `descendants_of`, walking…
- `fn` **cte**`(select: Select<S, R>) -> Self` — A query over a common table expression…
- `fn` **cte_materialized**`(select: Select<S, R>) -> Self` — `cte` with `AS MATERIALIZED (..)`: the planner computes the common table once
- `fn` **cte_not_materialized**`(select: Select<S, R>) -> Self` — `cte` with `AS NOT MATERIALIZED (..)`: the planner may inline the common table
- `fn` **derived**`(select: Select<S, R>) -> Self` — Read the rows of a select as a derived table with columns of its own (Rails…
- `fn` **descendants_of**`(key: K, parent: P, root: V) -> Self` — The row with key `root` and every row below it (Rails `acts_as_tree` / `closure_tree`…
- `fn` **inspect**`(self: Self) -> Run<impl Trait, AnyExec>` — Rails' `Relation#inspect`: `#<ActiveRecord::Relation [#<Post id: 1, ..>, ..]>`
- `fn` **new**`() -> Self` — A query over every row of `M`, with the model's default scope
- `fn` **pretty_print**`(self: Self) -> Run<impl Trait, AnyExec>` — Ruby's `PP.pp` of the relation (Rails' `Relation#pretty_print`): at most eleven rows, annotated…
- `fn` **recursive_cte**`(base: Select<S, M::Row>, step: F) -> Self` — `WITH RECURSIVE`: the rows of `base`, then `UNION ALL` the rows `step` selects from the table so…
- `fn` **recursive_cte_distinct**`(base: Select<S, M::Row>, step: F) -> Self` — `WITH RECURSIVE … UNION …`: as `recursive_cte`, but a row the table already holds is not added…
- `fn` **stream**`(self: Self) -> Run<impl Trait, AnyExec>` — The matching records one at a time, read from a database cursor as they are asked for (Rails…
- `fn` **widen**`(self: Self) -> Query<N, N, ()>` — This query read as another model over the same table, conditions, order and limits kept (Rails…

### `Query<M, S, ()>`


#### `impl where M: Keyed`

- **authenticate_by**`(self: Self, conditions: C, passwords: Passwords<M>) -> Run<impl Trait, AnyExec>`

#### `impl where M: Keyed, M::Key: Serialize + DeserializeOwned`

- **find_by_token_for**`(self: Self, token: &str) -> Run<impl Trait, AnyExec>`
- **find_by_token_for_or_fail**`(self: Self, token: &str) -> Run<impl Trait, AnyExec>`

#### `impl where M: Writable`

- **build**`(self: &Self, new: N) -> Built<M>`
- **build_many**`(self: &Self, rows: I) -> Vec<Built<M>>`
- **create**`(self: Self, new: N) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **create_all**`(self: Self, rows: I) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **create_with**`(self: Self, defaults: N) -> Self`
- **create_with_nested**`(self: Self, relation: R, params: N) -> ScopedGraph<M, S, (Nested<R>, ())>`
- **insert_all**`(self: Self, rows: I) -> InsertMany<M>`
- **scope_for_create**`(self: &Self) -> ScopeForCreate<M>`
- **upsert_all**`(self: Self, rows: I) -> Upsert<M, Bulk>`
- **where_values_hash**`(self: &Self) -> ScopeForCreate<M>`
- **where_values_in**`(self: &Self) -> Vec<(&str, Vec<Bind>)>`
- **without_create_with**`(self: Self) -> Self`

#### `impl where M: Writable + Keyed`

- **create_or_find_by**`(self: Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **find_or_create_by**`(self: Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **find_or_initialize_by**`(self: Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **first_or_create_many**`(self: Self, rows: I) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **first_or_create_with**`(self: Self, build: F) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **first_or_initialize**`(self: Self, new: N) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **first_or_initialize_with**`(self: Self, new: impl Trait) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **try_update**`(self: Self, change: F) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **update**`(self: Self, change: F) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **update_ids**`(self: Self, keys: K, change: F) -> Run<impl Trait, PrimaryOnly<M::Write>>`

### `Query<M, S, L>`


#### `impl`

- **extending**`(self: Self) -> Self`
- **extensions**`(self: &Self) -> &[&str]`
- **is_extended_by**`(self: &Self) -> bool`
- **scoping**`(self: Self) -> Scoped<M, S, L>`
- **scoping_all_queries**`(self: Self) -> Scoped<M, S, L>`

#### `impl where M: Keyed`

- **contains**`(self: Self, key: impl Trait) -> Run<impl Trait, AnyExec>`
- **excluding**`(self: Self, records: impl Trait) -> Self`
- **excluding_query**`(self: Self, other: Query<M, S2, L2>) -> Self`
- **filter_keys**`(self: Self, keys: impl Trait) -> Self`
- **find**`(self: Self, key: impl Trait) -> Run<impl Trait, AnyExec>`
- **find_each**`(self: Self, each: impl Trait) -> Run<impl Trait, AnyExec>`
- **find_in_batches**`(self: Self, each: impl Trait) -> Run<impl Trait, AnyExec>`
- **find_many**`(self: Self, wanted: I) -> Run<impl Trait, AnyExec>`
- **first_or_fail**`(self: Self) -> Run<impl Trait, AnyExec>`
- **ids**`(self: Self) -> Run<impl Trait, AnyExec>`
- **ids_async**`(self: Self) -> Run<impl Trait>`
- **in_batches**`(self: Self) -> InBatches<M, S, L>`
- **last_or_fail**`(self: Self) -> Run<impl Trait, AnyExec>`
- **take_or_fail**`(self: Self) -> Run<impl Trait, AnyExec>`

#### `impl where M: Keyed, M::Key: Serialize + DeserializeOwned`

- **find_signed**`(self: Self, token: &str) -> Run<impl Trait, AnyExec>`
- **find_signed_or_fail**`(self: Self, token: &str) -> Run<impl Trait, AnyExec>`
- **find_signed_or_fail_with**`(self: Self, token: &str, options: Signing) -> Run<impl Trait, AnyExec>`
- **find_signed_with**`(self: Self, token: &str, options: Signing) -> Run<impl Trait, AnyExec>`

#### `impl where M: Model`

- **all**`(self: Self) -> Run<impl Trait, AnyExec>`
- **all_with**`(self: Self, projection: P) -> Run<impl Trait, AnyExec>`
- **and**`(self: Self, other: Query<M, S2, L2>) -> Self`
- **annotate**`(self: Self, note: A) -> Self`
- **average**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **average_async**`(self: Self, expr: X) -> Run<impl Trait>`
- **bare_select**`(self: Self) -> Self`
- **batch_size**`(self: Self, n: u64) -> Self`
- **calculate**`(self: Self, aggregate: Expr<Agg<Sc>, T, N>) -> Run<impl Trait, AnyExec>`
- **calculate_by_relation**`(self: Self, _relation: R, aggregate: P) -> Run<impl Trait, AnyExec>`
- **correlate**`(self: Self) -> Correlated<O, S::Plus>`
- **count**`(self: Self) -> Run<impl Trait, AnyExec>`
- **count_async**`(self: Self) -> Run<impl Trait>`
- **create_with_values**`(self: &Self) -> Vec<(&str, Bind)>`
- **delete_all_dot**`(self: &Self) -> String`
- **distinct**`(self: Self) -> Self`
- **distinct_on**`(self: Self, cols: P) -> Self`
- **eager_load**`(self: Self, spec: E) -> Query<M, E::Inner, E::Out>`
- **eager_load_as**`(self: Self, _relation: R) -> Query<M, S::Plus, (Include<R, ()>, L)>`
- **eager_loading**`(self: &Self) -> bool`
- **exactly_one**`(self: Self) -> Run<impl Trait, AnyExec>`
- **except**`(self: Self, other: Query<N, S2, L2>) -> Query<M, M, L>`
- **exists**`(self: Self) -> Run<impl Trait, AnyExec>`
- **exists_async**`(self: Self) -> Run<impl Trait>`
- **explain**`(self: Self) -> Run<impl Trait, AnyExec>`
- **explain_with**`(self: Self, options: &ExplainOptions) -> Run<impl Trait, AnyExec>`
- **fifth**`(self: Self) -> Run<impl Trait, AnyExec>`
- **filter**`(self: Self, condition: C) -> Self`
- **filter_link**`(self: Self, condition: Cond<K>) -> Self`
- **find_by**`(self: Self, condition: C) -> Run<impl Trait, AnyExec>`
- **find_sole_by**`(self: Self, condition: C) -> Run<impl Trait, AnyExec>`
- **first**`(self: Self) -> Run<impl Trait, AnyExec>`
- **first_in_order**`(self: Self, order: O) -> Run<impl Trait, AnyExec>`
- **first_n**`(self: Self, n: u64) -> Run<impl Trait, AnyExec>`
- **for_key_share**`(self: Self) -> Locked<M, S, L>`
- **for_no_key_update**`(self: Self) -> Locked<M, S, L>`
- **for_share**`(self: Self) -> Locked<M, S, L>`
- **fourth**`(self: Self) -> Run<impl Trait, AnyExec>`
- **from_alias**`(self: Self) -> Self`
- **from_cte**`(self: Self, cte: &Query<N, S2, L2>) -> Self`
- **from_query**`(self: Self, inner: Query<M, S2, L2>) -> Self`
- **from_raw**`(self: Self, source: &str) -> Self`
- **from_table**`(self: Self, name: &str) -> Self`
- **from_text**`(self: Self, source: impl Trait) -> Self`
- **full_join_as**`(self: Self, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **group**`(self: Self, keys: G) -> Grouped<S, M, G::Output>`
- **group_by_relation**`(self: Self, _relation: R) -> Run<impl Trait, AnyExec>`
- **group_records**`(self: Self, keys: G) -> Self`
- **has_none**`(self: Self) -> Run<impl Trait, AnyExec>`
- **having**`(self: Self, condition: C) -> Self`
- **in_order_of**`(self: Self, column: X, values: V) -> Self`
- **in_order_of_unfiltered**`(self: Self, column: X, values: V) -> Self`
- **includes**`(self: Self, preload: P) -> Query<M, S, P::Out>`
- **insert_dot**`(self: &Self) -> String`
- **intersect**`(self: Self, other: Query<N, S2, L2>) -> Query<M, M, L>`
- **invert_where**`(self: Self) -> Self`
- **is_empty**`(self: Self) -> Run<impl Trait, AnyExec>`
- **is_empty_scope**`(self: &Self) -> bool`
- **join_alias**`(self: Self, _relation: R) -> Query<M, S::Plus, L>`
- **join_alias_from**`(self: Self, _relation: R) -> Query<M, S::Plus, L>`
- **join_as**`(self: Self, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **join_derived**`(self: Self, select: Select<S2, N::Row>, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **join_lateral**`(self: Self, select: Select<S2, N::Row>, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **join_on**`(self: Self, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **join_unscoped**`(self: Self, _relation: R) -> Query<M, S::Plus, L>`
- **joins**`(self: Self, relation: J) -> Query<M, J::Inner, L>`
- **joins_sql**`(self: Self, text: &str) -> Self`
- **joins_text**`(self: Self, text: &str) -> Result<Self>`
- **keyed**`(self: &Self, rows: impl Trait, dialect: Dialect) -> Result<KeyedRows<M>>`
- **keyset**`(self: Self, keyset: &Keyset<M, C>) -> KeysetQuery<M, S, L, C>`
- **last**`(self: Self) -> Run<impl Trait, AnyExec>`
- **last_in_order**`(self: Self, order: O) -> Run<impl Trait, AnyExec>`
- **last_n**`(self: Self, n: u64) -> Run<impl Trait, AnyExec>`
- **left_join_alias**`(self: Self, _relation: R) -> Query<M, S::Plus, L>`
- **left_join_alias_from**`(self: Self, _relation: R) -> Query<M, S::Plus, L>`
- **left_join_as**`(self: Self, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **left_join_derived**`(self: Self, select: Select<S2, N::Row>, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **left_join_lateral**`(self: Self, select: Select<S2, N::Row>, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **left_join_on**`(self: Self, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **left_join_unscoped**`(self: Self, _relation: R) -> Query<M, S::Plus, L>`
- **left_joins**`(self: Self, relation: J) -> Query<M, J::Outer, L>`
- **left_outer_joins**`(self: Self, relation: J) -> Query<M, J::Outer, L>`
- **limit**`(self: Self, n: u64) -> Self`
- **limit_per**`(self: Self, partition: P, order: O, n: u64) -> Self`
- **limit_value**`(self: &Self) -> Option<u64>`
- **load**`(self: Self) -> Run<impl Trait, AnyExec>`
- **load_async**`(self: Self) -> Run<impl Trait>`
- **load_keyed**`(self: Self) -> Run<impl Trait, AnyExec>`
- **load_now**`(self: Self) -> Run<impl Trait, AnyExec>`
- **lock**`(self: Self) -> Locked<M, S, L>`
- **many**`(self: Self) -> Run<impl Trait, AnyExec>`
- **maximum**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **maximum_async**`(self: Self, expr: X) -> Run<impl Trait>`
- **merge**`(self: Self, other: O) -> O::Out`
- **merge_joined**`(self: Self, other: Query<N, S2, L2>) -> Self`
- **merge_joined_loading**`(self: Self, _relation: R, other: Query<R::Target, S2, L2>) -> Query<M, S, (Include<R, L2>, L)>`
- **merge_none**`(self: Self, other: &Query<N, S2, L2>) -> Self`
- **merge_with**`(self: Self, scope: impl Trait) -> R`
- **minimum**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **minimum_async**`(self: Self, expr: X) -> Run<impl Trait>`
- **narrow_select**`(self: Self, projection: P) -> Self`
- **none**`(self: Self) -> Self`
- **nth**`(self: Self, index: u64) -> Run<impl Trait, AnyExec>`
- **nth_last**`(self: Self, index: u64) -> Run<impl Trait, AnyExec>`
- **offset**`(self: Self, n: u64) -> Self`
- **offset_value**`(self: &Self) -> Option<u64>`
- **only**`(self: Self, keep: [Clause; N]) -> Self`
- **optimizer_hints**`(self: Self, hint: H) -> Self`
- **or**`(self: Self, other: Query<M, S2, L2>) -> Self`
- **order**`(self: Self, order: O) -> Self`
- **order_values**`(self: &Self, dialect: Dialect) -> Result<Vec<String>>`
- **paginate**`(self: Self, page: u64, page_size: u64) -> Run<impl Trait, AnyExec>`
- **pick**`(self: Self, projection: P) -> Run<impl Trait, AnyExec>`
- **pluck**`(self: Self, projection: P) -> Run<impl Trait, AnyExec>`
- **preload**`(self: Self, preload: P) -> Query<M, S, P::Out>`
- **preload_onto**`(self: Self, rows: Vec<M>) -> Run<impl Trait, AnyExec>`
- **readonly**`(self: Self) -> ReadonlyQuery<M, S, L>`
- **readonly_value**`(self: &Self) -> Option<bool>`
- **reads_alias**`(self: Self) -> Query<M, S::Plus, L>`
- **references**`(self: Self, tables: R) -> Self`
- **references_values**`(self: &Self) -> Vec<String>`
- **reorder**`(self: Self, order: O) -> Self`
- **reselect**`(self: Self, projection: P) -> Select<S, P::Output>`
- **reverse_order**`(self: Self) -> Self`
- **rewhere**`(self: Self, condition: C) -> Self`
- **right_join_as**`(self: Self, condition: Cond<T>) -> Query<M, S::Plus, L>`
- **scope**`(self: Self, scope: impl Trait) -> Self`
- **scope_opt**`(self: Self, scope: impl Trait) -> Self`
- **second**`(self: Self) -> Run<impl Trait, AnyExec>`
- **second_to_last**`(self: Self) -> Run<impl Trait, AnyExec>`
- **select**`(self: Self, projection: P) -> Select<S, P::Output>`
- **select_as**`(self: Self) -> Select<S, T>`
- **select_partial**`(self: Self, columns: P) -> Select<S, Partial<M>>`
- **select_values**`(self: &Self) -> Vec<String>`
- **size**`(self: Self) -> Run<impl Trait, AnyExec>`
- **skip_query_cache**`(self: Self) -> Self`
- **skips_query_cache**`(self: &Self) -> bool`
- **sole**`(self: Self) -> Run<impl Trait, AnyExec>`
- **source_text**`(self: &Self) -> Option<&str>`
- **strict_loading**`(self: Self) -> Query<M, S, (StrictMark, L::Out)>`
- **strict_loading_off**`(self: Self) -> Query<M, S, (LooseMark, L)>`
- **structurally_compatible**`(self: &Self, other: &Query<M, S2, L2>) -> bool`
- **sum**`(self: Self, expr: X) -> Run<impl Trait, AnyExec>`
- **sum_async**`(self: Self, expr: X) -> Run<impl Trait>`
- **take**`(self: Self) -> Run<impl Trait, AnyExec>`
- **take_n**`(self: Self, n: u64) -> Run<impl Trait, AnyExec>`
- **third**`(self: Self) -> Run<impl Trait, AnyExec>`
- **third_to_last**`(self: Self) -> Run<impl Trait, AnyExec>`
- **to_dot**`(self: &Self) -> String`
- **to_sql**`(self: &Self, dialect: Dialect) -> Result<String>`
- **to_sql_inline**`(self: &Self, dialect: Dialect) -> Result<String>`
- **to_sql_with_binds**`(self: &Self, dialect: Dialect) -> Result<(String, Vec<Value>)>`
- **union**`(self: Self, other: Query<N, S2, L2>) -> Query<M, M, L>`
- **union_all**`(self: Self, other: Query<N, S2, L2>) -> Query<M, M, L>`
- **unloaded**`(self: Self) -> Query<M, S, ()>`
- **unscope**`(self: Self, what: U) -> Self`
- **unscope_default_of**`(self: Self) -> Self`
- **unscope_joins**`(self: Self) -> Query<M, M, L>`
- **unscope_loads**`(self: Self) -> Query<M, S, ()>`
- **update_all_dot**`(self: &Self) -> String`
- **values**`(self: &Self) -> QueryValues`
- **window**`(self: Self, name: &str, window: Window<S>) -> Self`
- **with_count**`(self: Self, relation: A) -> Query<M, S, (WithCount<A::Rel>, L)>`
- **with_count_as**`(self: Self, relation: X) -> Query<M, S, (WithCount<X::Rel, A>, L)>`
- **with_cte**`(self: Self, other: &Query<N, S2, L2>) -> Self`
- **with_owner**`(self: Self, _inverse: I, owner: &I::Target) -> Query<M, S, (Seeded<I>, L)>`
- **with_seeded**`(self: Self, _seeded: F) -> Self`

#### `impl where M: Model, S: Sync, L: Sync`

- **cache_key**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **cache_key_with**`(self: &Self, _column: C) -> Run<impl Trait, AnyExec>`
- **cache_key_with_version**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **cache_version**`(self: &Self) -> Run<impl Trait, AnyExec>`

#### `impl where M: Record + Writable`

- **destroy_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **destroy_by**`(self: Self, condition: C) -> Run<impl Trait, PrimaryOnly<M::Write>>`

#### `impl where M: SoftDelete`

- **only_deleted**`(self: Self) -> Self`
- **with_deleted**`(self: Self) -> Self`

#### `impl where M: SoftDelete + Writable`

- **force_delete_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`

#### `impl where M: Writable`

- **all_rows**`(self: Self) -> Self`
- **change**`(self: Self) -> M::Changes`
- **delete_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>`
- **delete_by**`(self: Self, condition: C) -> Run<impl Trait, PrimaryOnly<M::Write>>`

#### `impl where M: Writable + Keyed`

- **first_or_create**`(self: Self, new: N) -> Run<impl Trait, PrimaryOnly<M::Write>>`

### `RowStream<M>`

- `fn` **each**`(self: Self, each: impl Trait) -> Result<u64>` — Hand every remaining record to `each`; answers how many were handed over
- `fn` **next**`(self: &mut Self) -> Result<Option<M>>` — The next record; `None` when the query has no more

### `ScopeForCreate<M>`

- `fn` **get**`(self: &Self, _column: C) -> Option<C::Type>` — The value the scope gives the column; `None` when it gives none, or NULL
- `fn` **has**`(self: &Self, _column: C) -> bool` — Whether the scope pins the column, to NULL or a value
- `fn` **is_empty**`(self: &Self) -> bool` — Whether the scope pins nothing
- `fn` **len**`(self: &Self) -> usize` — How many columns the scope pins

### `Select<M, T>`

- `fn` **cache_key**`(self: &Self) -> Run<impl Trait, AnyExec>` — Rails `relation.cache_key`: `"<name>/query-<md5 of the SQL>-<size>-<timestamp>"`, one statement…
- `fn` **cache_key_with**`(self: &Self, _column: C) -> Run<impl Trait, AnyExec>` — `cache_key` over another timestamp column of the model (Rails `cache_key(:written_on)`)
- `fn` **cache_key_with_version**`(self: &Self) -> Run<impl Trait, AnyExec>` — Rails `relation.cache_key_with_version`: the key with its size and timestamp, whatever the…
- `fn` **cache_version**`(self: &Self) -> Run<impl Trait, AnyExec>` — Rails `relation.cache_version`: `"<size>-<timestamp>"` with…

### `Select<S, Partial<M>>`

- `fn` **find_many**`(self: Self, wanted: I) -> Run<impl Trait, AnyExec>` — The rows with these keys (Rails `select(:title).find([4, 2, 5])`), by the rules of…

### `Select<S, T>`


#### `impl`

- **annotate**`(self: Self, note: &str) -> Self`
- **eager_load**`(self: Self, spec: E) -> Select<S::Plus, T>`
- **except**`(self: Self, other: Select<S2, T2>) -> Self`
- **includes**`(self: Self, _relation: R) -> Self`
- **intersect**`(self: Self, other: Select<S2, T2>) -> Self`
- **merge_select**`(self: Self, other: Select<S2, T2>) -> Select<S, (T, T2)>`
- **preload**`(self: Self, relation: R) -> Self`
- **reselect**`(self: Self, projection: P) -> Select<S, P::Output>`
- **reverse_order**`(self: Self) -> Self`
- **scalar**`(self: Self) -> Expr<(), Self::Type, Nullable>`
- **select_values**`(self: &Self) -> Vec<String>`
- **to_cte**`(self: &Self, name: &str) -> Result<Cte>`
- **to_dot**`(self: &Self) -> String`
- **to_sql**`(self: &Self, dialect: Dialect) -> Result<String>`
- **to_sql_inline**`(self: &Self, dialect: Dialect) -> Result<String>`
- **to_sql_with_binds**`(self: &Self, dialect: Dialect) -> Result<(String, Vec<Value>)>`
- **union**`(self: Self, other: Select<S2, T2>) -> Self`
- **union_all**`(self: Self, other: Select<S2, T2>) -> Self`
- **with_text_cte**`(self: Self, name: &str, select: Select<S2, T2>) -> Self`
- **with_text_cte_recursive**`(self: Self, name: &str, select: Select<S2, T2>) -> Self`
- **with_text_cte_sql**`(self: Self, name: &str, sql: &str) -> Self`

#### `impl where S: Send, T: Send`

- **first_async**`(self: Self) -> Run<impl Trait>`
- **load_async**`(self: Self) -> Run<impl Trait>`

#### `impl where T: Send`

- **all**`(self: Self) -> Run<impl Trait, AnyExec>`
- **count**`(self: Self) -> Run<impl Trait, AnyExec>`
- **count_values**`(self: Self) -> Run<impl Trait, AnyExec>`
- **distinct**`(self: Self) -> Self`
- **exactly_one**`(self: Self) -> Run<impl Trait, AnyExec>`
- **exists**`(self: Self) -> Run<impl Trait, AnyExec>`
- **explain**`(self: Self) -> Run<impl Trait, AnyExec>`
- **explain_with**`(self: Self, options: &ExplainOptions) -> Run<impl Trait, AnyExec>`
- **filter**`(self: Self, condition: C) -> Self`
- **first**`(self: Self) -> Run<impl Trait, AnyExec>`
- **is_empty**`(self: Self) -> Run<impl Trait, AnyExec>`
- **limit**`(self: Self, n: u64) -> Self`
- **many**`(self: Self) -> Run<impl Trait, AnyExec>`
- **offset**`(self: Self, n: u64) -> Self`
- **one**`(self: Self) -> Run<impl Trait, AnyExec>`
- **order**`(self: Self, order: O) -> Self`
- **size**`(self: Self) -> Run<impl Trait, AnyExec>`
- **with_related**`(self: Self, _relation: R, key: impl Trait) -> Run<impl Trait, AnyExec>`
## `query::collectors`

- `struct` **BindCollector**` { binds: Vec<V>, retryable: bool }` — Rails `Collectors::Bind`: the values bound to the placeholders, in order
- `struct` **Composite**` { left: A, right: B }` — Rails `Collectors::Composite`: two collectors fed by one compilation
- `trait` **Retryable** — A collector that carries the `retryable` flag
- `struct` **SqlString**` { sql: String, retryable: bool }` — Rails `Collectors::SQLString`: the statement text
- `fn` **substitute_binds**`(sql: &str, binds: &[V], quote: impl Trait) -> String` — Rails `Collectors::SubstituteBinds`: the statement text with each placeholder (`?`, or `$n` in a…

### `Composite<A, B>`

- `fn` **new**`(left: A, right: B) -> Self` — Collect into two collectors

### `Retryable`

- `fn` **retryable**`(self: &Self) -> bool` — The flag
- `fn` **set_retryable**`(self: &mut Self, retryable: bool)` — Set the flag
## `query_assertions`

- `struct` **Captured**` { queries: Vec<String>, all: Vec<String> }` — The statements a block sent: `queries` without introspection (`SCHEMA`) and query-cache answers…
- `trait` **QueryMatch** — What matches a statement's SQL (Rails' `match === sql`): a `&str` is a substring, a closure any test
- `fn` **assert_any_queries**`(fut: impl Trait) -> Run<impl Trait>` — Rails `assert_queries_count { .. }` with no count: panics unless the block sent at least one…
- `fn` **assert_no_queries**`(fut: impl Trait) -> Run<impl Trait>` — Rails `assert_no_queries { .. }`
- `fn` **assert_no_queries_match**`(matcher: impl Trait, fut: impl Trait) -> Run<impl Trait>` — Rails `assert_no_queries_match(pattern) { .. }`
- `fn` **assert_queries_count**`(count: usize, fut: impl Trait) -> Run<impl Trait>` — Rails `assert_queries_count(n) { .. }`: panics unless the block sent exactly `n` statements
- `fn` **assert_queries_match**`(matcher: impl Trait, count: Option<usize>, fut: impl Trait) -> Run<impl Trait>` — Rails `assert_queries_match(pattern, count: ..) { .. }`: panics unless `count` statements (at least…
- `fn` **capture_queries**`(fut: impl Trait) -> Run<impl Trait>` — Run `fut` and return its output with the statements it sent
- `fn` **check_queries_count**`(count: Option<usize>, include_schema: bool, fut: impl Trait) -> Run<impl Trait>` — [`assert_queries_count`] as a value: `Err` holds Rails' message (…
- `fn` **check_queries_match**`(matcher: impl Trait, count: Option<usize>, include_schema: bool, fut: impl Trait) -> Run<impl Trait>` — [`assert_queries_match`] as a value

### `QueryMatch`

- `fn` **matches**`(self: &Self, sql: &str) -> bool` — Whether `sql` matches
## `query_logs`

- `struct` **ConnectionId** — The identity of the pooled connection a dedicated `Connection` holds (Rails compares the leased…
- `struct` **CustomTag** — A custom tag: its name and where its value comes from
- `struct` **QueryContext** — What a statement is running for: the controller and action of a request, or the job of a background…
- `struct` **QueryLogs** — The query-log configuration of one pool (Rails `ActiveRecord::QueryLogs` settings)
- `enum` **Tag** — One tag
- `enum` **TagFormat** — How tags are written (Rails `tags_formatter`)
- `struct` **TagName** — The name of a tag: a `const` declared once, so a tag and the context value it reads share one typed…
- `enum` **TagValue** — A tag's value
- `fn` **escape_comment**`(text: &str) -> String` — Rails `escape_sql_comment`: a leading `/*` (and `+`, one space) and a trailing `*/` are removed…

### `QueryContext`

- `fn` **connection**`(self: &Self) -> Option<ConnectionId>` — The connection the statement runs on (Rails `context[:connection]`): the one the context names…
- `fn` **get**`(self: &Self, name: TagName) -> Option<&TagValue>` — The value set under `name`
- `fn` **job**`(job: impl Trait) -> Self` — A background job
- `fn` **new**`() -> Self` — An empty context
- `fn` **request**`(controller: impl Trait, action: impl Trait) -> Self` — A request: the controller and the action
- `fn` **with**`(self: Self, name: TagName, value: impl Trait) -> Self` — Set the value a [`Tag::context`] named `name` reads
- `fn` **with_connection**`(self: Self, connection: ConnectionId) -> Self` — Rails `ExecutionContext[:connection] = connection`: name the connection tags see

### `QueryLogs`

- `fn` **application**`(self: Self, name: impl Trait) -> Self` — The name [`Tag::Application`] writes
- `fn` **cache**`(self: Self, cache: bool) -> Self` — Rails `cache_query_log_tags`: build the comment once per context handle
- `fn` **comment**`(self: &Self, ctx: &QueryContext) -> Option<String>` — The comment for `ctx`, `None` when no tag has a value: tags sorted by name, a `None` value dropped…
- `fn` **format**`(self: Self, format: TagFormat) -> Self` — Rails `tags_formatter`
- `fn` **new**`() -> Self` — No tags yet (add them with `tag`); the default is [`QueryLogs::default`]
- `fn` **prepend**`(self: Self, prepend: bool) -> Self` — Rails `prepend_comment`: write the comment before the statement
- `fn` **tag**`(self: Self, tag: Tag) -> Self` — Add a tag

### `Tag`

- `variant` **Action** — The context's action
- `variant` **Application** — The `application` name of [`QueryLogs::application`]
- `variant` **Controller** — The context's controller
- `variant` **Custom** — A custom tag
- `variant` **Job** — The context's job
- `fn` **call**`(name: TagName, f: impl Trait) -> Self` — `{ custom_proc: -> { .. } }`: computed when the comment is built; `None` drops the tag
- `fn` **context**`(name: TagName) -> Self` — `:foo`: the context's value under `name`
- `fn` **fixed**`(name: TagName, value: impl Trait) -> Self` — `{ custom_string: "test content" }`: always the same value
- `fn` **from_context**`(name: TagName, f: impl Trait) -> Self` — `{ custom_context_proc: ->(context) { .. } }`: computed from the handle's context

### `TagFormat`

- `variant` **Legacy** — `name:value`, joined by `,` (Rails `:legacy`)
- `variant` **SqlCommenter** — `name='url%20encoded'`, joined by `,` (Rails `:sqlcommenter`)

### `TagName`

- `fn` **as_str**`(self: Self) -> &str` — The name as it is written in the comment
- `fn` **new**`(name: &str) -> Self` — A tag name

### `TagValue`

- `variant` **Bool** — A boolean (`true` / `false`)
- `variant` **Int** — An integer
- `variant` **Text** — Text
## `rails_time`

- `trait` **RailsTime** — A time a helper can write: `NaiveDateTime` (taken as UTC) or `DateTime<Utc>`
- `struct` **Zone** — A time zone for time-zone-aware attributes: Rails' `Time.zone` as a value, since a loco-orm call…
- `struct` **ZoneError** — A time zone name or time that Rails' `Time.zone` would refuse (`ArgumentError`)
- `fn` **serialize**`(t: &T, s: S) -> Result<S::Ok, S::Error>` — `serialize_with` for a `NaiveDateTime` or `Timestamp` field
- `fn` **serialize_opt**`(t: &Option<T>, s: S) -> Result<S::Ok, S::Error>` — `serialize_with` for an `Option` of either: `None` is `null`

### `RailsTime`

- `fn` **to_utc**`(self: &Self) -> DateTime<Utc>` — The value as UTC

### `Zone`

- `fn` **at**`(self: &Self, wall: NaiveDateTime) -> DateTime<Utc>` — `Time.zone.local(..)` / `Time.zone.parse` of a wall-clock time: the instant that reads `wall` in…
- `fn` **local**`(self: &Self, stored: DateTime<Utc>) -> DateTime<Tz>` — A stored instant as the zone shows it (`TimeWithZone`): same instant, this zone's offset
- `fn` **name**`(self: &Self) -> &str` — The zone's name
- `fn` **named**`(name: &str) -> Result<Self, ZoneError>` — A zone by IANA name (`"America/Los_Angeles"`, which `Time.zone = ..` also accepts)
- `fn` **now**`(self: &Self) -> DateTime<Tz>` — `Time.zone.now`, from the system clock; use `db.now()` and [`Zone::local`] to follow a test clock
- `fn` **parse**`(self: &Self, text: &str) -> Result<DateTime<Utc>, ZoneError>` — `Time.zone.parse(string)`: `YYYY-MM-DD HH:MM[:SS[.f]]` (or with a `T`) is read in the zone; a…
- `fn` **utc**`() -> Self` — UTC (Rails' default `Time.zone`)
## `raw`

- `enum` **Cast** — One value of a [`ResultSet`] row
- `enum` **CastType** — What a result column's raw text is read as by [`ResultSet::cast_values`] (Rails `Type::Integer`…
- `struct` **ExecQuery** — `connection.exec_query(text)`: a statement of any kind, answered as a [`ResultSet`]
- `struct` **Fragments** — A run of SQL fragments joined by spaces (Arel's `Nodes::Fragments`, what…
- `enum` **InsertValue** — One value of a row of [`insert_values`]: a bound value or SQL text written as is
- `struct` **ListItem** — One item of [`RawCond::bind_items`]: a value, or a raw condition with its own binds
- `struct` **RawCompound** — Rails `Arel::Nodes::Union` / `UnionAll` over SQL texts: `( left UNION right UNION topright )`
- `struct` **RawCond** — A raw SQL fragment usable as a condition (Rails `where("a = ?", v)`); built by [`condition`]
- `struct` **RawDelete** — `DELETE FROM t [WHERE ..]` written from SQL text (Rails `DeleteManager`); built by [`delete_from`]
- `struct` **RawExecute** — A raw statement that returns no rows; built by [`execute`]
- `struct` **RawInsert** — An `INSERT` that answers with the new row's id (`exec_insert` / `insert` / `create`); built by…
- `struct` **RawInsertValues** — `INSERT INTO t (cols) VALUES (..), (..)` where a value may be SQL text written unescaped (Rails…
- `struct` **RawQuery** — A raw statement that returns rows of `T`; built by [`query`]
- `struct` **RawSelect** — A `SELECT` written from parts of SQL text with no model behind it (Rails `SelectManager` with a…
- `struct` **RawUpdate** — `UPDATE t SET <text>` where the assignment is SQL text written as is (Rails…
- `struct` **ResultRow** — One row of a [`ResultSet`] as Rails' row hash: column name to value, in column order
- `struct` **ResultSet** — The rows of a statement with their column names and cast types (`ActiveRecord::Result`): built by…
- `struct` **WithValues**` { model: M, values: V }` — A model and extra columns beside it (Rails' virtual attributes)…
- `fn` **compound**`(text: &str) -> RawCompound` — A statement written as text, to be joined with `union` / `union_all`
- `fn` **condition**`(text: &str) -> RawCond` — Start a raw condition: `Post::filter(raw::condition("views > ?").bind(10_i64))`
- `fn` **delete_from**`(table: &str) -> RawDelete` — Start a raw `DELETE` from `table`
- `fn` **exec_query**`(text: &str) -> ExecQuery` — Start `exec_query`: `raw::exec_query("UPDATE t SET a = ?").bind(1_i64).run().on(&db)`
- `fn` **execute**`(text: &str) -> RawExecute` — Start a raw statement that returns no rows: `raw::execute(text).bind(v).run().on(&db)`
- `fn` **extract_table_ref_from_insert_sql**`(sql: &str) -> Option<String>` — Rails `extract_table_ref_from_insert_sql`: the table an `INSERT INTO <table> ..` writes to, a…
- `fn` **insert**`(text: &str) -> RawInsert` — Start a raw `INSERT`…
- `fn` **insert_values**`(table: &str) -> RawInsertValues` — Start a raw `INSERT .. VALUES` into `table`…
- `fn` **portable_sql**`(text: &str, dialect: Dialect) -> String` — The text of a portable raw statement for `dialect`: SQLite keeps it as written; PostgreSQL numbers…
- `fn` **query**`(text: &str) -> RawQuery<T>` — Start a raw statement whose rows are read into `T`: a model or a `#[derive(Row)]` struct, whose…
- `fn` **select_all**`(text: &str) -> SelectAll` — `connection.select_all(text)`: run `text` and keep every row with its column names
- `fn` **select_text**`() -> RawSelect` — Start a raw `SELECT`: `raw::select_text().joins_sql("'foo'")` is `SELECT FROM 'foo'`
- `fn` **update**`(table: &str) -> RawUpdate` — Start a raw `UPDATE` of `table`: `raw::update("users").set_sql("name = 'x'")`

### `Cast`

- `variant` **Float** — A floating-point number (Ruby `Float`)
- `variant` **Int** — An integer (Ruby `Integer`)
- `variant` **Null** — SQL `NULL` (Ruby `nil`)
- `variant` **Text** — Text, or any value no cast type applies to (Ruby `String`)

### `CastType`

- `variant` **Date** — A `date` column
- `variant` **DateTime** — A `datetime` / `timestamp` column
- `variant` **Enum** — A PostgreSQL enum type (Rails `OID::Enum`): the label, unchanged
- `variant` **Float** — Read as a float (Rails `Type::Float`); `0.0` when it does not parse
- `variant` **Identity** — The value, unchanged
- `variant` **Integer** — Read with Ruby's `to_i` (Rails `Type::Integer`): leading digits, `0` when none
- `variant` **Sqlite3Integer** — SQLite's integer column type (Rails `SQLite3Adapter::SQLite3Integer`)
- `fn` **cast**`(self: Self, value: &Cast) -> Cast` — Read `value` as this type (Rails `type.cast` / `deserialize`)

### `ExecQuery`

- `fn` **bind**`(self: Self, value: V) -> Self` — Bind the next placeholder
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly>` — Run it

### `Fragments`

- `fn` **new**`(parts: impl Trait) -> Self` — The fragments in order
- `fn` **to_sql**`(self: &Self) -> String` — The fragments joined with a space
- `fn` **values**`(self: &Self) -> Vec<&str>` — The text of each fragment (Arel `Fragments#values`)

### `InsertValue`

- `variant` **Bound** — A bound value (`?` / `$n`)
- `variant` **Literal** — SQL text, never escaped (`Arel.sql("DEFAULT")`, `Arel.sql("*")`)
- `fn` **abstract_bool**`(value: bool) -> Self` — A boolean written as Rails' abstract `Quoting` writes it, in place: `'t'` or `'f'` (`quoted_true` /…
- `fn` **bound**`(value: V) -> Self` — A bound value, sent with the type it has in Rust: PostgreSQL refuses a text for an integer column
- `fn` **literal**`(sql: impl Trait) -> Self` — SQL text written as is: `InsertValue::literal("DEFAULT")`

### `RawCompound`

- `fn` **to_sql**`(self: &Self) -> String` — The SQL text: a set operation is enclosed in parentheses
- `fn` **union**`(self: Self, other: Self) -> Self` — `self UNION other`
- `fn` **union_all**`(self: Self, other: Self) -> Self` — `self UNION ALL other`

### `RawCond`

- `fn` **bind**`(self: Self, value: T) -> Self` — Bind the next `?`
- `fn` **bind_items**`(self: Self, items: impl Trait) -> Self` — Bind the next `?` to a list whose items are values or raw conditions with binds of their own (Rails…
- `fn` **bind_list**`(self: Self, values: impl Trait) -> Self` — Bind the next `?` to a list: it becomes `?, ?, ?` (Rails `where("id IN (?)", [1, 2, 3])`, written…
- `fn` **bind_named**`(self: Self, name: &str, value: T) -> Self` — Bind the marker `:name` (Rails `where("qty > :min", min: 1)`); a `::` cast is left alone and a name…
- `fn` **bind_named_list**`(self: Self, name: &str, values: impl Trait) -> Self` — Bind the marker `:name` to a list (`:ids` in `id IN (:ids)`); an empty list is `NULL`
- `fn` **bind_named_null**`(self: Self, name: &str) -> Self` — Bind the marker `:name` to NULL
- `fn` **bind_named_sql**`(self: Self, name: &str, sql: impl Trait) -> Self` — `bind_sql` for the marker `:name`
- `fn` **bind_null**`(self: Self) -> Self` — Bind the next `?` to NULL (Rails `where("a = ?", nil)`, written `NULL`)
- `fn` **bind_sql**`(self: Self, sql: impl Trait) -> Self` — Fill the next `?` with SQL written as it is, not quoted: Rails passing a relation…
- `fn` **bound**`(self: Self, dialect: Dialect) -> Result<String>` — Rails `replace_bind_variables` / `replace_named_bind_variables`, what a condition with values goes…
- `fn` **cond**`(self: Self) -> Cond<S>` — The condition as a `Cond` of scope `S`, to combine with `&` / `|`
- `fn` **expr**`(self: Self) -> Expr<(), T, Nullable>` — The text with its values as a select-list or `ORDER BY` expression of Rust type `T` (Rails…
- `fn` **literal**`(self: Self) -> Result<Self>` — Rails `Arel::Nodes::BoundSqlLiteral.new(text, positional, named)`: the checks that node makes when…
- `fn` **retryable**`(self: Self) -> Self` — Rails `Arel.sql(text, retryable: true)`: a read with this condition may be retried after a…
- `fn` **sanitized**`(self: Self, dialect: Dialect) -> Result<String>` — Rails `sanitize_sql_array`: the text with every value written in place as a literal, in the…
- `fn` **text**`(self: &Self) -> &str` — The SQL text as written

### `RawDelete`

- `fn` **to_sql**`(self: &Self) -> String` — The statement, without running it
- `fn` **where_sql**`(self: Self, text: &str) -> Self` — A condition written as SQL text, `AND`ed with the others

### `RawExecute`

- `fn` **bind**`(self: Self, value: V) -> Self` — Bind the next placeholder
- `fn` **bind_null**`(self: Self) -> Self` — Bind NULL of the type of `V` to the next placeholder
- `fn` **named**`(self: Self, name: &str) -> Self` — Log the statement under `name` (Rails' `name` argument: `select_rows(sql, "foo")`): a statement…
- `fn` **portable**`(self: Self) -> Self` — Write the text with `?` placeholders on every dialect; they are numbered `$1..` for PostgreSQL when…
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly>` — Run the statement and return the number of affected rows

### `RawInsert`

- `fn` **bind**`(self: Self, value: V) -> Self` — Bind the next placeholder
- `fn` **id_value**`(self: Self, id: i64) -> Self` — The id the caller already chose (`insert(sql, id_value)`): the insert runs and this is what comes…
- `fn` **id_value_of**`(self: Self, id: V) -> Self` — The id the caller already chose, of any type (`insert(sql, nil, nil, "vuvuzela")`): the insert runs…
- `fn` **named**`(self: Self, name: &str) -> Self` — Log the statement under `name` (Rails' `name` argument: `select_rows(sql, "foo")`): a statement…
- `fn` **read_back**`(self: Self, table: &str, pk: &str) -> Self` — The adapter with `insert_returning: false`: the id is read after the insert from the connection's…
- `fn` **returning**`(self: Self, pk: &str) -> Self` — Ask the database for column `pk` of the new row (`RETURNING "pk"`, the adapter's default)
- `fn` **returning_primary_key**`(self: Self) -> Self` — `insert(sql, name)` with no key given: read the table's primary key first (Rails asks the schema…
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly>` — Run it and answer the new id
- `fn` **run_value**`(self: Self) -> Run<impl Trait, PrimaryOnly>` — `run`, answering the id as a [`Cast`]: the one `id_value_of` chose, whatever its type, else the new…

### `RawInsertValues`

- `fn` **columns**`(self: Self, names: impl Trait) -> Self` — The columns every row names (none: `INSERT INTO t VALUES (..)`)
- `fn` **row**`(self: Self, values: impl Trait) -> Self` — Append a row
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly>` — Run it and answer the number of rows inserted
- `fn` **select_sql**`(self: Self, text: &str) -> Self` — Take the rows from a `SELECT` written as SQL text, in place of `VALUES` (Arel…
- `fn` **to_sql_with_binds**`(self: &Self, dialect: Dialect) -> Result<(String, Vec<Value>)>` — The statement and the values bound to its placeholders, without running it

### `RawQuery<T>`

- `fn` **all**`(self: Self) -> Run<impl Trait, AnyExec>` — Every row the statement returns
- `fn` **bind**`(self: Self, value: V) -> Self` — Bind the next placeholder
- `fn` **bind_null**`(self: Self) -> Self` — Bind NULL of the type of `V` to the next placeholder
- `fn` **first**`(self: Self) -> Run<impl Trait, AnyExec>` — The first row the statement returns
- `fn` **load_async**`(self: Self) -> Run<impl Trait>` — Start the statement in the background (Rails `async_find_by_sql`; `async_count_by_sql` is this over…
- `fn` **one**`(self: Self) -> Run<impl Trait, AnyExec>` — Exactly one row, like `sole`
- `fn` **portable**`(self: Self) -> Self` — Write the text with `?` placeholders on every dialect; they are numbered `$1..` for PostgreSQL when…
- `fn` **sole**`(self: Self) -> Run<impl Trait, AnyExec>` — Exactly one row (Rails `sole`): `Error::NotFound` for none, `Error::MultipleRows` for more

### `RawSelect`

- `fn` **comment**`(self: Self, text: &str) -> Self` — A trailing `/* comment */` after the select keyword (Arel `comment`)
- `fn` **distinct**`(self: Self) -> Self` — `SELECT DISTINCT`
- `fn` **distinct_on_sql**`(self: Self, text: &str) -> Self` — `DISTINCT ON ( text )` (PostgreSQL; Arel `DistinctOn`), the text written as is
- `fn` **from_sql**`(self: Self, text: &str) -> Self` — The source after `FROM`, written as is
- `fn` **group_sql**`(self: Self, text: &str) -> Self` — A grouping key written as SQL text
- `fn` **having_sql**`(self: Self, text: &str) -> Self` — A `HAVING` condition written as SQL text, `AND`ed with the others
- `fn` **joins_sql**`(self: Self, text: &str) -> Self` — A join written as SQL text (Rails `StringJoin`), after the source as given
- `fn` **limit**`(self: Self, n: u64) -> Self` — `LIMIT n`
- `fn` **lock**`(self: Self) -> Self` — `FOR UPDATE` (written on PostgreSQL only, as SQLite has no row locks)
- `fn` **offset**`(self: Self, n: u64) -> Self` — `OFFSET n`
- `fn` **order_sql**`(self: Self, text: &str) -> Self` — An ordering term written as SQL text
- `fn` **project**`(self: Self, text: &str) -> Self` — A projection written as is
- `fn` **set_projections**`(self: Self, texts: impl Trait) -> Self` — Replace the projections (Arel `projections=`)
- `fn` **to_sql**`(self: &Self) -> String` — The statement as SQLite writes it, without running it
- `fn` **try_to_sql_for**`(self: &Self, dialect: Dialect) -> Result<String>` — `to_sql_for`, refusing what the dialect has no spelling for: `DISTINCT ON` is PostgreSQL's
- `fn` **where_sql**`(self: Self, text: &str) -> Self` — A condition written as SQL text, `AND`ed with the others (Arel `where`)

### `RawUpdate`

- `fn` **key_sql**`(self: Self, text: &str) -> Self` — The key column the update selects its rows by (Rails `UpdateManager#key`): with an order or a limit…
- `fn` **limit**`(self: Self, n: u64) -> Self` — `LIMIT n` (Rails `UpdateManager#take`)
- `fn` **order_sql**`(self: Self, text: &str) -> Self` — An ordering written as SQL text (Rails `UpdateManager#order`); several are joined with `, `
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly>` — Run it and answer the number of rows changed
- `fn` **set_sql**`(self: Self, text: &str) -> Self` — An assignment written as is; several are joined with `, `
- `fn` **to_sql**`(self: &Self) -> String` — The statement, without running it
- `fn` **try_to_sql**`(self: &Self, dialect: Dialect) -> Result<String>` — `to_sql`, refusing a statement with no table (Rails' `UpdateManager` that never had `table` called…
- `fn` **where_sql**`(self: Self, text: &str) -> Self` — A condition written as SQL text, `AND`ed with the others

### `ResultRow`

- `fn` **cells**`(self: &Self) -> &[(String, Cast)]` — The `(column, value)` pairs, in order
- `fn` **get**`(self: &Self, name: &str) -> Option<&Cast>` — The value of column `name`
- `fn` **is_empty**`(self: &Self) -> bool` — True when the row has no column
- `fn` **keys**`(self: &Self) -> Vec<&str>` — The column names, in order
- `fn` **len**`(self: &Self) -> usize` — Number of distinct columns

### `ResultSet`


#### `impl`

- **affected_rows**`(self: &Self) -> Option<usize>`
- **cast_column**`(self: &Self) -> Option<Vec<Cast>>`
- **cast_values**`(self: &Self) -> Vec<Vec<Cast>>`
- **cast_values_with**`(self: &Self, overrides: &[(&str, CastType)]) -> Vec<Vec<Cast>>`
- **column_indexes**`(self: &Self) -> Vec<(String, usize)>`
- **column_type**`(self: &Self, name: &str) -> Option<CastType>`
- **column_types**`(self: &Self) -> Vec<(String, CastType)>`
- **columns**`(self: &Self) -> &[String]`
- **declared_type**`(self: &Self, name: &str) -> Option<CastType>`
- **declared_type_at**`(self: &Self, at: usize) -> Option<CastType>`
- **first**`(self: &Self) -> Option<ResultRow>`
- **first_n**`(self: &Self, n: usize) -> Vec<ResultRow>`
- **includes_column**`(self: &Self, name: &str) -> bool`
- **is_empty**`(self: &Self) -> bool`
- **iter**`(self: &Self) -> impl Trait`
- **last**`(self: &Self) -> Option<ResultRow>`
- **last_n**`(self: &Self, n: usize) -> Vec<ResultRow>`
- **len**`(self: &Self) -> usize`
- **new**`(columns: Vec<String>, rows: Vec<Vec<Cast>>, types: Vec<Option<CastType>>) -> Self`
- **rows**`(self: &Self) -> &[Vec<Cast>]`
- **to_a**`(self: &Self) -> Vec<ResultRow>`
- **with_affected_rows**`(self: Self, n: usize) -> Self`
## `raw::quoting`

- `struct` **QualifiedName** — A schema-qualified name (Rails `PostgreSQL::Name`): the schema is optional, a part given quoted…
- `fn` **abstract_quote_string**`(text: &str) -> String` — `quote_string` of Rails' abstract `Quoting` (the one an adapter without its own override inherits)…
- `fn` **abstract_quote_text**`(text: &str) -> String` — `quote` of a text value on the abstract `Quoting`: the string quoted with [`abstract_quote_string`]
- `fn` **columns_for_distinct**`(columns: &str, orders: &[&str]) -> String` — Rails' PostgreSQL `columns_for_distinct(columns, orders)`: each non-blank order expression with its…
- `fn` **native_database_types**`(dialect: Dialect) -> &[&str]` — Rails' `native_database_types` keys: the column types a migration may name (`t.<type>`), in the…
- `fn` **quote**`(value: &Bind, dialect: Dialect) -> Result<String>` — `quote(value)`: the value as a SQL literal
- `fn` **quote_column_name**`(name: &str) -> String` — `quote_column_name`: `"foo"`, with `"` doubled
- `fn` **quote_integer**`(value: i128, dialect: Dialect, raise_wider_than_64bit: bool) -> Result<String>` — `quote` for an integer of any width
- `fn` **quote_rational**`(numerator: i64, denominator: i64) -> String` — `quote(Rational(n, d))`: `n/d`, bare
- `fn` **quote_string**`(text: &str) -> String` — `quote_string`: the text with `'` doubled (no surrounding quotes)
- `fn` **quote_table_name**`(name: &str) -> String` — `quote_table_name`: `"schema"."t"`, splitting on the first `.`
- `fn` **quote_with_timezone**`(value: &Bind, dialect: Dialect, zone: DefaultTimezone) -> Result<String>` — [`quote`] under `ActiveRecord.default_timezone`: with `DefaultTimezone::Local` a timestamp is…
- `fn` **quoted_time**`(instant: &DateTime<Z>, zone: DefaultTimezone) -> String` — Rails' `quoted_time(value)` of an instant: its time of day as a `time` column holds it
- `fn` **table_alias_for**`(name: &str, length: usize) -> String` — `table_alias_for(name)` with the dialect's alias length: the name cut to `length` bytes (back to a…
- `fn` **table_alias_length**`(dialect: Dialect) -> usize` — `table_alias_length`: the longest table alias the dialect accepts (PostgreSQL 63, SQLite 64)
- `fn` **type_cast**`(value: Bind, dialect: Dialect) -> Bind` — `type_cast(value)`: the value as the driver is handed it
- `fn` **valid_type**`(dialect: Dialect, name: &str) -> bool` — Rails' `valid_type?(type)`: the dialect has a native type of that name

### `QualifiedName`

- `fn` **name**`(self: &Self) -> &str` — The identifier
- `fn` **new**`(schema: Option<&str>, name: &str) -> Self` — `Name.new(schema, identifier)`: a part wrapped in `"` is unwrapped
- `fn` **parse**`(text: &str) -> Self` — `Utils.extract_schema_qualified_name(string)`: `schema."table.name"` is `("schema", "table.name")`…
- `fn` **quoted**`(self: &Self) -> String` — `Name#quoted`: `"schema"."name"`, each part quoted, `"` doubled
- `fn` **schema**`(self: &Self) -> Option<&str>` — The schema, when there is one
## `serializable`

- `struct` **Serializable** — A model (or a model loaded with its relations) rendered with [`Spec`] options
- `struct` **Spec** — The options of one level: which columns stay, and what each included relation keeps
- `fn` **decimal**`(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error>` — `#[serde(serialize_with = "loco_orm::serializable::decimal_opt")]`: a decimal the way Rails'…
- `fn` **decimal_opt**`(value: &Option<Decimal>, serializer: S) -> Result<S::Ok, S::Error>` — [`decimal`] for an optional column (`None` is `null`)
- `fn` **from_json**`(text: &str, include_root: bool) -> Result<M>` — The record a JSON object describes (Rails `Contact.new.from_json(json, include_root)`)
- `fn` **timestamp**`(value: &Timestamp, serializer: S) -> Result<S::Ok, S::Error>` — `#[serde(serialize_with = "loco_orm::serializable::timestamp")]`: a `Timestamp` the way Rails'…
- `fn` **timestamp_opt**`(value: &Option<Timestamp>, serializer: S) -> Result<S::Ok, S::Error>` — [`timestamp`] for an optional column (`None` is `null`)
- `fn` **to_json_list**`(values: &[T], spec: &Spec<M>, root: Option<&str>) -> Result<String>` — A list of models rendered with one spec (`ActiveSupport::JSON.encode(authors, only: ..)`); `root`…

### `Serializable<M, M>`

- `fn` **method**`(self: Self, name: &str, compute: impl Trait) -> Result<Self>` — Add a computed key (Rails `methods: [:name]`): `compute` runs on the model now and its serialized…
- `fn` **new**`(value: &M) -> Self` — Wrap a model; every column, no relation

### `Serializable<T, M>`

- `fn` **as_json**`(self: &Self) -> Result<Value>` — What `to_json` writes, as a value, under the root when there is one (Rails `as_json`)
- `fn` **computed**`(self: Self, name: &str, compute: impl Trait) -> Self` — A computed key on the top level of a value loaded with relations (Rails…
- `fn` **except**`(self: Self, column: C) -> Self` — Leave this column out (`except`)
- `fn` **include**`(self: Self, relation: R, spec: Spec<R::Target>) -> Self` — Include a loaded relation with its own spec
- `fn` **include_root**`(self: Self) -> Self` — Rails `ActiveRecord::Base.include_root_in_json = true`: the root key is the model's…
- `fn` **no_columns**`(self: Self) -> Self` — Keep no column at all (`only: []`), see [`Spec::no_columns`]
- `fn` **of**`(value: &T) -> Self` — Wrap a value loaded with its relations (`Author::find(1).includes(Author::posts)`), or a model, of…
- `fn` **only**`(self: Self, column: C) -> Self` — Keep this column (`only`)
- `fn` **root**`(self: Self, name: &str) -> Self` — Wrap the object under a root key, `{"author": {..}}` (Rails `include_root_in_json`, whose key is…
- `fn` **serializable_hash**`(self: &Self) -> Result<Map<String, Value>>` — The attributes, computed keys and included relations left by the options, under their names and in…
- `fn` **to_json**`(self: &Self) -> Result<String>` — The JSON text: the columns left by the options, then the `method` values, then one key per included…

### `Spec<M>`

- `fn` **except**`(self: Self, _column: C) -> Self` — Leave this column out (`except: [..]`)
- `fn` **include**`(self: Self, _relation: R, spec: Spec<R::Target>) -> Self` — Include a loaded relation, filtered by its own spec (`include: { rel: { only: .. } }`)
- `fn` **method**`(self: Self, name: &str, compute: impl Trait) -> Self` — A computed key on this level (Rails `include: { rel: { methods: [:name] } }`): `compute` runs on…
- `fn` **new**`() -> Self` — Every column, no relation
- `fn` **no_columns**`(self: Self) -> Self` — Keep no column at all (`only: []`): the computed keys and the included relations are what is left
- `fn` **only**`(self: Self, _column: C) -> Self` — Keep this column (`only: [..]`; call once per column)
## `serialized`

- `struct` **AsText** — A typed document stored in a `text` (or `varchar`) column: `serialize :content, coder: JSON` on a…
- `struct` **Serialized** — A JSON (or `text`) column holding a typed document; NULL reads as `T::default()`
- `struct` **SerializedBlob** — A `binary` column holding a typed document as JSON bytes; NULL and a blank blob read as…
- `trait` **Stored** — Read a store by key name (Rails `record.settings[:color]`, which is the same as `["color"]`): a…

### `Stored`

- `fn` **stored**`(self: &Self, key: &str) -> Option<Value>` — The value under `key`, as JSON
- `fn` **stored_keys**`(self: &Self) -> Vec<String>` — The keys the document holds, in document order
## `sql`

- `struct` **Cte** — A common table expression as a value (Arel's `Nodes::Cte`): `"name" AS MATERIALIZED `, compared by…
- `enum` **DatePart** — The field `EXTRACT` reads from a date or timestamp (Arel's `Attribute#extract`)
- `enum` **RoundMode** — How `Func::RoundMode` settles the digits it drops
- `struct` **TableName** — A table name written as a source (Arel's `Cte#to_table`, `Arel::Table.new(name)`)
- `enum` **TruncUnit** — The unit `Func::DateTrunc` cuts a timestamp to

### `Cte`

- `fn` **materialized**`(self: Self, on: bool) -> Self` — `MATERIALIZED` (`true`) or `NOT MATERIALIZED` (`false`)
- `fn` **name**`(self: &Self) -> &str` — The name
- `fn` **new**`(name: &str, body_sql: &str) -> Self` — A common table named `name` over `body` SQL text
- `fn` **relation_sql**`(self: &Self) -> (String, Vec<Value>)` — The body text and its binds
- `fn` **to_cte**`(self: &Self) -> Self` — A common table is its own common table
- `fn` **to_sql_with_binds**`(self: &Self) -> (String, Vec<Value>)` — `"name" AS MATERIALIZED ` with the values bound to its placeholders
- `fn` **to_table**`(self: &Self) -> TableName` — The table the common table is read as

### `DatePart`

- `variant` **Date** — Arel's `extract("date")`, `EXTRACT(DATE FROM x)`: PostgreSQL has no such field and refuses it, and…
- `variant` **Day** — The day of the month
- `variant` **DayOfWeek** — The day of the week, 0 (Sunday) to 6
- `variant` **DayOfYear** — The day of the year
- `variant` **Epoch** — Seconds since the Unix epoch
- `variant` **Hour** — The hour, 0 to 23
- `variant` **Minute** — The minute, 0 to 59
- `variant` **Month** — The month, 1 to 12
- `variant` **Second** — The second, including fractions
- `variant` **Year** — The year

### `RoundMode`

- `variant` **Ceiling** — Toward positive infinity
- `variant` **Floor** — Toward negative infinity
- `variant` **HalfDown** — Ties go toward zero (2.5 -> 2, -2.5 -> -2)
- `variant` **HalfEven** — Ties go to the even neighbour, the banker's rounding (2.5 -> 2, 3.5 -> 4)
- `variant` **TowardZero** — Cut the dropped digits (toward zero)

### `TableName`

- `fn` **name**`(self: &Self) -> &str` — The name
- `fn` **to_sql**`(self: &Self) -> String` — The quoted name, as a source reads it

### `TruncUnit`

- `variant` **Day** — Truncate to the day
- `variant` **Hour** — Truncate to the hour
- `variant` **Month** — Truncate to the month
- `variant` **Year** — Truncate to the year
## `statement_cache`

- `struct` **StatementCache** — A query built once, rendered once per dialect, and run any number of times with fresh values (Rails…

### `StatementCache<M, A>`

- `fn` **execute**`(self: &Self, args: A) -> Run<impl Trait, AnyExec>` — Run the statement with `args` in its slots: the rows it finds, decoded as `M`
- `fn` **new**`(build: impl Trait) -> Self` — Build the cached query
- `fn` **renders**`(self: &Self) -> usize` — How many times the SQL was rendered: once per dialect it ran on, however many statements it sent
## `structure`

- `enum` **IgnoreTable** — A table left out of a structure dump
- `struct` **StructureDump**` { ignore_tables: Vec<IgnoreTable>, schemas: Vec<String>, search_path: Vec<String>, all_schemas: bool, extra_flags: Vec<String>, driver_flags: Vec<(Dialect, Vec<String>)>, env: Vec<(String, String)> }` — Options of a structure dump
- `struct` **StructureLoad**` { extra_flags: Vec<String>, driver_flags: Vec<(Dialect, Vec<String>)>, env: Vec<(String, String)> }` — Options of a structure load
- `fn` **clean_pg_dump**`(text: &str) -> String` — Remove what makes two dumps of one schema differ: the leading comment block and blank lines, and…
- `fn` **dump**`(url: &str, path: &Path, options: &StructureDump) -> Result<()>` — `db:structure:dump`: write the schema (no data) of the database at `url` to `path`
- `fn` **dump_command**`(url: &str, path: &Path, options: &StructureDump) -> Result<String>` — The command line a structure dump of `url` to `path` runs, as Rails shows it when it fails…
- `fn` **load**`(url: &str, path: &Path) -> Result<()>` — `db:structure:load`: run the file at `path` against the database at `url`
- `fn` **load_with**`(url: &str, path: &Path, options: &StructureLoad) -> Result<()>` — [`load`] with `psql` flags and environment
- `fn` **purge**`(url: &str) -> Result<bool>` — `db:purge`: drop the database and create it again, empty

### `IgnoreTable`

- `variant` **Named** — This table
- `variant` **Prefix** — Every table whose name starts with this

### `StructureDump`

- `fn` **flags_by_driver**`(self: Self, url: &str, flags: I) -> Self` — Set `extra_flags` from per-driver flag lists, as Rails' `structure_dump_flags` hash (…
- `fn` **schemas_from**`(self: Self, list: &str) -> Self` — Dump the schemas named by a comma-separated list, as Rails reads `schema_search_path` or a…

### `StructureLoad`

- `fn` **flags_by_driver**`(self: Self, url: &str, flags: I) -> Self` — Set `extra_flags` from per-driver flag lists; see [`StructureDump::flags_by_driver`]
## `types`

- `struct` **ArrayAttr** — `attribute :x, :array of T`: a PostgreSQL array column whose elements are cast by `T`
- `struct` **Attr** — A column read and written through an [`AttributeType`]: `overloaded_float: Attr<IntegerAttr<f64>>`…
- `enum` **AttributeInput** — What an assignment hands to an attribute's type before it is cast (Rails passes any object)
- `trait` **AttributeType** — The type of an attribute: how an assigned value is cast, how the column's value becomes the model's…
- `struct` **CompositeKey** — The key of a composite-key model (`#[model(primary_key = (a, b))]`): the tuple of the key fields'…
- `type` **Date** — A calendar date
- `struct` **DateTimeAttr** — `attribute :x, :datetime, precision: P, limit: L, scale: S`
- `trait` **DbBoolEnum** — An enum stored as a boolean (`#[db_enum(bool)]`): each variant names its stored value with…
- `trait` **DbEnum** — An enum stored as text (`#[db_enum]`)
- `trait` **DbFloatEnum** — An enum stored as a float (`#[db_enum(float)]`): each variant names its stored value with…
- `trait` **DbIntEnum** — An enum stored as an integer (`#[db_enum(int)]`): each variant's discriminant is the stored value…
- `struct` **EncryptedColumn**` { deterministic: bool, downcase: bool }` — How an `Encrypted<S>` column is encrypted, read off its scheme
- `trait` **EnumLabels** — The Rails keys of an enum (`Post.states.keys`): every `#[db_enum]` names its variants by label…
- `struct` **FloatAttr** — `attribute :x, :float` over a `double` column
- `struct` **Id** — A typed primary or foreign key: `Id<User>` cannot be passed where `Id<Post>` is expected
- `struct` **IntegerAttr** — `attribute :x, :integer`: an `Integer`, over a column of type `Db` (`f64`, `i64`, `i32`, `i16`)
- `trait` **IntoBind** — A value `raw::query(..).bind(..)` accepts: any [`SqlType`], and `&str` as text
- `struct` **Json** — A JSON column holding a typed document
- `struct` **LenientJson**` { value: Option<T>, raw: String }` — A JSON column read the way Rails reads one: stored text that is not valid JSON (or not the shape…
- `struct` **NotNull** — The expression is never NULL
- `struct` **Nullable** — The expression can be NULL
- `struct` **Numeric** — A `numeric` of any width, held as its decimal text: what `BigDecimal` is in Rails
- `trait` **Precision** — A time value that can keep fewer fractional digits (`#[column(precision = n)]`)
- `trait` **SqlType** — A Rust type that maps to one SQL type
- `struct` **StringAttr** — `attribute :x, :string, limit: LIMIT`
- `type` **Time** — A time of day
- `type` **Timestamp** — A UTC instant with microsecond precision
- `struct` **UuidAttr** — `attribute :x, :uuid` over a `uuid` column: a blank or invalid string casts to nil, and the formats…
- `enum` **Value** — A value bound to a statement, as the database receives it: what `StatementEvent::binds` and…
- `fn` **compute_type**`(scope: &str, name: &str) -> Result<K>` — Rails `compute_type(name)` from a model named `scope`: the class a stored type name stands for…
- `fn` **parse_pg_array_literal**`(text: &str) -> Option<Vec<Option<String>>>` — Split a PostgreSQL array literal (`{1,2,"a b",NULL}`) into its leaf elements, in order; a `NULL`…
- `fn` **parse_uuid_lenient**`(text: &str) -> Option<Uuid>` — Parse a uuid the way PostgreSQL does: 32 hex digits, a hyphen allowed after any group of four…

### `Attr<T>`

- `fn` **cast**`(input: impl Trait) -> Result<Option<Self>>` — The value an assignment of `input` makes (Rails `cast`); `None` for nil
- `fn` **limit**`() -> Option<usize>` — The type's `limit`, `precision` and `scale`
- `fn` **precision**`() -> Option<u32>` — The type's `precision`
- `fn` **scale**`() -> Option<u32>` — The type's `scale`

### `AttributeInput`

- `variant` **BigInt** — An integer past 64 bits
- `variant` **Bool** — `true` / `false`
- `variant` **Bytes** — Bytes
- `variant` **Date** — A date
- `variant` **Decimal** — A decimal
- `variant` **Float** — A float
- `variant` **Int** — An integer
- `variant` **Json** — A JSON document
- `variant` **Nil** — `nil`
- `variant` **Ratio** — A fraction, numerator and denominator (Ruby's `Rational`)
- `variant` **Text** — A string
- `variant` **Time** — A date and time
- `fn` **is_non_numeric**`(self: &Self) -> bool` — Whether this is something other than a number that does not start like one (Rails…

### `AttributeType`

- `fn` **cast**`(input: AttributeInput) -> Result<Option<Self::Value>>` — The value an assignment makes (`None` is nil); an error for what the type refuses (Rails raises…
- `fn` **changed**`(old: &Self::Value, new: &Self::Value) -> bool` — Whether assigning `new` over `old` is a change (Rails `Type::Value#changed?(old, new, _)`, which a…
- `fn` **changed_by**`(old: Option<&Self::Value>, new: Option<&Self::Value>, input: &AttributeInput) -> bool` — Whether an assignment changes the attribute, told by what was assigned too (Rails…
- `fn` **deserialize**`(db: Self::Db) -> Self::Value` — The model's value for what the column holds
- `fn` **serialize**`(value: &Self::Value) -> Self::Db` — What the column stores for the model's value
- `fn` **try_serialize**`(value: &Self::Value) -> Result<Self::Db, String>` — `serialize` for a type whose value may not fit the column

### `DbBoolEnum`

- `fn` **as_bool**`(self: &Self) -> bool` — The stored boolean of this variant
- `fn` **from_bool**`(value: bool) -> Option<Self>` — The variant for a stored boolean; `None` when no variant has it

### `DbEnum`

- `fn` **as_db**`(self: &Self) -> &str` — The stored text of this variant
- `fn` **from_db**`(value: &str) -> Option<Self>` — The variant for a stored text

### `DbFloatEnum`

- `fn` **as_float**`(self: &Self) -> f64` — The stored float of this variant
- `fn` **from_float**`(value: f64) -> Option<Self>` — The variant for a stored float; `None` when no variant has exactly it

### `DbIntEnum`

- `fn` **as_int**`(self: &Self) -> i32` — The stored integer of this variant
- `fn` **from_int**`(value: i32) -> Option<Self>` — The variant for a stored integer; `None` when no variant has it

### `EnumLabels`

- `fn` **from_label**`(label: &str) -> Option<Self>` — The variant a label names: what Rails does with `state = "archived"`
- `fn` **label**`(self: &Self) -> &str` — This variant's label

### `Id<M, K>`

- `fn` **get**`(self: &Self) -> &K` — The raw key, by reference
- `fn` **into_inner**`(self: Self) -> K` — The raw key
- `fn` **new**`(key: K) -> Self` — Wrap a raw key

### `LenientJson<T>`

- `fn` **new**`(value: T) -> Self` — A document to store

### `Numeric`

- `fn` **as_str**`(self: &Self) -> &str` — The decimal text
- `fn` **parse**`(text: &str) -> Result<Self>` — A numeric from its decimal text: an optional sign, digits and an optional fraction

### `Precision`

- `fn` **truncated**`(self: Self, digits: u32) -> Self` — The value with only `digits` fractional digits (0 to 6), the rest cut off as Rails'…

### `Value`

- `variant` **Array** — An array, bound as such by a raw statement
- `variant` **Bool** — A boolean
- `variant` **Bytes** — Bytes
- `variant` **Date** — A calendar date
- `variant` **Decimal** — A decimal
- `variant` **F32** — A 32-bit float
- `variant` **F64** — A 64-bit float
- `variant` **I16** — A 16-bit integer
- `variant` **I32** — A 32-bit integer
- `variant` **I64** — A 64-bit integer
- `variant` **Json** — A JSON document
- `variant` **NaiveDateTime** — A date and time without a zone
- `variant` **Null** — SQL `NULL`
- `variant` **Numeric** — A `numeric` past the 96 bits of [`Decimal`], as its decimal text
- `variant` **Text** — Text
- `variant` **Time** — A time of day
- `variant` **Timestamp** — A UTC instant
- `variant` **Uuid** — A UUID
- `fn` **as_i64**`(self: &Self) -> Option<i64>` — The integer, widened to `i64`, when this is one
- `fn` **as_str**`(self: &Self) -> Option<&str>` — The text, when this is text
## `types::cast`

- `struct` **BigIntegerAttr** — `attribute :x, :big_integer` over a `numeric` column: a whole number past 64 bits
- `struct` **BinaryAttr** — `attribute :x, :binary`: bytes
- `struct` **BooleanAttr** — `attribute :x, :boolean` over a boolean column: `nil` and `""` are nil, `0 f F false FALSE off OFF`…
- `struct` **Casted** — A value together with the text it came from (Rails `<attr>_before_type_cast` and…
- `struct` **DateAttr** — `attribute :x, :date` over a date column: a string reads as Rails' `fast_string_to_date` /…
- `struct` **DecimalAttr** — `attribute :x, :decimal, precision: P, scale: S` over a decimal column: the value [`decimal_value`]…
- `struct` **ExactDecimalAttr** — `attribute :x, :decimal` with no precision and no scale: an integer or a string is exact, a float…
- `struct` **JsonAttr** — `attribute :x, :json` over a text column: an assigned value is the document it encodes (a string…
- `struct` **RangeError** — A number out of range for the column's size (Rails `ActiveModel::RangeError`)
- `struct` **TimeAttr** — `attribute :x, :time, precision: P` over a `time` column: a clock, with its offset applied
- `fn` **boolean**`(text: &str) -> Option<bool>` — `ActiveModel::Type::Boolean#cast`: `nil` for the empty string, false for…
- `fn` **date**`(text: &str) -> Option<NaiveDate>` — `ActiveModel::Type::Date#cast`: `nil` for the empty string, an ISO `YYYY-MM-DD`, then the free…
- `fn` **datetime**`(text: &str) -> Option<DateTime<Utc>>` — `ActiveRecord::Type::DateTime#cast` of text, in UTC (`default_timezone :utc`): an ISO…
- `fn` **decimal**`(text: &str) -> Option<Decimal>` — `ActiveModel::Type::Decimal#cast`: Ruby's `String#to_d` (`"12.50"` is 12.5, `"1,5"` is 1, `"abc"`…
- `fn` **decimal_value**`(input: AttributeInput, precision: Option<u32>, scale: Option<u32>) -> Option<Decimal>` — `ActiveModel::Type::Decimal#cast` for a type with a `precision` and a `scale`, either of which may…
- `fn` **float**`(text: &str) -> Option<f64>` — `ActiveModel::Type::Float#cast`
- `fn` **integer**`(text: &str) -> Option<i64>` — `ActiveModel::Type::Integer#cast`: `nil` for a blank string, else `to_i`
- `fn` **integer_for_write**`(text: &str, bytes: u32) -> Result<Option<i64>, RangeError>` — The value an assignment writes: the cast value (`"abc"` is 0, as `Post.new(views: "abc")` holds 0)…
- `fn` **integer_in_range**`(value: i128, bytes: u32) -> Result<i64, RangeError>` — `ActiveModel::Type::Integer#serialize` of a number, for a column of `bytes` bytes (4 for `integer`…
- `fn` **integer_serialize**`(text: &str, bytes: u32) -> Result<Option<i64>, RangeError>` — `ActiveModel::Type::Integer#serialize` of text itself (a value in a `where`, not an assignment…
- `fn` **time**`(text: &str) -> Option<NaiveTime>` — `ActiveRecord::Type::Time#cast` of text: the time of day, on `2000-01-01` in Rails
- `fn` **time_on_day_one**`(text: &str) -> Option<NaiveDateTime>` — [`time`] as the moment Rails holds: the clock on `2000-01-01`, in UTC
- `fn` **unsigned_integer_serialize**`(value: i128, bytes: u32) -> Result<u64, RangeError>` — `ActiveRecord::Type::UnsignedInteger#serialize` of a number for a column of `bytes` bytes (4 for…

### `Casted<T>`

- `fn` **assembled**`(raw: impl Trait, value: Option<T>) -> Self` — A value assembled from several parameters (Rails `written_on(1i)` ..): the text is the value's own…
- `fn` **before_type_cast**`(self: &Self) -> &str` — Rails `<attr>_before_type_cast`
- `fn` **came_from_user**`(self: &Self) -> bool` — Rails `<attr>_came_from_user?`
- `fn` **from_database**`(raw: impl Trait, value: Option<T>) -> Self` — A value read from the database: its text, and no user
- `fn` **from_user**`(raw: &str, cast: impl Trait) -> Self` — Text from a user (a request parameter) cast by `cast`
- `fn` **value**`(self: &Self) -> &Option<T>` — The cast value (Rails `<attr>`)

### `RangeError`

- `fn` **into_error**`(self: Self) -> Error` — The `Error::ValueOutOfRange` a write reports for it
## `types::registry`

- `struct` **Options** — How a registration is made: `adapter:` and `override:`
- `struct` **TypeRegistry** — A set of named, optionally adapter-specific, constructors of `T`
- `fn` **adapter_name**`(dialect: Dialect) -> &str` — The adapter name Rails gives a dialect (`:sqlite3`, `:postgresql`)

### `Options`

- `fn` **adapter**`(self: Self, adapter: &str) -> Self` — The registration applies to this adapter only (`adapter: :postgresql`)
- `fn` **force_override**`(self: Self) -> Self` — `override: true`: this registration wins over an adapter-specific one of the same name
- `fn` **no_override**`(self: Self) -> Self` — `override: false`: a more specific registration of the same name wins over this one

### `TypeRegistry<T>`

- `fn` **add_modifier**`(self: &mut Self, keys: &[(&str, &str)], options: Options, wrap: impl Trait)` — `add_modifier({ key: value }, wrap, adapter:)`: lookups that carry these keywords build the type…
- `fn` **lookup**`(self: &Self, name: &str, args: &[String], adapter: Option<&str>) -> Result<T>` — `lookup(name, *args, adapter:)`: the registration that applies, built with `args`
- `fn` **lookup_for**`(self: &Self, dialect: Dialect, name: &str, args: &[String]) -> Result<T>` — `lookup` for a connection's dialect (Rails' default `adapter:`)
- `fn` **lookup_kw**`(self: &Self, name: &str, args: &[String], kwargs: &[(&str, &str)], adapter: Option<&str>) -> Result<T>` — `lookup` with keyword arguments: modifiers whose keywords are all present (and whose adapter…
- `fn` **new**`() -> Self` — An empty registry
- `fn` **register**`(self: &mut Self, name: &str, options: Options, build: impl Trait)` — `register(name, ..)`: `build` makes the type from the lookup arguments
## `types::type_map`

- `struct` **HashLookupTypeMap** — Registrations by exact key; a lookup carries extra arguments for the registration
- `enum` **Key** — An exact key, text or number
- `enum` **Matcher** — What a registration matches (Rails' `key === lookup_key`: a string, a case-insensitive pattern, a…
- `struct` **TypeMap** — Registrations matched against a lookup key, with an optional parent

### `HashLookupTypeMap<T>`

- `fn` **alias**`(self: &mut Self, key: impl Trait, target: impl Trait)` — `alias_type(type, alias_type)`: looking up `key` is looking up `target` with the same arguments
- `fn` **clear**`(self: &mut Self)` — `clear`
- `fn` **contains_key**`(self: &Self, key: &Key) -> bool` — `key?`
- `fn` **fetch**`(self: &Self, key: impl Trait, args: &[i64], default: impl Trait) -> T` — `fetch(key, *args) { default }`: memoised per key and arguments
- `fn` **lookup**`(self: &Self, key: impl Trait, args: &[i64]) -> T` — `lookup(key, *args)`
- `fn` **new**`() -> Self` — An empty map
- `fn` **register**`(self: &mut Self, key: impl Trait, value: T)` — `register_type(key, value)`
- `fn` **register_with**`(self: &mut Self, key: impl Trait, build: impl Trait)` — `register_type(key) { |key, *args| .. }`

### `Key`

- `variant` **Int** — `1`
- `variant` **Text** — `"varchar"`

### `Matcher`

- `variant` **Contains** — The lookup key contains this text, ignoring case (`/varchar/i`)
- `variant` **Exact** — The lookup key equals this text
- `variant` **Int** — The lookup key is this number
- `variant` **Predicate** — The predicate holds for the lookup key
- `variant` **Range** — The lookup key is a number in this range

### `TypeMap<T>`

- `fn` **alias**`(self: &mut Self, key: Matcher, target: &str)` — `alias_type(key, target)`: a lookup that matches `key` is looked up as `target`, keeping the…
- `fn` **fetch**`(self: &Self, key: &str, default: impl Trait) -> T` — `fetch(key) { default }`: the registration, memoised, else what `default` makes
- `fn` **lookup**`(self: &Self, key: &str) -> T` — `lookup(key)`: the registration, else the default value of `T`
- `fn` **new**`() -> Self` — An empty map
- `fn` **register**`(self: &mut Self, key: Matcher, value: T)` — `register_type(key, value)`
- `fn` **register_with**`(self: &mut Self, key: Matcher, build: impl Trait)` — `register_type(key) { |sql_type| .. }`
- `fn` **with_parent**`(parent: Arc<Self>) -> Self` — An empty map that asks `parent` for what it does not know
## `upsert`

- `struct` **Bulk** — Cardinality: many rows (`Post::upsert_all`); runs in a transaction
- `struct` **Copying** — State: a conflict copies the proposed value into the named columns and no others (`update(cols)`…
- `struct` **Ignoring** — State: a conflict is skipped (`ignore`)
- `struct` **Pending** — State: what a conflict does is not chosen yet
- `struct` **Setting** — State: a conflict runs the given assignments (`set(col, value)`, Rails' `on_duplicate:`)
- `struct` **Single** — Cardinality: one row (`Post::upsert`); runs on any executor and returns an `Option`
- `trait` **Updates** — A conflict that updates
- `struct` **Updating** — State: a conflict updates every column the rows set (`update_all_columns`)
- `struct` **Upsert** — Rows to upsert, from `Post::upsert(row)` / `Post::upsert_all(rows)`
- `struct` **UpsertOn** — An upsert with its conflict target; `S` says what a conflict does
- `fn` **excluded**`(column: C) -> Expr<C::Model, C::Type, C::Null>` — The value an upsert proposed for `column`: `excluded.column`

### `Upsert<M, R>`

- `fn` **on_conflict**`(self: Self, target: C) -> UpsertOn<M, Pending, R>` — The columns of the unique index (or primary key) a conflict is decided by…
- `fn` **on_conflict_expr**`(self: Self, target: X) -> UpsertOn<M, Pending, R>` — The expression of a unique expression index a conflict is decided by…
- `fn` **record_timestamps**`(self: Self, record: bool) -> Self` — Rails' `record_timestamps:` option: set (or leave) the managed timestamps of this upsert whatever…

### `UpsertOn<M, Pending, R>`

- `fn` **ignore**`(self: Self) -> UpsertOn<M, Ignoring, R>` — On a conflict keep the stored row (`DO NOTHING`)

### `UpsertOn<M, S, Bulk>`

- `fn` **returning**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Send the rows and return the rows the database stored, in input order
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Send the rows and return how many were inserted or updated

### `UpsertOn<M, S, R>`

- `fn` **filter**`(self: Self, cond: W) -> Self` — Only update the stored row when the condition holds (`DO UPDATE … WHERE`); it may read the stored…
- `fn` **record_timestamps**`(self: Self, record: bool) -> Self` — Rails' `record_timestamps:` option; see [`Upsert::record_timestamps`]
- `fn` **set**`(self: Self, column: C, value: V) -> UpsertOn<M, Setting, R>` — On a conflict set `column` to a value, `None` (NULL) or an expression, which may read the stored…
- `fn` **target_where**`(self: Self, cond: W) -> Self` — The predicate of a partial unique index: the conflict only applies to rows it holds for (…
- `fn` **target_where_sql**`(self: Self, predicate: &str) -> Self` — `target_where` as the SQL text of the index's own predicate, for a partial index whose predicate…
- `fn` **update**`(self: Self, columns: C) -> UpsertOn<M, Copying, R>` — On a conflict set these columns to the proposed values (`col = excluded.col`) and no others (Rails…
- `fn` **update_all_columns**`(self: Self) -> UpsertOn<M, Updating, R>` — On a conflict set every column the rows set to its proposed value, except the conflict target, the…

### `UpsertOn<M, S, Single>`

- `fn` **returning**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>` — Send the row and return it as stored, or `None` when a conflict skipped it (`ignore`, or a `filter`…
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>` — Send the row and return how many rows were inserted or updated (0 or 1)
## `validate`

- `trait` **Blank** — What Rails calls `blank?`
- `trait` **ChildCheck** — Anything that checks an owner's children against the relation's rules
- `struct` **Children** — The children of an owner, tied to the relation they belong to: `Owner::pets.holding(&pets)`
- `trait` **Comparable** — A value `comparison` can hold against a bound of type `B`
- `enum` **Context** — The two contexts every model has
- `struct` **ContextName** — The name of a validation context, as it travels from an owner to its associated records
- `enum` **DecimalInput** — What a decimal transient (`#[transient(decimal(precision = p, scale = s))]`) takes on assignment: a…
- `trait` **EachValidator** — What `#[validate(with = v)]` takes (Rails `ActiveModel::EachValidator`): a validator for one…
- `trait` **Holding** — `owner.holding(children)`: the relation's children, to check with `ValidationErrors::children` or…
- `struct` **MessageData**` { attribute: String, value: Option<Value> }` — What a `message = |record, data| ..` function is told about the failure (Rails passes `model:`…
- `trait` **ModelValidator** — What `#[model(validate = f)]` and `#[model(validate(with = v))]` take (Rails `validates_with`): a…
- `enum` **Number** — A number as `numericality` compares it: exact, so `0.1` is one tenth
- `trait` **Numeric** — A value `numericality` can read as a number
- `struct` **RuleInfo**` { column: &str, rule: &str, options: &[(&str, &str)] }` — One declared `#[validate(..)]` rule (Rails `Model.validators`)
- `trait` **Valid** — A record or create shape that can say whether it is valid: what an association's children are
- `trait` **ValidationContext** — A validation context (Rails `on:`): when a rule runs
- `trait` **ValidationContexts** — One context, or a list of them (Rails `on: :publish`, `on: [:publish, :archive]`)
- `struct` **Validator** — What a model-level validator (`#[model(validate = f)]`) sees: the record as the write leaves it…
- `fn` **absence**`(value: Option<&T>) -> Option<ErrorKind>` — `absence`: NULL or blank
- `fn` **acceptance**`(value: Option<&T>) -> Option<ErrorKind>` — `acceptance` (Rails `validates_acceptance_of`): NULL, `true` or `"1"`
- `fn` **email**`(value: Option<&str>) -> Option<ErrorKind>` — `email`: one `@`, a non-empty local part without spaces, and a dotted domain whose labels are not…
- `fn` **enum_label**`(label: Option<&str>) -> Result<Option<E>, ErrorKind>` — Rails' `enum :x, .., validate: true`: text naming no variant is an `inclusion` error on the column…
- `fn` **exclusion**`(value: Option<&T>, list: &L) -> Option<ErrorKind>` — `exclusion(list)`: the value is not one of the list, or of the range
- `fn` **format**`(value: Option<&T>, ok: _) -> Option<ErrorKind>` — `format(predicate)`: the typed predicate says whether the value is well formed
- `fn` **inclusion**`(value: Option<&T>, list: &L) -> Option<ErrorKind>` — `inclusion(list)`: the value is one of the list, or of the range
- `fn` **numericality**`(value: Option<&T>) -> Option<ErrorKind>` — `numericality`: the value is a number
- `fn` **presence**`(value: Option<&T>) -> Option<ErrorKind>` — `presence`: not NULL, not blank
- `fn` **range**`(value: Option<&T>, min: Option<&T>, max: Option<&T>) -> Option<ErrorKind>` — `range(min, max)` on any ordered value
- `fn` **url**`(value: Option<&str>) -> Option<ErrorKind>` — `url`: an `http` or `https` URL with a host
- `fn` **uuid**`(value: Option<&str>) -> Option<ErrorKind>` — `uuid`: the canonical 8-4-4-4-12 hexadecimal text

### `Children<R, T>`

- `fn` **message**`(self: Self, text: impl Trait) -> Self` — `validates_associated .., message: ".."`: the text filed under the relation
- `fn` **on**`(self: Self, context: impl Trait) -> Self` — `validates_associated .., on: :context`: the check runs only when the owner is validated in this…

### `Comparable`

- `fn` **compare**`(self: &Self, bound: &B) -> Option<Ordering>` — The order of the two, or `None` when they have none

### `Context`

- `variant` **Create** — An insert (`on: :create`)
- `variant` **None** — Neither: a rule with `on` does not run
- `variant` **Update** — An update of a stored row (`on: :update`)

### `DecimalInput`

- `variant` **Float** — A `Float`
- `variant` **Nil** — `nil`: the attribute is nil
- `variant` **Number** — A `BigDecimal` or an integer
- `variant` **Text** — A `String`: blank is nil, otherwise Ruby's `String#to_d` prefix parse

### `EachValidator`

- `fn` **validate_each**`(self: &Self, record: &Validator<M>, attribute: &str, value: Option<&T>)` — Check one attribute of the record

### `Holding`

- `fn` **holding**`(self: Self, items: &[T]) -> Children<Self, T>` — The children this owner holds through the relation

### `ModelValidator`

- `fn` **validate**`(self: &Self, validator: &Validator<M>)` — Check the record, filing what is wrong with [`Validator::error`] and its siblings

### `Number`

- `variant` **Decimal** — A number with a fraction, or a whole one of a decimal type
- `variant` **Float** — A number `Decimal` cannot hold: an infinity, or a very large or very small float
- `variant` **Integer** — A whole number

### `Numeric`

- `fn` **is_integer**`(self: &Self) -> bool` — Whether it is written as an integer, for `only_integer`
- `fn` **number**`(self: &Self) -> Option<Number>` — The number, or `None` when the value is not one (`not_a_number`)
- `fn` **text**`(self: &Self) -> Option<&str>` — The text of a value that holds text, whatever it says; `only_numeric` refuses it

### `RuleInfo`

- `fn` **option**`(self: &Self, name: &str) -> Option<&str>` — One option as written (Rails `validator.options[:minimum]`): `Some("10")`, `"true"` for an option…

### `Valid`

- `fn` **check**`(self: &Self) -> Result<(), ValidationErrors>` — Rails `valid?`: the failures of the record's own rules
- `fn` **check_in**`(self: &Self, context: Option<ContextName>) -> Result<(), ValidationErrors>` — `check` in the custom context `name` (Rails `valid?(:name)`); the default ignores it, as a…

### `ValidationContext`

- `fn` **context_name**`(self: Self) -> ContextName` — The context's name (`create`, `update`, or the name a rule gave with `on = name`): what travels…
- `fn` **mask**`(self: Self) -> u64` — The context as a bit of a set

### `ValidationContexts`

- `fn` **masks**`(self: &Self) -> u64` — The contexts as a set of bits

### `Validator<M>`

- `fn` **absence**`(self: &Self, column: C)` — Rails' `validates_absence_of :column` on the record
- `fn` **add**`(self: &Self, attribute: &str, kind: ErrorKind)` — `errors.add(attribute, :kind)` for an attribute given by name, as an [`EachValidator`] gets it
- `fn` **add_message**`(self: &Self, attribute: &str, message: impl Trait)` — `errors.add(attribute, "message")` for an attribute given by name
- `fn` **add_with**`(self: &Self, attribute: &str, kind: ErrorKind, message: impl Trait)` — `errors.add(attribute, :kind, message: "message")` for an attribute given by name (`"base"` for the…
- `fn` **base**`(self: &Self, message: impl Trait)` — `errors.add(:base, "message")`: not about one column
- `fn` **changed**`(self: &Self, column: C) -> bool` — Whether this write sets the column (Rails `attribute_changed?` for a create or a changeset)
- `fn` **error**`(self: &Self, column: C, message: impl Trait)` — `errors.add(:column, "message")`
- `fn` **error_kind**`(self: &Self, column: C, kind: ErrorKind)` — `errors.add(:column, :kind)` with the kind's default message (`ErrorKind::Taken`, ..)
- `fn` **get**`(self: &Self, _column: C) -> Option<C::Type>` — What the record holds in the column after this write: the value the write sets, else the stored one
- `fn` **length**`(self: &Self, column: C, range: impl Trait)` — Rails' `validates_length_of :column, in: range` on the record…
- `fn` **new_record**`(self: &Self) -> bool` — Whether the record is being created
- `fn` **owner**`(self: &Self) -> Option<&O>` — The record an association makes this one for (Rails' `inverse_of`: `car` in a bulb's validator…
- `fn` **persisted**`(self: &Self) -> bool` — Whether the record has a row (Rails `persisted?`): an update, not a create
- `fn` **presence**`(self: &Self, column: C)` — Rails' `validates_presence_of :column` on the record: `blank` when the column is NULL or blank
- `fn` **record**`(self: &Self) -> Option<&M>` — The stored row an update applies to; `None` while creating
- `fn` **validates_each**`(self: &Self, column: C, validator: &impl Trait)` — Run a validator of one attribute on a column (Rails' `validates_each`), as `#[validate(with = v)]`…
- `fn` **validates_with**`(self: &Self, validator: &impl Trait)` — Run a shared validator from within another one (Rails' `validates_with` in a `validate` method)
## `write`

- `struct` **BelongsToOf** — What `record.assoc(Rel)` answers for a `belongs_to`
- `struct` **Built** — A create shape with the association's key already set: `.create().on(&db)` inserts it
- `trait` **ChangeRow** — The `PostChanges` struct `#[model]` generates: the columns an update sets, for `Record::update`
- `trait` **ChangeSet** — A model's changeset type: a [`Changes`] behind a newtype that carries the column setters
- `trait` **ChangeSetMany** — The changeset of every row a query matches (`PostChangeset<ManyRows>`)
- `trait` **ChangeSetOne** — The changeset of one stored record (`PostChangeset<OneRow>`)
- `trait` **CounterReset** — The counters to reset from a count of related rows: `()` (none), a has-many relation that names its…
- `enum` **Dependent** — What a `dependent` option does to the rows that depend on a deleted record
- `struct` **HabtmOf** — What `record.assoc(Rel)` answers for a `has_and_belongs_to_many`: a collection whose join table has…
- `struct` **HasManyOf** — What `record.assoc(Rel)` answers for a `has_many` over one link
- `struct` **HasOneOf** — What `record.assoc(Rel)` answers for a `has_one` over one link
- `struct` **InsertMany** — A bulk insert, from `Post::insert_all(rows)`: the rows go out in as few statements as the bind…
- `struct` **LoadedTarget**` { stored: Vec<(T, bool)>, built: Vec<Attached<T>>, held: usize }` — What [`Graph::load_target`] answers: the stored rows (with whether the graph marks each for…
- `struct` **ManyRows** — Changeset target: every row matching a query
- `struct` **Nested** — The nested attributes of one relation, attached to a graph
- `trait` **NewRecord** — A finished create shape — every required column set — as one row of [`InsertMany`]
- `trait` **NewRow**
- `struct` **OneRow** — Changeset target: one stored record
- `trait` **Parent** — A `belongs_to` relation (emitted by `#[model]`)
- `trait` **Pending** — Something that can be attached to a graph as a record of `T`: a create shape, a nested [`Graph`], a…
- `struct` **ScopedGraph** — A query whose new rows are saved with nested attributes (Rails…
- `struct` **ScopedMany** — A `has_many` proxy narrowed by a scope (`post.comments.where(..)`): it still knows the association…
- `struct` **Stamps** — The timestamps `update_columns_touching` writes: Rails' `touch:` option
- `enum` **TargetMember** — A member of a collection's target: a stored row, or a new record built into it
- `struct` **Through** — A `has_many … through` attachment: the target is saved like a `has_many` child, then one join row…
- `struct` **ThroughManyOf** — What `record.assoc(Rel)` answers for a `has_many … through` over one plain link
- `struct` **ThroughOneOf** — What `record.assoc(Rel)` answers for a `has_one … through` over one plain link
- `struct` **Unsaved** — An unsaved record: one value per column of `M`, in column order
- `fn` **run_dependent_async**`(source: &R::Source, db: &E) -> Result<()>` — `dependent: :destroy_async` (Rails `DestroyAssociationAsyncJob`): the owner's children are not…
- `fn` **run_dependent_async_ensuring**`(source: &R::Source, db: &E, ensuring: _) -> Result<()>` — `dependent: :destroy_async, ensuring_owner_was: :method`: like [`run_dependent_async`], but an…

### `BelongsToOf<R>`

- `fn` **build**`(self: &Self, new: N) -> Built<R::Target>` — `comment.build_post(..)`: a create shape for the target
- `fn` **build_on**`(self: &Self, new: N, db: &E) -> Result<Built<R::Target>>` — `build` that reports the use of a deprecated association (`build_deprecated_car`); `db` only…
- `fn` **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Source::Write>>` — `comment.post = nil; comment.save`: clear the foreign key (an optional `belongs_to` only)
- `fn` **create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Source::Write>>` — `comment.create_post(..)`: insert `new`, point the owner at it and save the owner
- `fn` **reload**`(self: &Self) -> Run<impl Trait, AnyExec>` — `comment.reload_post`: the owner's current target, read again (`None` when the key is null or…
- `fn` **reset**`(self: &Self, db: &E) -> Result<()>` — `comment.reset_post`: forget the cached target
- `fn` **set**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Source::Write>>` — `comment.post = post; comment.save`: set the foreign key to `target`'s key and save the owner, with…
- `fn` **set_saved**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Source::Write>>` — `set`, and the result also says what the write changed (Rails `saved_changes`…

### `Built<M>`

- `fn` **create**`(self: Self) -> Run<impl Trait, PrimaryOnly<M::Write>>` — Insert the row and return it as stored
- `fn` **get**`(self: &Self, column: C) -> Option<C::Type>` — The value the unsaved row holds for the column (Rails reading an attribute of a record from `new`)…
- `fn` **owner**`(self: &Self) -> Option<&O>` — The record this one is built for (Rails' `inverse_of`: `car.bulbs.build.car`): `O` is its model
- `fn` **read**`(self: &Self, column: C) -> Option<C::Type>` — The value the unsaved row reads for the column, as Rails reads an attribute of a record from `new`…
- `fn` **to_key**`(self: &Self) -> Option<Vec<Bind>>` — Rails `to_key` of a record from `new`: `None` until a key column is set; a part of a composite key…
- `fn` **to_param**`(self: &Self) -> Option<String>` — Rails `to_param` of a record from `new`: `None` until every key column is set
- `fn` **validate**`(self: &Self) -> Result<(), ValidationErrors>` — Whether the unsaved row passes the model's `#[validate]` rules (Rails `valid?` on a new record)…

### `ChangeSet`

- `fn` **no_touch**`(self: Self) -> Self` — Do not move `updated_at` (nor touch the parents) with this write (Rails `save(touch: false)`)
- `fn` **within**`(self: Self, scoped: &Scoped<Self::Model, S, L>) -> Self` — Add the scope of a `Scoped` made with `scoping_all_queries` to this write's `WHERE` (Rails…

### `ChangeSetMany`

- `fn` **add**`(self: Self, column: C, by: i64) -> Result<Self>` — Move a counter column of every row the query names by `by`, a NULL counted as 0 (Rails…
- `fn` **keep_version**`(self: Self) -> Self` — Leave the lock version where it is in this `update_all`: Rails' string form (…
- `fn` **rekey_with**`(self: Self, expr: X) -> Self` — `SET key = <expr>` on every row of the query (Rails `update_all("id = id + 1")`): a single-column…
- `fn` **touch**`(self: Self) -> Self` — Also stamp every `#[timestamp(updated)]` column in this `update_all` (Rails `update_all(..)` with…
- `fn` **touch_all**`(self: Self, time: Option<Timestamp>) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>` — `touch_all`: the managed `updated_at` columns to `time` or the clock, in one `UPDATE … WHERE`
- `fn` **touch_all_columns**`(self: Self, columns: C, time: Option<Timestamp>) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>` — `touch_all(:created_at, time:)`: the named timestamp columns too
- `fn` **update_all**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>` — One `UPDATE … WHERE`; returns the number of rows written

### `ChangeSetOne`


#### `trait ChangeSetOne`

- **assign**`(self: Self, column: C, input: impl Trait) -> Result<Self>`
- **assign_composed_parts**`(self: Self, pairs: impl Trait) -> Result<Self>`
- **assign_parts**`(self: Self, column: C, pairs: impl Trait) -> Result<Self>`
- **assign_validated**`(self: Self, column: C, input: impl Trait) -> Result<Self>`
- **association_changed**`(self: &Self, relation: R) -> bool`
- **association_changed_on**`(self: &Self, relation: R, db: &E) -> Result<bool>`
- **attribute**`(self: &Self, column: C) -> Option<C::Type>`
- **attribute_change**`(self: &Self, column: C) -> Option<(Option<C::Type>, Option<C::Type>)>`
- **attribute_change_key**`(self: &Self, key: Key<Self::Model, T, V, A>) -> Option<(V, V)>`
- **attribute_was**`(self: &Self, column: C) -> Option<C::Type>`
- **attribute_was_key**`(self: &Self, key: Key<Self::Model, T, V, A>) -> Option<V>`
- **before_type_cast**`(self: &Self, column: C) -> AttributeInput`
- **came_from_user**`(self: &Self, column: C) -> bool`
- **cascade**`(self: Self, relation: R) -> Self`
- **changed**`(self: &Self) -> Vec<ColumnRef<Self::Model>>`
- **changes**`(self: &Self) -> Vec<AttributeChange<Self::Model>>`
- **clear_change**`(self: Self, column: C) -> Self`
- **clear_changes**`(self: Self) -> Self`
- **composed**`(self: &Self) -> Option<V>`
- **has_changes_to_save**`(self: &Self) -> bool`
- **hash_passwords**`(self: Self) -> impl Trait`
- **morph_changed**`(self: &Self, field: P) -> bool`
- **predicate**`(self: &Self, column: C) -> bool`
- **present**`(self: &Self, column: C) -> bool`
- **rekey**`(self: Self, key: impl Trait) -> Self`
- **restore**`(self: Self, column: C) -> Self`
- **restore_all**`(self: Self) -> Self`
- **skip_validation**`(self: Self) -> Self`
- **touch_saved**`(self: &Self) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>`
- **unsaved**`(self: &Self) -> Option<Self::Model>`
- **update**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>`
- **update_cascading**`(self: Self, relation: R, children: I) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>`
- **update_columns**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>`
- **update_columns_touching**`(self: Self, stamps: Stamps<Self::Model>) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>`
- **update_in_hook**`(self: Self) -> Run<impl Trait, AnyExec>`
- **update_saved**`(self: Self) -> Run<impl Trait, PrimaryOnly<Self::Model::Write>>`
- **validate**`(self: &Self) -> Result<(), ValidationErrors>`
- **will_change**`(self: Self, column: C) -> Self`
- **will_save_change_to**`(self: &Self, column: C) -> bool`
- **will_save_change_to_key**`(self: &Self, key: Key<Self::Model, T, V, A>) -> bool`

### `Dependent`

- `variant` **Delete** — Delete each row through the typed delete path (hooks and their dependents run)
- `variant` **DeleteAll** — One `DELETE` of every row
- `variant` **DestroyAsync** — The children are destroyed after the owner's transaction commits, by a job the pool's…
- `variant` **Nullify** — One `UPDATE` setting the foreign key to `NULL`
- `variant` **Restrict** — `Error::ForeignKeyViolation` when a row depends on the record
- `variant` **RestrictWithError** — `Error::Validation` with a `base` error naming the dependents (Rails `restrict_with_error`); the…
- `variant` **RestrictWithException** — `Error::DeleteRestricted` when a row depends on the record (Rails `restrict_with_exception`…

### `HabtmOf<R>`


#### `impl where R: Habtm, R::Target: Keyed + Writable`

- **build_added**`(self: &Self, new: N) -> Result<Built<R::Target>>`
- **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete_all_of**`(self: &Self, targets: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete_ids**`(self: &Self, keys: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **find_or_create_by**`(self: &Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **first_or_create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **push**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **push_all**`(self: &Self, targets: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **replace**`(self: &Self, targets: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **set_ids**`(self: &Self, ids: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`

#### `impl where R: Relation`

- **owner**`(self: &Self) -> &R::Source`
- **proxy_association**`(self: &Self) -> Self`

#### `impl where R: Relation, R::Target: Keyed`

- **any**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **collection**`(self: &Self) -> Collection<R>`
- **contains**`(self: &Self, child: &R::Target) -> Run<impl Trait, AnyExec>`
- **has_none**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **ids**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **is_empty**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **load**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **query**`(self: &Self) -> Query<R::Target>`
- **size**`(self: &Self) -> Run<impl Trait, AnyExec>`

### `HasManyOf<R>`


#### `impl where R: Owns, R::Source: Keyed + Writable, R::Target: Keyed + Writable`

- **build**`(self: &Self, new: N) -> Built<R::Target>`
- **build_added**`(self: &Self, new: N) -> Result<Built<R::Target>>`
- **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **create_all**`(self: &Self, rows: I) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete**`(self: &Self, child: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete_all**`(self: &Self, how: Dependent) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete_ids**`(self: &Self, keys: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete_many**`(self: &Self, children: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **destroy**`(self: &Self, child: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **destroy_all**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **destroy_ids**`(self: &Self, keys: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **destroy_many**`(self: &Self, children: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **find_or_create_by**`(self: &Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **first_or_create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **insert_all**`(self: &Self, rows: I) -> InsertMany<R::Target>`
- **push**`(self: &Self, child: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **replace**`(self: &Self, children: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **replace_over**`(self: &Self, held: &[R::Target], children: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **replace_with**`(self: &Self, children: &[R::Target], new: I) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **set_ids**`(self: &Self, ids: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **upsert_all**`(self: &Self, rows: I) -> Upsert<R::Target, Bulk>`

#### `impl where R: Relation`

- **owner**`(self: &Self) -> &R::Source`
- **proxy_association**`(self: &Self) -> Self`

#### `impl where R: Relation, R::Target: Keyed`

- **any**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **collection**`(self: &Self) -> Collection<R>`
- **contains**`(self: &Self, child: &R::Target) -> Run<impl Trait, AnyExec>`
- **has_none**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **ids**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **is_empty**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **load**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **query**`(self: &Self) -> Query<R::Target>`
- **scoped**`(self: Self, narrow: impl Trait) -> ScopedMany<R>`
- **size**`(self: &Self) -> Run<impl Trait, AnyExec>`

### `HasOneOf<R>`

- `fn` **build**`(self: &Self, new: N) -> Built<R::Target>` — A create shape with this owner's key set; nothing is written and the current target stays
- `fn` **build_on**`(self: &Self, new: N, db: &E) -> Result<Built<R::Target>>` — `build` that reports the use of a deprecated association (`build_account` on a `deprecated: true`…
- `fn` **build_replacing**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — `build` that first takes the stored target out as `dependent` says, what Rails' `build_account`…
- `fn` **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — `firm.account = nil`: the current target leaves as `dependent` says
- `fn` **clear_over**`(self: &Self, held: Option<&R::Target>) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — `clear` for an owner that already holds its target (`firm.account` loaded): `held` is that target…
- `fn` **create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — Insert the new target (`create_account`), then take the old one out as `dependent` says, as Rails…
- `fn` **reload**`(self: &Self) -> Run<impl Trait, AnyExec>` — `firm.reload_account`: the owner's current target, read again (`None` when it has none)
- `fn` **reset**`(self: &Self, db: &E) -> Result<()>` — `firm.reset_account`: forget the cached target
- `fn` **set**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — Make `target` this owner's one (`firm.account = account`): the current target, when it is another…
- `fn` **set_counted**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — `set` that also answers the owner as Rails holds it afterwards: the count columns the target's…
- `fn` **set_new**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — Assign a new, unsaved target (`firm.account = Account.new(..)`): the current target leaves as…
- `fn` **set_over**`(self: &Self, held: Option<&R::Target>, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — `set` for an owner that already holds its target (`firm.account` loaded): `held` is that target…
- `fn` **set_tracked**`(self: &Self, target: &mut Tracked<R::Target>) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — `pirate.ship = ship` for a `ship` changed in place (Rails saves the dirty record with the…

### `InsertMany<M>`

- `fn` **insert**`(self: Self) -> Self` — Rails `insert` (one row) rather than `insert_all`: the statement is named `Book Insert` in logs and…
- `fn` **new**`(rows: R) -> Self` — A bulk insert of `rows` (anything that is a [`NewRow`] of `M`: create shapes or whole records)
- `fn` **on_conflict_ignore**`(self: Self) -> Self` — Skip the rows that would break a unique constraint (`ON CONFLICT DO NOTHING`) instead of failing…
- `fn` **record_timestamps**`(self: Self, record: bool) -> Self` — Rails' `record_timestamps:` option: stamp (or do not stamp) the managed timestamps of these rows…
- `fn` **returning**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Insert the rows and return them as the database stored them, in input order (rows skipped by…
- `fn` **returning_keys**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Insert the rows and return their keys, in input order (rows skipped by `on_conflict_ignore` are…
- `fn` **returning_with**`(self: Self, projection: P) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Insert the rows and return expressions over what was stored, in input order (…
- `fn` **run**`(self: Self) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Insert the rows and return how many were inserted

### `LoadedTarget<T>`

- `fn` **is_empty**`(self: &Self) -> bool` — Whether the target holds none
- `fn` **len**`(self: &Self) -> usize` — How many records the target holds (`to_a.size`)

### `NewRow`

- `fn` **unsaved**`(self: Self, db: &E) -> impl Trait` — The record `Model.new(..)` is in Rails, held as a value: every column as the shape sets it, else…

### `ScopedGraph<M, S, K>`

- `fn` **create**`(self: Self, new: N) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — Insert a row: `new`'s values over the query's scope, then the nested entries, in one transaction…
- `fn` **filter**`(self: Self, condition: C) -> Self` — Keep the rows matching a condition: the query's scope, as for `Query::filter`
- `fn` **find_or_create_by**`(self: Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<MultiStatement>>` — The first row matching `condition`, else the row `new` creates with the nested entries; `true` when…
- `fn` **nested**`(self: Self, relation: R, params: N) -> ScopedGraph<M, S, (Nested<R>, K)>` — Nested attributes for one more relation (Rails calling `create_with` again)

### `ScopedMany<R>`

- `fn` **into_query**`(self: Self) -> Query<R::Target>` — The narrowed query
- `fn` **proxy_association**`(self: &Self) -> HasManyOf<R>` — Rails `proxy_association`: the association this scope came from

### `Stamps<M>`

- `fn` **and**`(self: Self, columns: C) -> Self` — `touch: :written_on`: these timestamp columns as well
- `fn` **at**`(time: Timestamp) -> Self` — `touch: { time: .. }`: this time instead of the clock's
- `fn` **now**`() -> Self` — `touch: true`: the clock's time in every `updated_at` column

### `TargetMember`

- `variant` **Built** — A record built into the target and not saved
- `variant` **Stored** — A row the database has

### `ThroughManyOf<R>`


#### `impl where R: Relation`

- **owner**`(self: &Self) -> &R::Source`
- **proxy_association**`(self: &Self) -> Self`

#### `impl where R: Relation, R::Target: Keyed`

- **any**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **collection**`(self: &Self) -> Collection<R>`
- **contains**`(self: &Self, child: &R::Target) -> Run<impl Trait, AnyExec>`
- **has_none**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **ids**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **is_empty**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **load**`(self: &Self) -> Run<impl Trait, AnyExec>`
- **query**`(self: &Self) -> Query<R::Target>`
- **size**`(self: &Self) -> Run<impl Trait, AnyExec>`

#### `impl where R: ThroughJoin, R::Source: Keyed, R::Target: Keyed + Writable, R::Join: Keyed`

- **build_through**`(self: &Self, new: N) -> Run<impl Trait, AnyExec>`

#### `impl where R: ThroughJoin, R::Via: ThroughSource, R::Source: Keyed + Writable, R::Target: Keyed + Writable`

- **build_added**`(self: &Self, new: N) -> Result<Built<R::Target>>`
- **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **create_with**`(self: &Self, new: N, join: J) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **delete**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **delete_all**`(self: &Self, how: Dependent) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **delete_ids**`(self: &Self, keys: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **destroy**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **destroy_all**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **discard_built**`(self: &Self, built: &Built<R::Target>) -> Result<()>`
- **find_or_create_by**`(self: &Self, condition: C, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **first_or_create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>`
- **push**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **push_all**`(self: &Self, targets: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **push_with**`(self: &Self, target: &R::Target, join: N) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **replace**`(self: &Self, targets: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **replace_over**`(self: &Self, held: &[R::Target], targets: &[R::Target]) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **set_ids**`(self: &Self, ids: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`
- **set_ids_by**`(self: &Self, column: C, ids: impl Trait) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>`

### `ThroughOneOf<R>`

- `fn` **clear**`(self: &Self) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>` — `member.club = nil`: the join row is destroyed (Rails)
- `fn` **create**`(self: &Self, new: N) -> Run<impl Trait, PrimaryOnly<R::Target::Write>>` — Insert the target, then link it (`member.create_club(..)`)
- `fn` **reload**`(self: &Self) -> Run<impl Trait, AnyExec>` — `member.reload_club`: the owner's current target through its join row, read again
- `fn` **set**`(self: &Self, target: &R::Target) -> Run<impl Trait, PrimaryOnly<R::Join::Write>>` — Point the owner's join row at `target` (`member.club = club`): an existing join row is updated (so…

### `Unsaved<M>`

- `fn` **attribute_inspect**`(self: &Self, _column: C) -> String` — Rails' `attribute_for_inspect(:name)` of the new record (see [`Model::attribute_inspect`])
- `fn` **attributes**`(self: &Self) -> Vec<(&str, Bind)>` — Rails `attributes`: every column and its value, in column order (`NULL` for a column nothing set)
- `fn` **becomes**`(self: &Self) -> Unsaved<T>` — Rails `becomes` of a new record: the same values read as another model over the same table
- `fn` **change_in_place**`(self: &mut Self, column: C, change: impl Trait)` — Change the value of a column in place (Rails `topic.content["beer"] = ..` of a serialized…
- `fn` **changed**`(self: &Self) -> Vec<ColumnRef<M>>` — The columns that hold a value other than the table's default (Rails `changed` of a new record)
- `fn` **default_before_type_cast**`(self: &Self, _column: C) -> Option<&str>` — The table's default for `column` as the schema writes it (`"2.78"` for a decimal), when the new…
- `fn` **errors**`(self: &Self) -> ValidationErrors` — Rails `errors`: what the last `validate` found, none before it
- `fn` **full_inspect**`(self: &Self) -> String` — Rails' `full_inspect`: every column, whatever `attributes_for_inspect` lists
- `fn` **get**`(self: &Self, _column: C) -> Option<C::Type>` — The value the new record holds for `column` (Rails `record.attribute` on a new record): what the…
- `fn` **has_attribute**`(self: &Self, name: &str) -> bool` — Rails `has_attribute?` of the record: a column or a `#[transient]` attribute it holds, or an…
- `fn` **inspect**`(self: &Self) -> String` — Rails' `inspect` of the new record: `#<Topic id: nil, title: nil, ..>` (see [`crate::inspect`])
- `fn` **into_build**`(self: Self) -> Build<M>` — The new record as a builder of what it holds beyond the table's defaults, to save it…
- `fn` **is_strict_loading**`(self: &Self) -> bool` — Rails `strict_loading?` of a new record: what the model declares…
- `fn` **is_strict_loading_all**`(self: &Self) -> bool` — Rails `strict_loading_all?` of a new record: the model's mode is `:all`, the default
- `fn` **is_strict_loading_n_plus_one_only**`(self: &Self) -> bool` — Rails `strict_loading_n_plus_one_only?` of a new record: the model declares…
- `fn` **pretty_print**`(self: &Self) -> String` — Ruby's `PP.pp` of the new record (see [`Model::pretty_print`])
- `fn` **primary_key_values_present**`(self: &Self) -> bool` — Rails `primary_key_values_present?`: every part of the key is set (`Topic.new(id: 1)`, not…
- `fn` **set**`(self: &mut Self, key: K, value: V)` — Set a column of the new record (Rails `topic.title = ..`), as `Build::set` does
- `fn` **validate**`(self: &mut Self) -> bool` — Rails `valid?` of the new record: the model's rules over its values (those that need no query)
## `write::callbacks`

- `struct` **Chain** — The callbacks of one model, built once by `Callbacks::callbacks`
- `struct` **Pending** — Children a `before_save_with_children` / `before_create_with_children` callback built for the…
- `struct` **SavedChanges** — What the last write changed (Rails `saved_changes`, `saved_change_to_<attr>?`…
- `enum` **Yield** — What an around callback's before half decides (`around_*_or_skip`): `Run` yields to the rest of the…

### `Chain<M>`


#### `impl where M: Model`

- **after_build**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_commit**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_commit_on**`(self: &mut Self, on: &[Op], callback: impl Trait) -> &mut Self`
- **after_commit_prepend**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_create**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_create_changes**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_destroy**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_find**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_find_with**`(self: &mut Self, _inverse: I, callback: impl Trait) -> &mut Self`
- **after_initialize**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_initialize_with**`(self: &mut Self, _inverse: I, callback: impl Trait) -> &mut Self`
- **after_rollback**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_rollback_on**`(self: &mut Self, on: &[Op], callback: impl Trait) -> &mut Self`
- **after_save**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_save_changes**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_touch**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_update**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_update_changes**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_validation**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **after_validation_except_on**`(self: &mut Self, contexts: impl Trait, callback: impl Trait) -> &mut Self`
- **after_validation_on**`(self: &mut Self, contexts: impl Trait, callback: impl Trait) -> &mut Self`
- **around_create**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_create_or_skip**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_destroy**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_destroy_or_skip**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_save**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_save_or_skip**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_update**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **around_update_or_skip**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **autosave**`(self: &mut Self, _relation: R) -> &mut Self`
- **before_commit**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_commit_on**`(self: &mut Self, on: &[Op], callback: impl Trait) -> &mut Self`
- **before_create**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_create_with_children**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_destroy**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_destroy_by**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_save**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_save_with_children**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_update**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_validation**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **before_validation_except_on**`(self: &mut Self, contexts: impl Trait, callback: impl Trait) -> &mut Self`
- **before_validation_on**`(self: &mut Self, contexts: impl Trait, callback: impl Trait) -> &mut Self`
- **commit_in_definition_order**`(self: &mut Self) -> &mut Self`
- **commit_in_reverse_order**`(self: &mut Self) -> &mut Self`
- **dependents**`(self: &mut Self) -> &mut Self`
- **destroy_hooks_before_dependents**`(self: &mut Self) -> &mut Self`
- **inherit**`(self: &mut Self) -> &mut Self`
- **name**`(self: &mut Self, point: Point, name: &str) -> &mut Self`
- **new**`() -> Self`
- **prepend**`(self: &mut Self, register: impl Trait) -> &mut Self`
- **skip_callback**`(self: &mut Self, point: Point, name: &str) -> &mut Self`
- **try_after_commit**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **try_after_rollback**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **try_before_commit**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **validate**`(self: &mut Self, callback: impl Trait) -> &mut Self`
- **validate_except_on**`(self: &mut Self, contexts: impl Trait, callback: impl Trait) -> &mut Self`
- **validate_on**`(self: &mut Self, contexts: impl Trait, callback: impl Trait) -> &mut Self`

### `Pending<M>`

- `fn` **build**`(self: &mut Self, _relation: R, child: G)` — Build a record of a `has_many` (Rails `audit_logs.build message: ".."`)
- `fn` **build_one**`(self: &mut Self, _relation: R, child: G)` — Build the record of a `has_one`
- `fn` **is_empty**`(self: &Self) -> bool` — Whether nothing is waiting
- `fn` **len**`(self: &Self) -> usize` — How many records are waiting to be inserted

### `SavedChanges<M>`

- `fn` **any**`(self: &Self) -> bool` — Rails `saved_changes?`: the write changed anything
- `fn` **before**`(self: &Self, _column: C) -> Option<C::Type>` — Rails `attribute_before_last_save`: the value the column held before the write
- `fn` **change**`(self: &Self, _column: C) -> Option<(Option<C::Type>, Option<C::Type>)>` — Rails `saved_change_to_<attr>`: the value before and after, when the write changed it
- `fn` **changed**`(self: &Self, _column: C) -> bool` — Rails `saved_change_to_<attr>?`: the last write changed the column
- `fn` **columns**`(self: &Self) -> Vec<&str>` — Rails `saved_changes.keys`: the columns the write changed, in column order
- `fn` **created**`(self: &Self) -> bool` — Whether the write is a create (every set column is a change from nil)

### `Yield`

- `variant` **Run** — Go on; the after half runs once the write is done
- `variant` **Skip** — Do not yield; the after half still runs, with no row
## `write::dirty`

- `struct` **AttributeChange** — One column that differs: the value it held and the value it holds (or will hold)
- `struct` **ColumnRef** — One column of model `M`, as a changeset or a save reports it
- `struct` **Key** — A field of a `Json<T>` (or `hstore`, see [`Key::hstore`]) document column, as a typed projection…
- `enum` **Reads** — A [`Key`] that is read only
- `struct` **Saved** — A record just written by `update_saved`, with what that write changed (Rails `saved_changes`)
- `enum` **Writes** — A [`Key`] that can be set

### `AttributeChange<M>`

- `fn` **column**`(self: &Self) -> ColumnRef<M>` — The column
- `fn` **known**`(self: &Self) -> bool` — Whether the new value is known (it is not when an expression sets it)
- `fn` **now**`(self: &Self, _column: C) -> Option<C::Type>` — The value after, when this change is of column `C`; `None` for NULL, an expression or another column
- `fn` **was**`(self: &Self, _column: C) -> Option<C::Type>` — The value before, when this change is of column `C`; `None` for NULL or another column

### `ColumnRef<M>`

- `fn` **is**`(self: &Self, _column: C) -> bool` — Whether this is the column `C`
- `fn` **name**`(self: &Self) -> &str` — The column's name in the database, for reports and logs

### `Key<M, Hstore, V>`

- `fn` **hstore**`(_column: C, read: _) -> Self` — The key `read` of the `hstore` column `column` (Rails `store_accessor :settings, :language` over an…

### `Key<M, T, V>`

- `fn` **coded**`(_column: C, read: _) -> Self` — The key `read` of a store with a codec of its own (`Coded<Yaml<T>>`, Rails `store :settings` with…
- `fn` **new**`(_column: C, read: _) -> Self` — The key `read` of the document column `column`
- `fn` **text_json**`(_column: C, read: _) -> Self` — The key `read` of a JSON document kept in a `text` column (`AsText<Json<T>>`), Rails' default…
- `fn` **text_serialized**`(_column: C, read: _) -> Self` — The key `read` of a store kept in a `text` column that writes the empty store as NULL…
- `fn` **writes**`(self: Self, write: _) -> Key<M, T, V, Writes>` — The same key, which `write` puts into a document: `User::new().set(User::COLOR, "red")` and…

### `Saved<M>`


#### `impl where M: Keyed`

- **current_key**`(self: &Self) -> Option<M::Key>`

#### `impl where M: Model`

- **and_then**`(self: Self, later: Self) -> Self`
- **association_previously_changed**`(self: &Self, _relation: R) -> bool`
- **association_previously_changed_on**`(self: &Self, relation: R, db: &E) -> Result<bool, Error>`
- **attribute_before_last_save**`(self: &Self, column: C) -> Option<C::Type>`
- **destroyed**`(self: &Self) -> bool`
- **dup**`(self: &Self) -> Self`
- **has_saved_changes**`(self: &Self) -> bool`
- **into_record**`(self: Self) -> M`
- **key_before_last_save**`(self: &Self, key: Key<M, T, V, A>) -> Option<V>`
- **morph_previously_changed**`(self: &Self, _field: P) -> bool`
- **nested_target**`(self: &Self, _relation: R) -> Vec<Option<R::Target>>`
- **new_record**`(self: &Self) -> bool`
- **parent**`(self: &Self, _relation: R) -> Option<&R::Target>`
- **persisted**`(self: &Self) -> bool`
- **previously_new_record**`(self: &Self) -> bool`
- **saved_change_from**`(self: &Self, _column: C, value: V) -> bool`
- **saved_change_into**`(self: &Self, _column: C, value: V) -> bool`
- **saved_change_to**`(self: &Self, _column: C) -> Option<(Option<C::Type>, Option<C::Type>)>`
- **saved_change_to_attribute**`(self: &Self, _column: C) -> bool`
- **saved_change_to_key**`(self: &Self, key: Key<M, T, V, A>) -> bool`
- **saved_changes**`(self: &Self) -> &[AttributeChange<M>]`
- **saved_key_change**`(self: &Self, key: Key<M, T, V, A>) -> Option<(V, V)>`

#### `impl where M: Model + Keyed + Writable`

- **rolled_back**`(self: &Self, original: M) -> M::Changes`
## `write::tracked`

- `type` **AttributeHandler** — What an attribute method answers: the attribute's name and the call's arguments
- `struct` **AttributeMethodMatch**` { attr_name: &str, proxy_target: String }` — An attribute method name taken apart (Rails `AttributeMethodPattern::AttributeMethod`)
- `struct` **AttributeMethods** — Attribute methods called by name (Rails `attribute_method_prefix`, `attribute_method_suffix`…
- `struct` **Tracked** — A record and the values it had when it was wrapped (Rails `ActiveModel::Dirty`)
- `fn` **attribute_names**`() -> Vec<&str>` — Rails `attribute_names` of a record, by name
- `fn` **read_attribute**`(record: &M, name: &str) -> Option<Bind>` — Rails `read_attribute(name)`: the value of the attribute (or alias) called `name`; `None` for a…

### `AttributeMethods<M>`

- `fn` **affix**`(self: Self, prefix: &str, suffix: &str, handler: AttributeHandler) -> Self` — `attribute_method_affix prefix:, suffix:`
- `fn` **call**`(self: &Self, record: &M, name: &str, args: &[Value]) -> Result<Value>` — Rails `public_send(name, *args)`: the declared affix's handler, or the attribute read
- `fn` **match_name**`(self: &Self, name: &str) -> Option<AttributeMethodMatch>` — The attribute and the declared affix `name` is made of (what Rails hands to `attribute_missing`)…
- `fn` **new**`() -> Self` — No declared affixes
- `fn` **patterns**`(self: &Self) -> Vec<(&str, &str)>` — Rails `attribute_method_patterns`: the declared `(prefix, suffix)` pairs
- `fn` **prefix**`(self: Self, prefix: &str, handler: AttributeHandler) -> Self` — `attribute_method_prefix prefix`
- `fn` **responds_to**`(self: &Self, name: &str) -> bool` — Rails `respond_to?(name)` for the attribute methods
- `fn` **suffix**`(self: Self, suffix: &str, handler: AttributeHandler) -> Self` — `attribute_method_suffix suffix`

### `Tracked<M>`


#### `impl where M: Model + Clone`

- **attribute_change**`(self: &Self, _column: C) -> Option<(Option<C::Type>, Option<C::Type>)>`
- **attribute_change_key**`(self: &Self, key: Key<M, T, V, A>) -> Option<(V, V)>`
- **attribute_changed**`(self: &Self, _column: C) -> bool`
- **attribute_changed_from**`(self: &Self, _column: C, value: V) -> bool`
- **attribute_changed_into**`(self: &Self, _column: C, value: V) -> bool`
- **attribute_changed_key**`(self: &Self, key: Key<M, T, V, A>) -> bool`
- **attribute_previous_change**`(self: &Self, _column: C) -> Option<(Option<C::Type>, Option<C::Type>)>`
- **attribute_previous_change_key**`(self: &Self, key: Key<M, T, V, A>) -> Option<(V, V)>`
- **attribute_previously_changed**`(self: &Self, _column: C) -> bool`
- **attribute_previously_changed_from**`(self: &Self, _column: C, value: V) -> bool`
- **attribute_previously_changed_into**`(self: &Self, _column: C, value: V) -> bool`
- **attribute_was**`(self: &Self, name: &str) -> Option<Bind>`
- **attribute_was_key**`(self: &Self, key: Key<M, T, V, A>) -> Option<V>`
- **changed**`(self: &Self) -> bool`
- **changed_attributes**`(self: &Self) -> Vec<(&str, Bind)>`
- **changed_names**`(self: &Self) -> Vec<&str>`
- **changes**`(self: &Self) -> Vec<(&str, Bind, Bind)>`
- **changes_applied**`(self: &mut Self)`
- **clear_changes**`(self: &mut Self)`
- **into_record**`(self: Self) -> M`
- **new**`(record: M) -> Self`
- **normalize_attribute**`(self: &mut Self, _column: C)`
- **normalize_changed_in_place**`(self: &mut Self)`
- **original**`(self: &Self) -> &M`
- **previous_changes**`(self: &Self) -> &[(&str, Bind, Bind)]`
- **restore**`(self: &mut Self, _column: C)`
- **restore_all**`(self: &mut Self)`
- **set**`(self: &mut Self, key: K, value: V)`
- **validate**`(self: &mut Self) -> Result<(), ValidationErrors>`
- **will_change**`(self: &mut Self, _column: C)`

#### `impl where M: Writable + Keyed + Clone`

- **change**`(self: &Self) -> M::Changes`
## `zone`

- `type` **InfinitableZoned** — A zone-aware `datetime` field that may be `infinity` or `-infinity`
- `struct` **TimeWithZone** — `ActiveSupport::TimeWithZone`: an instant shown in a zone
- `struct` **TimeZone** — A time zone: a named one (Rails friendly name or IANA) or a fixed offset (`in_time_zone 1`)
- `struct` **ZoneError** — A zone Rails would not know (`ArgumentError: Invalid Timezone`)
- `type` **Zoned** — A zone-aware `datetime` field
- `struct` **ZonedAttr** — A time-zone-aware `datetime` attribute (`time_zone_aware_attributes`): a `timestamp` column read…
- `struct` **ZonedInfinitableAttr** — A time-zone-aware `datetime` attribute that may be PostgreSQL's `infinity` or `-infinity`: as…
- `type` **ZonedRange** — A range of zone-aware times (`self.time_zone_aware_types += [:tsrange, :tstzrange]`): each bound is…
- `struct` **ZonedTimeAttr** — A time-zone-aware `time` attribute: `"10:00:00"` is `2000-01-01 10:00` in the current zone
- `struct` **ZonedTimeOfDayAttr** — A time-zone-aware attribute over a database `time` column (no date): the column holds the UTC time…
- `struct` **ZonedTsRangeAttr** — A zone-aware `tsrange` column: the column holds UTC wall times
- `struct` **ZonedTsRangesAttr** — A zone-aware `tsrange[]` column
- `struct` **ZonedTstzRangeAttr** — A zone-aware `tstzrange` column
- `struct` **ZonedTstzRangesAttr** — A zone-aware `tstzrange[]` column
- `fn` **current**`() -> TimeZone` — `Time.zone`: the zone set by [`with_zone`], else UTC
- `fn` **with_zone**`(zone: TimeZone, f: F) -> F::Output` — Run `f` with `Time.zone` set to `zone` (Rails `Time.use_zone`, the tests' `in_time_zone`)
- `fn` **with_zone_sync**`(zone: TimeZone, f: impl Trait) -> T` — `Time.use_zone` for synchronous code

### `TimeWithZone`

- `fn` **in_time_zone**`(self: &Self, zone: TimeZone) -> Self` — The same instant in another zone (`in_time_zone`)
- `fn` **new**`(instant: Timestamp, zone: TimeZone) -> Self` — An instant shown in `zone`
- `fn` **offset_hours**`(self: &Self) -> i32` — The zone's UTC offset in whole hours at this instant (`utc_offset / 3600`)
- `fn` **time**`(self: &Self) -> NaiveDateTime` — The wall clock in the zone (`time`)
- `fn` **time_zone**`(self: &Self) -> TimeZone` — The zone it is shown in (`time_zone`)
- `fn` **to_a**`(self: &Self) -> (u32, u32, u32, u32, u32, i32, u32, u32, bool, String)` — `Time#to_a`: `[sec, min, hour, day, month, year, wday, yday, isdst, zone]` as Ruby gives it (`wday`…
- `fn` **to_rails_string**`(self: &Self) -> String` — `to_s`: `2007-12-31 16:00:00 -0800`, or `... UTC` in UTC
- `fn` **utc**`(self: &Self) -> Timestamp` — The instant in UTC (`utc`)
- `fn` **zone**`(self: &Self) -> String` — `zone`: the zone's abbreviation at this instant (`PST`, `PDT`, `UTC`), as Rails' `Time#zone`

### `TimeZone`

- `fn` **at**`(self: &Self, wall: NaiveDateTime) -> TimeWithZone` — `Time.zone.local(..)` / the instant that reads `wall` here
- `fn` **hours**`(hours: i32) -> Self` — `ActiveSupport::TimeZone[1]`: the first of Rails' named zones whose standard offset is `hours` east…
- `fn` **local**`(self: &Self, y: i32, m: u32, d: u32, h: u32, mi: u32, s: u32) -> Option<TimeWithZone>` — `Time.zone.local(y, m, d, h, mi, s)`
- `fn` **name**`(self: &Self) -> String` — The zone's name (`Pacific Time (US & Canada)`, an IANA name, or `+01:00`)
- `fn` **named**`(name: &str) -> Result<Self, ZoneError>` — `ActiveSupport::TimeZone["Pacific Time (US & Canada)"]`, or an IANA name
- `fn` **parse**`(self: &Self, text: &str) -> Option<TimeWithZone>` — `Time.zone.parse(text)`: a date and time read in the zone, or with its own offset; `None` for what…
- `fn` **parse_range**`(self: &Self, lower: Option<&str>, upper: Option<&str>, exclude_end: bool) -> ZonedRange` — `Time.zone`-aware cast of a range assigned from strings (`"2017-09-26 07:30:59 -0700"..`): each…
- `fn` **parse_time_of_day**`(self: &Self, text: &str) -> Option<TimeWithZone>` — A time of day (`"10:00:00"`) on `2000-01-01`, read in the zone (a Rails `time` column)
- `fn` **show**`(self: &Self, instant: Timestamp) -> TimeWithZone` — An instant shown in this zone (`time.in_time_zone(zone)`)
- `fn` **utc**`() -> Self` — UTC

## Types with no path

Functions above return these. No path reaches them, so they cannot be
imported or written in a signature: call their methods on the returned value.

### `WarningPolicy`

- **ignore_code**`(self: Self, code: impl Trait) -> Self`
- **ignore_message**`(self: Self, text: impl Trait) -> Self`
- **new**`(action: WarningAction) -> Self`

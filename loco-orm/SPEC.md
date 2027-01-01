# loco-orm — specification

Status: the design of loco-orm. Most of it is built and run; a statement about
compiler behaviour, or about what a database does, that no test covers is a design
requirement, not an observed fact. The ones with a
known risk are collected in
§16 **Unverified**.

Reading order: §1 scope and layering, §2 the model, §3 conditions and expressions,
§4 queries, §5 relations and loaded state, §6 writes, §7 executors and transactions,
§8 errors, §9 type and read policies, §10 migrations, §11 the verb table, §12 where
Loco differs from Rails, §13 dialect capability table, §14 the guide model set,
§15 diagnostics contract, §16 unverified.

Notation. `M` is a model, `S` a scope (the set of tables a query reads from), `E` an
executor. Signatures are Rust; a bound written in a signature is part of the
contract. "Rails:" marks one line saying what Rails does differently and why Loco
does not.

The executor. A sketch shows a function that runs statements as the library writes it, with
the executor last: `f(args, db: &E)`, `f(args, db)` in a table. A caller leaves `db` out.
`Post::find(id).await` runs on the executor in scope (the transaction block or `db.scope(..)`
around it), `Post::find(id).on(&db).await` on the one named; with neither it is `Error::Scope`
(basics guide §10).

---

## 1. Scope and layering

### 1.1 What loco-orm is

An ORM for Loco applications on SQLite and PostgreSQL (MySQL is not a
target; rule 8 of §1.3 keeps a third dialect addable). The application
writes one `#[model]` struct per table and gets typed columns, typed conditions,
typed relations, typed loaded state, typed projections, a create struct whose required
columns are not optional, a changeset update, transactions with savepoints, a migration
DSL and a migration runner. Loco's own SQL writer (`render`) renders SQL and `sqlx` talks to the database;
neither appears in any public signature.

In scope: the features the sections below describe.
Out of scope, permanently: lazy loading behind a field access, dynamic finders,
hash conditions and string conditions outside `raw`, runtime schema reflection as a source of
model structure.

### 1.2 Crates and features

| Crate | Contents |
|---|---|
| `loco-orm` | the library; Cargo features `sqlite`, `postgres` (at least one), `yaml`, `msgpack`, `encryption`, `fixtures` (these six are the default), and `console` (off) |
| `loco-orm-macros` | `#[model]`, `#[db_enum]`, `#[sti_enum]`, `#[derive(Row)]`, `#[projection]`, `#[cte]`, `#[scopes]`, `#[console]`, `#[terminals]`, `migrations!` (`alias!` is a declarative macro of `loco-orm` itself; there is no `loaded!`: the loaded row is named `post::With<(..)>`); re-exported by `loco-orm`, never named by applications |

Pinned: `sqlx` 0.9.1 (no SQL-builder crate: Loco writes its own SQL), edition 2024,
Rust 1.95 or later (CI runs 1.100). The public types of other crates are `chrono`'s
(`Timestamp`, `Date`, `Time` are aliases, `NaiveDateTime` is re-exported), `rust_decimal::Decimal`,
`uuid::Uuid` and `serde_json::Value` (not re-exported). Nothing from `sqlx` is re-exported.

### 1.3 Layering rules (enforced by a lint)

| Module | May import | Purpose |
|---|---|---|
| `error` | none | `Error`, `Result`, `Dialect`, violation and validation types |
| `types` | `error`; `driver::Row` only | `Bind`, `SqlType`, `Id`, `Timestamp` and the other column value types |
| `ast` | `types` | Loco's own statement representation: `Node`, `SelectAst`, `Statement` |
| `render` | `ast`, `types`, `error` | Loco's own SQL writer; turns the AST into `(String, Vec<Bind>)`; names no SQL-builder crate (`sea_query` is banned everywhere, `layers.py`, `banned.sh`) |
| `driver` | `ast`, `types`, `error`; `sqlx` | **the only module that names `sqlx`**; pools, connections, statement execution, `Row`, error translation |
| `exec` | `driver`, `ast`, `types`, `error` | `Executor`, transactions, savepoints, `Suits` |
| `expr` | `model`, `scope`, `ast`, `types` | typed columns, conditions, ordering, aggregates |
| `scope` | `model`, `types` | scope tuples and nullability markers (`Within`, `Opt`) |
| `model` | `exec`, `expr`, `load`, `write`, `ast`, `types` | the `Model` trait, `Column`, `Keyed`, finders |
| `load` | `exec`, `expr`, `model`, `ast`, `types` | relations, preload sets, `Include` |
| `write` | `exec`, `model`, `ast`, `types` | `Changes`, insert, update and delete |
| `raw` | `exec`, `ast`, `types`, `error` | the named escape hatch |
| `query` | everything above | `Query`, `Select`, `Page`; builds on `model`, `load` and `write` |

(checked by `scripts/orm/layers.py`, which `scripts/orm/verify.sh` runs; it also ranks the modules not listed here.)

1. Dependencies point one way: `query → model/load/write → exec → driver → render → ast → types → error`
   (peers among `model`, `load`, `write`, `expr`, `scope` and `raw` may call each
   other). No upward import.
2. `loco-orm` never depends on `loco-rs` or `axum`. Tokio task-locals are kept to what a block
   scopes: the executor (`exec`), the time zone (`zone`), the locale (`locale`), the encryption
   context and `unprepared`.
3. No public signature contains a `sqlx` type. `Error` carries codes
   and messages as strings, never a driver error value.
4. A dialect difference is resolved in `render` (same Loco AST, different SQL) or
   reported as `Error::Unsupported` **before** anything is sent. `render` has no panics
   (the V2 lints deny `panic!`/`unwrap`/`expect` in runtime crates); adding a foreign key to an
   existing table on SQLite is a table rebuild in `migrate` (§10.6).
5. No column or relation is named by a string outside `raw`, `schema` and `#[model]`
   attributes, except `Model::column_named` and `where_attribute`, which answer only for names
   the model has. No relation is found through a registry: `TypeId` and `dyn Any` are used only
   inside, to tell models apart (callbacks added at run time, `filter_attributes`, verifiers).
6. Every public `async fn` returns a `Send` future. Tests that compile
   `fn assert_send<T: Send>(_: T)` over a query and a transaction block pin it
   (`tests/ui/ok_nested_includes_async.rs`, `tests/ui/ok_transaction_closure_send.rs`).
7. Rows decode by position through code generated by `#[model]`; only a `#[derive(Row)]`
   struct over raw SQL finds its columns by name.
5. No `dyn Any`, no `TypeId` map, no column or relation named by a string outside
   `raw`, `schema` and `#[model]` attributes.
6. Every public `async fn` returns a `Send` future. A test compiles
   `fn assert_send<T: Send>(_: T)` over one call of each terminal.
7. Rows decode by position through code generated by `#[model]`. Where the select list is not
   the library's own (SQL the caller wrote, the `"table".*` of a `select_star` model) the columns
   are looked up by name, once per result, never per row.
8. The public API never assumes a PostgreSQL-only feature without a typed
   `Error::Unsupported` path on SQLite. What only PostgreSQL has lives in `loco_orm::pg`, and
   the settings of one database are methods of `ConnectOptions` (§7.1). A third driver is then a new `render` backend, a
   new `driver` backend and a column in §13, not a redesign.

---

## 2. The model

### 2.1 Declaring a model

```rust
use loco_orm::prelude::*;

#[model]                              // table "posts": snake_case plural of the struct name
#[belongs_to(author: User)]           // through `author_id`
#[has_many(comments: Comment)]        // through `Comment::post_id`
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<User>,
    pub title: String,
    pub body: Option<String>,         // Option<T> ⇔ the column is nullable
    #[column(default)]
    pub votes: i32,                   // the database supplies a default
    pub created_at: Timestamp,        // managed: set on create
    pub updated_at: Timestamp,        // managed: set on create and on update
}
```

The struct stays plain data: public fields, `Clone`, `Debug`, `PartialEq`, no hidden
state, no relation fields, constructible in a test with a struct literal. `#[model]`
derives `Clone`, `Debug` and `PartialEq`; the application adds `Serialize` itself when it
wants it.

Rails: attributes come from the database at boot. Loco: the struct is the source of
truth because Rust has no run-time attribute definition; `Db::check_schema` (§7.7)
reports drift instead.

### 2.2 Struct attributes

The derived table name follows Rails' inflector: a word already ending in `s` is kept (`Smarts` is `smarts`), except `ss`, `alias`, `status` and `bus`, which take `es`, `-sis` (`Analysis` is `analyses`), `axis` and `testis` (`axes`, `testes`), and `octopus` and `virus` (`octopi`, `viri`).

| Attribute | Meaning | Default |
|---|---|---|
| `#[model]` | generate everything in §2.5 | |
| `#[model(table_name = "CUSTMAST")]` | exact table name, always quoted | snake_case plural |
| `#[model(table_name = "audit.events")]` | schema-qualified table: each part is quoted, `"audit"."events"`. There is no `schema = ..` option (a compile error) | none |
| `#[model(primary_key = (resource_id, slot_start))]` | composite primary key, 2–4 plain fields (a component may be `Option<T>`) named in key order (any order the struct lists them). `Keyed::Key` is `CompositeKey<(A, B)>` (a tuple newtype; every key-taking method also takes the plain tuple: `Slot::find((resource, start))`); `a = ? AND b = ?` (Rails' text) for one key, `(a = ? AND b = ?) OR (..)` for a list (`filter_keys`, `find_many`; a row-value `IN` is `(A::a, A::b).in_list([..])`); `first`/`last` and batches order by every key column. `belongs_to` / `has_many` / `has_one` over such a model name a composite foreign key, `foreign_key = (shop_id, order_id)`, mapped onto the key in key order (§5.1); `Db::reset_key_sequence` does not compile for such a model | the field named `id`, or the `#[primary_key]` field |
| `#[model(query_constraints = (blog_id, id))]` | the columns a row is addressed by for `update`, `reload`, `delete` (Rails `query_constraints`, `_query_constraints_hash`), one to six plain column fields in the order written; unlike a key component a constraint field may be `Option<T>`, matched with `IS NULL`. `find`, relations, preload and batches still read the key; `query_constraints_list()` reports the constraints. A key component may also be `Option<T>` (`primary_key = (shop_id, id)` with `shop_id: Option<i32>`, Rails `[nil, 5]`): `CompositeKey<(Option<i32>, i64)>`, written `shop_id IS NULL AND id = ?`; the row of a LEFT JOIN is absent only when a non-null component is NULL (guide §139) | the key |
| `Cpk::Book.new(id: [1, 10]).chapters` (a relation read from an unsaved record) | `Book::new().set(Book::author_id, 1).set(Book::id, 10).related(Book::chapters)`: `PartialRow::related` reads the relation by the values the create shape holds for its first link (a column not set reaches nothing); reads, never writes (guide §139) | the shape's columns |
| `#[model(primary_key = none)]` | table without a primary key: implements `Model` and `Writable`, not `Keyed`; a field named `id` is a plain column; `has_many` / `has_one` are refused | |
| `#[model(view)]` | read-only view: implements `Model`, and `Keyed` only when a field is marked `#[primary_key]` (a view never assumes `id`, as Rails' views); never `Writable`, so `new`, `insert_all`, `change`, `update_all`, `delete_all` and `delete` do not compile | |
| `#[model(callbacks)]` | the application provides `impl Callbacks for M` (§6.9); the old spelling `hooks` is a compile error naming `callbacks` | generated empty impl |
| `#[model(enumerate_columns)]` | `to_sql_inline` lists every column (`"posts"."id", "posts"."title", ..`) where a full-column read is otherwise written `"posts".*` (Rails `enumerate_columns_in_select_statements`); the statement sent is unchanged | off |
| `#[model(ignored_columns = ["a", "b"])]` | `Model::IGNORED_COLUMN_NAMES` reflects the names (Rails `ignored_columns`); the read lists its columns in `to_sql_inline`. `Query::from_table("name")` reads `FROM "name" AS "table"` (Rails `Model.from("name")`) | none |
| `#[model(crate = loco_rs::orm)]` | the path the generated code uses for the ORM; also `#[db_enum(crate = ..)]`, `#[sti_enum(crate = ..)]` and `migrations!(crate = ..; m1, m2)` | `::loco_orm` |
| `#[model(validate = path::to::fn)]` | model-level validation `fn(&Validator<M>) -> ()` (§6.8) | none |
| `#[model(cache_versioning)]`, `collection_cache_versioning`, `cache_timestamp_format = usec \| number \| nsec \| db`, `cache_key = ".."` | Rails' `ActiveRecord::Integration` class attributes (guide §142), fixed per model: `record.cache_key()` is `"<name>/<id>-<timestamp>"` (`"<name>/<id>"` with `cache_versioning`, whose `cache_version()` is the timestamp; `cache_key_with_version()` always has both); the timestamp is the largest non-NULL `#[timestamp(updated)]` field, in UTC at microseconds; `<name>` is the struct name snake-cased and pluralised (`CachedDeveloper` is `cached_developers`) or `cache_key = ".."`. `Query::cache_key()` / `Select::cache_key()` is `"<name>/query-<md5 of the inlined SQL>-<size>-<timestamp>"` in one `COUNT(*), MAX(ts)` statement (a derived table `subquery_for_cache_key` under a limit, offset or `DISTINCT`), `"..-0"` for no rows, a stable `"<name>/query-<md5>"` and no statement with `collection_cache_versioning` (then `cache_version()` is `"<size>-<timestamp>"`); `cache_key_with(Model::column)` takes the timestamp column (a column of another model does not compile); `cache_key_with_version()`; `query.load_keyed(db)` is `relation.load`, whose `cache_key()` sends nothing | usec, no versioning |
| `#[model(to_param = name)]`, `param_delimiter = ","` | Rails `to_param :name` and `param_delimiter`: `record.to_param()` is `"<id>-<name parameterized, cut at 20 characters on a hyphen>"` (the id alone when the text is blank); a composite key is joined by the delimiter (`_` by default); `Built::to_param()` is `None` until the key is set; `loco_orm::parameterize` / `truncate_words` are the two string steps | key only |
| `#[belongs_to(..)]`, `#[has_one(..)]`, `#[has_many(..)]`, `#[has_and_belongs_to_many(..)]` | relations, §5.1; must follow `#[model]` | |

### 2.3 Field attributes

| Attribute | Meaning |
|---|---|
| `#[column(name = "type")]` | exact column name (always quoted); use when the name is a Rust keyword, differs in case, or collides with a verb (§2.6) |
| `#[column(readonly)]` | Rails `attr_readonly`: the create shape sets it, the changeset's `set` and `set_some` do not take it; an attempt to write it after create does not compile; an upsert's `update_all_columns()` skips it; a query-level `update_all` cannot set it either (stricter than Rails). A write that reaches the column without naming it is refused with `Error::ReadonlyAttribute` where Rails raises: an association writer that moves a stored record, nested attributes, the `Graph`, `touch`, `increment`, and `has_one(.., dependent = nullify)`. Rails' `update_all` routes write it: `remove`, `clear` and `set` letting a child of a `has_many` go, `has_many(.., dependent = nullify)`, `touch_all` and `counters` |
| `#[column(default)]` | the database has a default; the field is optional in `M::new()` and read back after insert |
| `#[column(generate = path)]` | `path: fn() -> T` fills the column on create (and `insert_all`, `upsert`) when the caller left it unset, before validation; a value the caller sets wins; the field is optional in `M::new()` |
| `#[column(generate)]` | no default: a `before_validation` / `before_create` callback fills it with `Draft::set`; still unset at the INSERT is `Error::Validation` (`ErrorKind::Blank`) and no statement runs |
| `#[column(normalize = f)]` | Rails `normalizes`: `f: fn(T) -> T` (a nullable column: `fn(T) -> Option<T>`; `NULL` is left alone unless `apply_to_nil`, whose `f` takes and returns an `Option`) runs on the value the create shape or a changeset writes to the column, before validation and hooks; `Model::normalize_<field>(v)` is the value a finder compares with (`Aircraft::name.eq(..)`). `eq`, `ne` and `in_list` on the column apply `f` to the value they compare with (a value that normalizes to nothing is `IS NULL`; they take values, so `Compare::eq` is the spelling for an expression); the create shape (so `insert_all` and `upsert`), a changeset and `update_all` write the normalized value. It does not run on a value read from the database (guide §119) |
| `#[column(secure_token)]`, `secure_token(length = 36)`, `secure_token(initialize)` | Rails `has_secure_token`: a `String` column filled on create with a random base58 token of 24 (or `length`) characters unless the caller set one; `record.regenerate(Model::token, db)` replaces it. A length under 24 does not compile (Rails `MinimumLengthError`); `initialize` puts the token in `Model::new()` already (`on: :initialize`) |
| `record.signed_id()`, `signed_id_with(Signing)`, `Model::find_signed(token, db)`, `find_signed_or_fail`, `find_signed_with`, the same on a `Query`; `generate_token_for::<P>()`, `Model::find_by_token_for::<P, _>(token, db)`, `find_by_token_for_or_fail` and the `Query` forms; `purpose!`, `token_for!`, `MessageVerifier`, `MessageVerifiers` | Rails `signed_id` and `generates_token_for`: HMAC-SHA256 over a JSON envelope with its purpose and expiry, the verifiers set once for the process (`MessageVerifiers::new(secret)?.install()`) or for one pool (`ConnectOptions::message_verifiers`, `Db::set_message_verifiers`), never read from the environment, expiry on the clock of the database in scope, purpose = model name + a purpose type, rotation with `on_rotation`, per-model verifiers. A token's data (`token_for!`'s `data = |r| -> T { .. }`) is embedded and re-checked, so changing it ends the token. A keyless model, a builder (new record) and an undeclared purpose do not compile; rejections are `Error::InvalidSignature(reason)`; with no verifiers it is `Error::Configuration` |
| `#[column(secure_password)]`, `secure_password(cost = n)`, `secure_password(algorithm = argon2id)`, `password(Model::digest_col, secret).and(..)`, `Query::authenticate_by(conditions, passwords, db)`, `Model::digest_col.digest(plain)`, `.authenticate(&record, plain)` | Rails `has_secure_password` and `authenticate_by`: the marked `String` digest column (`password_digest`) implements `SecurePassword`; `digest` writes bcrypt (`$2b$<cost>$..`, cost 12 unless `cost = n`, 4 to 31) and answers `ValidationErrors` (`ErrorKind::PasswordTooLong` on the column) for a password over 72 bytes, never truncating; with `algorithm = argon2id` it writes Argon2id (19 MiB, 2 passes, 1 lane) and the limit is 1024 bytes; digests of both kinds are accepted whatever the setting, and `authenticate_by` replaces one of another kind or cost once its password matched; `authenticate` is `authenticate(password)` (the record or `None`); `authenticate_by` finds one record by the conditions and answers it only when every named password matches, answers `None` with no statement for a NULL or empty password, and does the same hashing for every refusal, whatever the record, the password length or the stored digest; every password is checked, a mismatch does not end the loop; a stored digest with a cost above 16 (`MAX_VERIFY_COST`) never matches; a call without conditions or without a password does not compile (Rails `ArgumentError`). |
| `#[transient]` | Rails `attr_accessor` / `attribute :x` on a model: a field that is not a column. `COLUMNS`, SQL and decode leave it out (`Default` on decode); the create shape and the changeset have a setter, `#[validate(..)]` rules on it run, nothing is stored and the row a write returns holds the default |
| `#[transient(decimal(precision = p, scale = s))]` | Rails `attribute :n, :decimal, precision:, scale:`: the setter takes a float, text or `Decimal` (`validate::DecimalInput`) and stores `validate::DecimalCast::cast` of it (a float through its shortest text, scale half away from zero, precision on floats; junk text is 0). `range(.., digits = n)` compares value and bounds rounded to `n` significant digits (Rails numericality compares at `Float::DIG`). A strict bound is `numericality(greater_than = n)`; `error.base` is not an error kind |
| `#[column(precision = n)]` | Rails `precision: n` on a `datetime`/`time` column: the value is truncated to `n` (≤ 6, a compile error beyond) fractional digits on assignment, via `normalize` and `types::Precision` |
| `#[column(initial = f)]`, `Model::column_defaults()` | Rails `attribute :x, default: -> { .. }`: `f` is a path to a `fn() -> T`, called for every `new()` (also on `#[transient]`); `column_defaults()` lists them |
| `Attr<T: AttributeType>` (`IntegerAttr`, `FloatAttr`, `StringAttr<L>`, `DateTimeAttr<P, L, S>`) | Rails `attribute :x, :integer` over a column: the field type does the user-input cast (`Attr::cast`) and carries the options Rails forwards to the type (`limit`, `precision`, `scale`) |
| `#[column(char = 8)]` | `char(n)` of a `String`: a written or compared value is padded with spaces to 8 characters, a value read has them removed (§9.3, querying guide §190). `char(8)` does not compile |
| `#[column(max_len = 255)]` | does not compile: the length is the migration's (`t.string(..).limit(255)`) and the database's to refuse (`Error::ValueTooLong` on PostgreSQL). To check it before the statement, use `#[validate(length(maximum = 255))]` |
| `#[column(decimal(12, 2))]` | precision and scale of a `Decimal` field; an assigned value is rounded to the scale, half away from zero, as Rails' decimal cast does (guide §545); the precision is the database's to enforce; without it a `Decimal` field is an unbounded `numeric` column (`t.decimal_unbounded`) |
| `#[primary_key]` | this field is the primary key (when it is not called `id`) |
| `#[column(generate = Uuid::now_v7)]` on the key | key produced by the application at `create` when not set. Without it a key that is not set is the database's to generate. `#[primary_key(..)]` reads no options |
| `#[lock_version]` | optimistic locking counter (§6.5); `i32`/`i64`, or an `Option` of one; starts at 0, the changeset's `set` does not take it; one per model |
| `#[soft_delete]` | `Option<Timestamp>` deletion marker (§6.7) |
| `#[polymorphic(Post, Page)]` | polymorphic reference stored in `<field>_type` + `<field>_id` (§5.5) |
| `#[validate(..)]` | field validations (§6.8) |
| `#[timestamp(none)]` | a field named `created_at`/`updated_at` that Loco must **not** manage |
| `#[timestamp(created)]` / `#[timestamp(updated)]` | this field is the create / update timestamp whatever it is called (`created_on`, `legacy_updated_at`); `Timestamp`, `NaiveDateTime` or `Date`, or an `Option` of one |

A field named `created_at` or `updated_at` of type `Timestamp` (or `Option<Timestamp>`) is
managed; any other type under that name is a compile error without `#[timestamp(..)]`. A model
with neither has no managed timestamps (legacy tables need no opt-out). Other names are
never guessed: `created_on` is an ordinary column until it says `#[timestamp(created)]`.
Several fields may have one role (`updated_at` and `updated_on`). A managed
`NaiveDateTime` field is written as the clock's UTC wall time. The generated
`Model::CREATED_AT` / `UPDATED_AT` are lists of the column names.

### 2.4 Field types (complete list)

| Rust type | Logical type | PostgreSQL | SQLite |
|---|---|---|---|
| `bool` | boolean | `boolean` | `boolean` (0/1) |
| `i16` / `i32` / `i64` | integer | `smallint` / `integer` / `bigint` | the same names; SQLite stores any 64-bit integer in each |
| `f32` / `f64` | float | `real` / `double precision` | `real` / `double` |
| `i128` / `Numeric` | numeric of any width: the bind and the `to_sql_inline` literal only; no column type | `numeric` (bound as `BigDecimal`) | text bind |
| `Decimal` | decimal(p, s), or decimal with no precision | `numeric(p,s)`, or `numeric` | `decimal(p,s)`, or `decimal` (NUMERIC affinity, §9.2) |
| `String` | string, text, char(n) | `varchar(n)`, `text`, `char(n)` | `varchar(n)`, `text`, `char(n)` (TEXT affinity) |
| `Vec<u8>` | binary | `bytea` | `blob` |
| `Date` | date | `date` | `date` as `YYYY-MM-DD` text |
| `Time` | time | `time(6)` | `time` as `2000-01-01 HH:MM:SS.ffffff` text (as Rails); a bare `HH:MM:SS` is read too |
| `Timestamp` | timestamp (UTC, microseconds) | `timestamp(6) with time zone` | `datetime(6)` as `YYYY-MM-DD HH:MM:SS.ffffff` text |
| `NaiveDateTime` | wall-clock datetime, no zone | `timestamp(6)` | `datetime(6)`, same format |
| `Uuid` | uuid | `uuid` | `char(36)` text, lowercase hyphenated |
| `Json<T>` | json | `json`, or `jsonb` for `t.jsonb` | `json` (TEXT) |
| `Id<M, K = i64>` | typed key or foreign key | type of `K` | type of `K` |
| `#[db_enum]` enum | enum | `varchar` + `CHECK`, `smallint` + `CHECK`, or a native type (`#[db_enum(int)]` binds `i32`, `#[db_enum(float)]` a float) | `varchar` + `CHECK` or `smallint` + `CHECK` (native renders as text + `CHECK`) |
| `Vec<T>` (`T`: `bool`, the integers and floats, `String`, `Uuid`, `Decimal`, `Date`, `Time`, `Timestamp`, `NaiveDateTime`, `Vec<u8>`, JSON, a native enum), `Vec<Option<T>>` | array, without or with NULL elements | `boolean[]`, `integer[]`, `text[]`, .. | `Unsupported` in a migration, at `check_schema`, at render of any statement binding one, and at decode |
| `Option<T>` | nullable `T` | | |

The other types that implement `SqlType` wrap one of these or are PostgreSQL's own: `Attr<T>`,
`AsText<T>`, `Serialized<T>`, `SerializedBlob<T>`, `Coded<C>`, `LenientJson<T>`, `serde_json::Value`,
`Encrypted<S>` and its relatives, and the types of `loco_orm::pg` (`PgRange`, `Hstore`, ..; the pg-types guide).
Any other field type is a compile error naming the type (`SqlType` is not
implemented for it). `u32`/`u64`/`usize` are deliberately absent: neither dialect has an unsigned 64-bit integer.

```rust
pub struct Id<M, K = i64> { /* private */ }
impl<M, K> Id<M, K> {
    pub const fn new(key: K) -> Self;
    pub const fn get(&self) -> &K;
    pub fn into_inner(self) -> K;
}
// Clone, Copy (K: Copy), Eq, Ord, Hash, Debug, Display, FromStr, Serialize/Deserialize
// (transparent) — all independent of M's own impls.

pub struct Json<T>(pub T);            // T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static
pub type Timestamp = chrono::DateTime<chrono::Utc>;
pub type Date = chrono::NaiveDate;
pub type Time = chrono::NaiveTime;
```

Enums:

```rust
#[db_enum(text)]                      // stored as snake_case text; or (int), (float), (native = "page_status")
pub enum Status {
    Draft,
    Scheduled,
    #[stored("live")]                 // text form override; for (int): explicit discriminants are required
    Published,
}
pub trait DbEnum: Sized + Clone + Send + Sync + 'static {       // text and native
    const VALUES: &'static [&'static str];                      // the stored texts, in declaration order
    fn as_db(&self) -> &'static str;
    fn from_db(value: &str) -> Option<Self>;
}
pub trait DbIntEnum: Sized + Clone + Send + Sync + 'static {    // `(int)`; `DbFloatEnum` for `(float)`
    const VALUES: &'static [i32];
    fn as_int(&self) -> i32;
    fn from_int(value: i32) -> Option<Self>;
}
```

A stored value outside the enum is `Error::Decode` in a required field, never a default variant;
an `Option` field reads `None`, as Rails reads `nil`, and logs a warning with the column.

### 2.5 What `#[model]` generates

For `struct Post` in module `m`:

1. `impl Model for Post` (and `Keyed`, `Writable` as applicable).
2. A sibling module `post` (snake_case of the struct name) holding one zero-sized
   **marker type per column** (`post::title`) and **per relation** (`post::author`),
   each implementing `Column` or `Relation`.
3. Associated constants on the struct, one per marker, with the field's name:
   `Post::title` (a value of type `post::title`). These are what application code
   writes; the marker types are named only in types (`post::With<(post::author,)>`). The constant of a column has the field's
   visibility, so a private field's column is named only in the model's module. An association
   declared elsewhere needs the other model's key column to be visible there. Relation constants
   are `pub`.
4. `Post::new()`, the create builder (`Build<Post>`), and the struct `NewPost`, one public field
   per column a caller fills (§6.1).
5. The changeset `PostChangeset<T>` (§6.3): a generated type around `Changes<Post, T>`
   with inherent `set` and `set_some`, so `post.change().set(Post::title, ..)` needs no import. It is
   `<Post as Model>::Changes<T>`. `T` is `loco_orm::OneRow`
   (from `record.change()`) or `loco_orm::ManyRows` (from `query.change()`); both are
   unparameterised markers, exported so the type can be written, and only `change()`
   constructs them. The generic `Changes<M, T>` behind it is `#[doc(hidden)]`. And the struct
   `PostChanges`, one `Option` per writable column, for `post.update(PostChanges { .. })` and request bodies.
6. The loaded wrapper with one accessor per relation (§5.3). Its one public name is
   `post::With<(..)>`; the generated struct `LoadedPost<L>` is `#[doc(hidden)]`.
7. Positional decode and bind code (hidden methods of `Model`).
8. For each `#[polymorphic]` field, the key enum and record enum (§5.5).

Why one marker type per column rather than `Column<Post, String>`: the marker is what
lets a compile error name the column (§15), and what lets `std::ops` be implemented
for a numeric column in the application crate without breaking the orphan rule.

### 2.6 Name collisions

`Post::title` (the column constant) and `Post::find` (a verb) share a namespace. A
field or relation named like a verb of the model or a method the macro generates is a
compile error from `#[model]`: *"field `count` collides with a model verb; rename
the field and keep the column with `#[column(name = "count")]`"*. Reserved SQL words
need nothing: every identifier Loco emits is quoted.

### 2.7 Traits

```rust
pub trait Model: Clone + Debug + Send + Sync + Sized + 'static {
    const NAME: &'static str;                     // the struct's name
    const TABLE: &'static str;
    const COLUMNS: &'static [ColumnInfo];
    type Loaded<L: LoadSet<Self>>;                // named post::With<(..)>
    type Changes<T>;                              // PostChangeset<T>
    type Write: WriteKind;                        // SingleStatement | MultiStatement (§6.6)

    fn query() -> Query<Self>;                    // with the model's default scope and loads (§4.5)
    fn filter<C, I>(cond: C) -> Query<Self> where C: IntoCond<Self, I>;
    fn none() -> Query<Self>;                     // returns no rows and sends no SQL
    fn all<E: Executor>(db: &E) -> impl Future<Output = Result<Vec<Self>>> + Send;
    fn find_by<C, I, E>(cond: C, db: &E) -> impl Future<Output = Result<Option<Self>>> + Send
        where C: IntoCond<Self, I>, E: Executor;
    fn count<E: Executor>(db: &E) -> impl Future<Output = Result<i64>> + Send;
    fn create<E, N>(new: N, db: &E) -> impl Future<Output = Result<Self>> + Send;     // a NewPost, §6.1
    // The common `Query` terminals are also on the model, same name and result:
    fn first<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send;
    fn last<E: Executor>(db: &E) -> impl Future<Output = Result<Option<Self>>> + Send;
    fn sole<E: Executor>(db: &E) -> impl Future<Output = Result<Self>> + Send;
    fn exists<E: Executor>(db: &E) -> impl Future<Output = Result<bool>> + Send;
    fn paginate<E: Executor>(page: u64, page_size: u64, db: &E) -> impl Future<Output = Result<Page<Self>>> + Send;
}

pub trait Keyed: Ordered {                        // `Ordered: Model`: a model `first` and `last` have an order for
    type Key: SqlType + Eq + Hash + Debug;        // Id<Self>, String, CompositeKey<(A, B)>, …
    fn key(&self) -> Self::Key;
    fn find<E: Executor>(key: impl Into<Self::Key> + Send, db: &E)
        -> impl Future<Output = Result<Self>> + Send;                     // Err(NotFound)
    fn find_many<E: Executor, K: Into<Self::Key>>(keys: impl IntoIterator<Item = K>, db: &E)
        -> impl Future<Output = Result<Vec<Self>>> + Send;                // any iterator of keys or raw key values (`find_many([1, 2])`); input order, a repeated key once; Err(NotFound) if any is missing; empty input ⇒ Ok(vec![]), no statement
    fn find_present<E: Executor, K: Into<Self::Key>>(keys: impl IntoIterator<Item = K>, db: &E)
        -> impl Future<Output = Result<Vec<Self>>> + Send;                // the rows that exist; a missing key is no error
    fn ids<E: Executor>(db: &E) -> impl Future<Output = Result<Vec<Self::Key>>> + Send;
}

pub trait Writable: Model {
    type New;                                     // the create shape of the model
    fn insert_select<C, S, T>(columns: C, query: Select<S, T>) -> InsertSelect<Self>
        where C: InsertColumns<Self, Row = T>;
}
// Inherent on a writable model: `new`, `insert_all(rows)`, `upsert(row)`, `upsert_all(rows)` (§6).

// Instance methods, implemented for every keyed model; the writes need `Writable`.
pub trait Record: Keyed {
    fn change(&self) -> Self::Changes<OneRow>;           // PostChangeset<OneRow>; `into_change(self)` keeps the record without a copy
    fn update<E, C: ChangeRow<Self>>(&self, changes: C, db: &E) -> impl Future<Output = Result<Self>> + Send;   // PostChanges { .. }
    fn destroy<E>(self, db: &E) -> impl Future<Output = Result<()>> + Send   // callbacks, dependents, lock check
        where E: Executor + Suits<Self::Write>;
    fn delete<E>(self, db: &E) -> impl Future<Output = Result<()>> + Send    // the row alone (Rails `delete`)
        where E: Executor + Suits<Self::Write>;
    fn reload<E: Executor>(&self, db: &E) -> impl Future<Output = Result<Self>> + Send;
    fn touch<E: Executor + Suits<Self::Write>>(&self, db: &E) -> impl Future<Output = Result<Self>> + Send;
    fn touch_columns<C: StampColumns<Self>, E: Executor + Suits<Self::Write>>(&self, columns: C, db: &E)
        -> impl Future<Output = Result<Self>> + Send;
    fn related<R: Relation<Source = Self>>(&self, relation: R) -> Query<R::Target>;
}

pub trait Column: Copy + Send + Sync + 'static {
    type Model: Model;
    type Type: SqlType;                           // the non-null Rust type
    type Null: Nullability;                       // NotNull | Nullable
    const NAME: &'static str;
}

pub struct ColumnInfo {                           // shortened
    pub name: &'static str,
    pub field: &'static str,                      // the struct field
    pub logical: LogicalType,
    pub nullable: bool,
    pub has_default: bool,
    pub primary_key: bool,
    pub readonly: bool,
    pub generated: bool,
}
```

`Post::find` is `Keyed::find`; `Post::new` is inherent. Joins, grouping and the calculations
have a model form too (`Post::joins(..)`, `Post::group(..)`, `Post::sum(..)`); ordering and
everything else start from `Post::query()` or `Post::filter(..)`.

---

### 2.x Attribute names

`Model::ATTRIBUTES: &'static [&'static str]` lists every attribute: the columns, then the
`#[transient]` fields, each in declaration order (Rails `attribute_names`). `Model::COLUMNS` stays
columns-only.

`#[model(alias_attribute(new_name = "column"))]` records a second spelling in `Model::ALIASES: &[(alias, column)]`;
`Model::has_attribute(name)` is true for an attribute or an alias (Rails `has_attribute?`).

## 3. Conditions and expressions

### 3.1 Expressions

Everything that yields a SQL value implements `IntoExpr`:

```rust
pub trait IntoExpr: Sized {
    type Scope;                 // the model (or tuple of models) the expression reads; () for none
    type Type: SqlType;         // non-null Rust type of the value
    type Null: Nullability;
}
pub struct Expr<S, T, N = NotNull> { /* private */ }     // a built expression
```

Implementors: every column marker; `Expr`; `Cond` (§3.3); scalar subqueries (§4.9); aliased columns
(§4.4). A tuple of 2–4 expressions is not one: it is a row value with comparisons of its own (§3.2).

Comparisons take what `Operand` accepts and, in
addition, a `f64` expression against an integer one: `karma > (SELECT AVG(karma)
…)` is `Item::karma.gt(avg_karma.scalar())`, and numbers of other types (§3.2). The widening is for comparisons
only. It is a separate trait (`Comparand<X, W>`, with a witness `W`), so a changeset's `set`
takes `Operand`, and a double is never assigned to an
integer column; a `f64` *value* against an integer column (`gt(1.5)`) is still a type error.

Constructors (free functions of `loco_orm::sql`; `S` flows from the arguments):

| Function | SQL | Result type |
|---|---|---|
| `val(v)` | bind parameter | type of `v` |
| `count()` | `COUNT(*)` | `i64` |
| `count_of(e)` / `count_distinct(e)` | `COUNT(e)` / `COUNT(DISTINCT e)` | `i64` |
| `sum(e)` | `SUM(e)`, cast so the type is stable | `i64` for integers, `Decimal` for decimals, `f64` for floats; nullable |
| `avg(e)` / `avg_decimal(e)` | `AVG(e)`; `avg` is cast to a double | `f64` / `Decimal` (of integers and decimals); nullable |
| `min(e)` / `max(e)` | | type of `e`; nullable |
| `min_distinct(e)` / `max_distinct(e)` | `MIN(DISTINCT e)` / `MAX(DISTINCT e)` | type of `e`; nullable |
| `raw::insert_values(t)` / `raw::update(t)` / `raw::select_text()` | `INSERT .. VALUES` with `InsertValue::literal` text unescaped; `UPDATE t SET <text>`; `SELECT` from SQL text | |
| `coalesce(e, value)` / `coalesce_of(a, b)` | `COALESCE` of an expression and a value / of two expressions | type of the first; not null / nullability of `b` |
| `lower(e)` / `upper(e)` | | `String` |
| `trim(e)` / `ltrim(e)` / `rtrim(e)` | strips spaces (U+0020) only, on both dialects | `String` |
| `length(e)` | characters (`char_length` / `length`) | `i64` |
| `concat((a, b, ..))` | `\|\|` | `String` |
| `abs(e)`, `round(e, places)` | | type of `e` |
| `greatest(e, value)` / `least(e, value)` | `GREATEST`/`LEAST`; SQLite scalar `MAX`/`MIN` | type of `e` |
| `date(e)` | UTC calendar date of a timestamp | `Date` |
| `case().when(cond, e).otherwise(e)` | `CASE WHEN` | type of the branches |
| `case_of(x).when(v, e).otherwise(e)` | `CASE x WHEN v` | type of the branches |
| `cast::<T, _>(e)` | `CAST` | `T` |
| `exists(subquery)` / `not_exists(subquery)` | | a `Cond` |
| `excluded(column)` | the row proposed by an upsert (§6.4) | type of the column |
| `row_number()`, `rank()`, `dense_rank()`, `lag(e)`, `lead(e)` | window functions; need `.over(..)` | `i64`; `lag`/`lead`: nullable type of `e` (`lag_by`, `lag_or`, `first_value`, `last_value`, `ntile` are in `loco_orm::expr`) |

Arithmetic: `+ - * / %` between a numeric expression and a value or
another expression (`Post::votes + 1`, `Level::on_hand - Level::reserved`; mixed types: §3.2).

Aggregates (`Expr<Agg<A>, T, N>`; `count()` is `Expr<Agg<()>, i64>`) take
`.filter(cond)` and `.over(window)`:

```rust
impl<A, T, N> Expr<Agg<A>, T, N> {
    pub fn filter<C>(self, cond: Cond<C>) -> Expr<Agg<(A, C)>, T, N>;        // agg FILTER (WHERE cond), both dialects
    pub fn over<S, I>(self, window: Window<S>) -> Expr<Over<S>, T, N> where A: Within<S, I>;
}
pub struct WindowFn<A, T, N> { /* private */ }      // row_number() etc.; not an expression until .over(..)
impl<A, T, N> WindowFn<A, T, N> {
    pub fn over<S, I>(self, window: Window<S>) -> Expr<Over<S>, T, N> where A: Within<S, I>;
}
pub struct Window<S> { /* private */ }               // S: the scope of the query it is used in, inferred
impl<S> Window<S> {
    pub fn new() -> Self;                                                   // OVER ()
    pub fn partition_by<X: Projection<S, I>, I>(self, exprs: X) -> Self;
    pub fn order<O: IntoOrder<S, I>, I>(self, order: O) -> Self;
    pub const fn frame(self, frame: Frame) -> Self;
    pub fn named(name: &'static str) -> Self;                               // OVER "name", defined with Query::window(name, window)
}
pub struct Frame { /* private */ }
impl Frame {
    pub const fn rows(start: Bound, end: Bound) -> Self;      // ROWS BETWEEN start AND end
    pub const fn range(start: Bound, end: Bound) -> Self;
    pub const fn groups(start: Bound, end: Bound) -> Self;
    // `rows_from`, `range_from`, `groups_from`: the start alone (`ROWS 5 PRECEDING`)
}
pub enum Bound { UnboundedPreceding, Preceding(u32), CurrentRow, Following(u32), UnboundedFollowing }
```

`Over<S>` is within scope `S` only, which is what lets `S` be inferred from the
`select` or `order` the function is passed to. `.filter` precedes `.over`
(`agg FILTER (WHERE c) OVER (w)`); both are placed inside the stabilising cast of
`sum`/`avg`. A frame starting at `UnboundedFollowing` or ending at
`UnboundedPreceding` is `Error::Configuration` at render. `Query::window(name, window)` writes
`WINDOW w AS (..)` for `Window::named(name)` (querying guide §171); a `Window` value is also `Clone` and reusable. The SQL is the
same on both dialects (SQLite ≥ 3.30 for `FILTER` and `NULLS FIRST/LAST`).

`case()` and `concat`:

```rust
pub const fn case() -> CaseStart;
impl CaseStart {
    pub fn when<C, V: CaseValue>(self, cond: Cond<C>, value: V) -> Case<(C, V::Scope), V::Type, V::Null>;
}
impl<S, T, N> Case<S, T, N> {
    pub fn when<C, V: Operand<Expr<S, T, N>, T>>(self, cond: Cond<C>, value: V) -> Case<(C, V::Out), T, N::Or<V::Null>>;
    pub fn otherwise<V: Operand<Expr<S, T, N>, T>>(self, value: V) -> Expr<V::Out, T, N::Or<V::Null>>;
    pub fn end(self) -> Expr<S, T, Nullable>;        // no ELSE: NULL when no arm matches
}
pub fn concat<L: ConcatList>(parts: L) -> Expr<L::Scope, String, L::Null>;

// CASE operand WHEN candidate THEN value …
pub const fn case_of<X: IntoExpr>(operand: X) -> CaseOfStart<X>;
impl<X: IntoExpr> CaseOfStart<X> {
    pub fn when<W: Operand<X, X::Type>, V: CaseValue>(self, candidate: W, value: V)
        -> CaseOf<X, (W::Out, V::Scope), V::Type, V::Null>;
}
impl<X: IntoExpr, S, T, N> CaseOf<X, S, T, N> {
    pub fn when<W: Operand<X, X::Type>, V: Operand<Expr<S, T, N>, T>>(self, candidate: W, value: V)
        -> CaseOf<X, (W::Out, V::Out), T, N::Or<V::Null>>;
    pub fn otherwise<V: Operand<Expr<S, T, N>, T>>(self, value: V) -> Expr<V::Out, T, N::Or<V::Null>>;
    pub fn end(self) -> Expr<S, T, Nullable>;
}
```

`case_of(x)` is the form with an operand: each candidate is a value or expression of
`x`'s type, compared with `=`, so a NULL operand matches no arm. It renders
`CASE x WHEN ? THEN ? … [ELSE ?] END` on both dialects.

`CaseValue` is any expression or a plain value (the types `Operand` takes as
literals); the first arm fixes `T`. `Case` is not an expression until `otherwise` or
`end`. `ConcatList` is a tuple of 2–6 pieces, each a text expression, `&str` or
`String`; the result is nullable when any piece is (`||` semantics on both
dialects, not PostgreSQL's NULL-skipping `concat()`).

Bitwise operators, on every expression whose type is `i16`, `i32` or `i64`:

```rust
pub trait Bits: IntoExpr where Self::Type: Integer {
    fn bit_and<V: Operand<Self, Self::Type>>(self, v: V) -> Expr<V::Out, Self::Type, ..>;    // &
    fn bit_or<V: Operand<Self, Self::Type>>(self, v: V) -> Expr<V::Out, Self::Type, ..>;     // |
    fn bit_xor<V: Operand<Self, Self::Type>>(self, v: V) -> Expr<V::Out, Self::Type, ..>;    // PG `#`; SQLite `(a | b) - (a & b)`
    fn bit_not(self) -> Expr<Self::Scope, Self::Type, Self::Null>;                            // ~
    fn shift_left<V>(self, bits: V) -> Expr<V::Out, Self::Type, ..>;     // <<; V: an i32 value or expression
    fn shift_right<V>(self, bits: V) -> Expr<V::Out, Self::Type, ..>;    // >>, arithmetic
}
```

They are methods because `&` and `|` are the `Cond` combinators.

The stored type of a key:

```rust
pub trait RawKey: IntoExpr where Self::Type: KeyType {      // KeyType: Id<M, K>, Raw = K
    fn raw(self) -> Expr<Self::Scope, <Self::Type as KeyType>::Raw, Self::Null>;
}
```

`User::id.raw()` is the same node typed as the key's stored type, so arithmetic,
`sum`/`avg` and `Bits` apply; no SQL changes.

JSON (`Json<T>` and `serde_json::Value` expressions), on both dialects:

```rust
pub trait JsonPath: IntoExpr where Self::Type: JsonType {     // not in the prelude: `use loco_orm::expr::JsonPath`
    // `path`: object keys, outermost first; keys are data, never parsed for dots.
    // NULL when the key is missing or the value is not of that JSON type.
    fn number_at(self, path: &[&str]) -> Expr<Self::Scope, f64, Nullable>;
    fn text_at(self, path: &[&str]) -> Expr<Self::Scope, String, Nullable>;
    fn bool_at(self, path: &[&str]) -> Expr<Self::Scope, bool, Nullable>;
}
```

Array (`Vec<T>` columns, PostgreSQL):

```rust
pub trait Array: IntoExpr where Self::Type: ArrayType {     // ArrayType: Vec<T>, Item = T
    fn contains<V: Operand<Self, Self::Type>>(self, values: V) -> Cond<V::Out>;   // self @> values
    fn overlaps<V: Operand<Self, Self::Type>>(self, values: V) -> Cond<V::Out>;   // self && values
    fn any<V>(self, value: V) -> Cond<V::Out>;      // value = ANY(self); V: an element value or expression
    fn all<V>(self, value: V) -> Cond<V::Out>;      // value = ALL(self); V as for any
    // ArrayFuncs: array_append / array_prepend / array_remove / array_cat / cardinality, as expressions a setter takes
}
```

An array value is `Vec<T>`, `&[T]` or `[T; N]` (and the same of `&str` for
`Vec<String>`). The typed API binds it as PostgreSQL's text form under a cast,
`CAST($1 AS integer[])` — `render` writes the cast itself — while a
raw statement binds it natively. On SQLite the model compiles and every use is
`Error::Unsupported` (`"array columns"` for a bind, a decode or `check_schema`;
`"array operators"` for the operators), decided at run time because one
binary may serve both dialects (§1.3 rule 8).

JSON containment (`Json<T>` columns, PostgreSQL `jsonb`):

```rust
pub trait JsonDoc: IntoExpr where Self::Type: JsonType {
    fn contains<V: Operand<Self, Self::Type>>(self, doc: V) -> Cond<V::Out>;   // self @> doc
}
```

`doc` is a `Json<T>` of the column's own `T` (use `Json<serde_json::Value>` to search by a
fragment). It binds as `jsonb`, never as a literal: `"products"."metadata" @> $1`. On
SQLite the use is `Error::Unsupported { feature: "jsonb containment", .. }`, decided at
render (§1.3 rule 8).

### 3.2 Comparison

```rust
pub trait Compare: IntoExpr {
    // `W` is an inferred witness.
    fn eq<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn ne<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn lt<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn le<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn gt<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn ge<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn between<A, B>(self, low: A, high: B) -> Cond<Self::Scope>          // `x BETWEEN low AND high`, inclusive both ends
        where A: Value<Self, Self::Type>, B: Value<Self, Self::Type>;
    fn in_range<R, V>(self, range: R) -> Cond<Self::Scope>                // any Rust range, as Rails `where(col: range)`; also `not_in_range`
        where R: RangeBounds<V>, V: Clone + Value<Self, Self::Type>;
    fn in_list<L>(self, values: L) -> Cond<Self::Scope>                   // one value is `= v` (Rails); `in_values` always writes `IN`
        where L: IntoIterator, L::Item: Value<Self, Self::Type>;
    fn not_in_list<L>(self, values: L) -> Cond<Self::Scope>
        where L: IntoIterator, L::Item: Value<Self, Self::Type>;
    fn in_list_nullable<L, V>(self, values: L) -> Cond<Self::Scope>       // `None` adds `OR x IS NULL`
        where L: IntoIterator<Item = Option<V>>, V: Value<Self, Self::Type>;
    fn is_null(self) -> Cond<Self::Scope>;
    fn is_not_null(self) -> Cond<Self::Scope>;
    fn is<V>(self, v: Option<V>) -> Cond<Self::Scope>                     // None ⇒ IS NULL, Some(v) ⇒ = v
        where V: Operand<Self, Self::Type, Out = Self::Scope>;
    // NULL-safe comparison. `V`: what `Operand` accepts, or `Option<value>` (None = NULL).
    // PostgreSQL `IS [NOT] DISTINCT FROM`; SQLite `IS NOT` / `IS`.
    fn is_distinct_from<V: NullSafe<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn is_not_distinct_from<V: NullSafe<Self, W>, W>(self, v: V) -> Cond<V::Out>;
    fn asc(self) -> Sort<Self::Scope, (Self::Type, Self::Null)>;
    fn desc(self) -> Sort<Self::Scope, (Self::Type, Self::Null)>;
}
impl<X: IntoExpr> Compare for X {}
// `in_query` / `not_in_query` are `InQuery`'s (§4.9)

pub trait Text: IntoExpr<Type = String> {
    fn like(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope>;      // the caller's wildcards; the database's own LIKE (§7.1): SQLite ignores ASCII case
    fn not_like(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope>;
    fn ilike(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope>;     // ILIKE; SQLite: LOWER(x) LIKE LOWER(p)
    fn not_ilike(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope>; // NOT ILIKE; SQLite: LOWER(x) NOT LIKE LOWER(p)
    fn starts_with(self, literal: impl Into<String>) -> Cond<Self::Scope>;    // no LIKE: % _ \ match themselves; case-sensitive on both dialects
    fn ends_with(self, literal: impl Into<String>) -> Cond<Self::Scope>;
    fn contains(self, literal: impl Into<String>) -> Cond<Self::Scope>;
    fn regexp(self, pattern: impl Into<String>) -> Cond<Self::Scope>;         // PostgreSQL `~`; also `regexp_ci`, `not_regexp`, `not_regexp_ci`
}
// A pattern and, optionally, its escape character: `LikePattern::new("50!%").escape('!')`
// renders `LIKE ? ESCAPE ?`. `&str`, `String` and `&String` convert to a pattern with no
// ESCAPE clause; nothing is emitted that the caller did not ask for.
pub struct LikePattern { /* private */ }
pub fn sanitize_like(text: &str, escape: char) -> String;     // for building a pattern passed to like(); `LikePattern::literal(text, escape)` does both
```

`Operand<X, T>` (a value **or** an expression of type `T`) and `Value<X, T>` (a value
only) are hidden traits. There is one accepted Rust type per SQL type, plus borrowed
forms: `i32` for `i32`; `&str`, `String`, `&String` for `String`; `Id<M, K>` for
`Id<M, K>`; `Timestamp` for `Timestamp`; a `#[db_enum]` value for its enum; and so
on. One impl per type is what makes an integer literal infer the column's width and
what makes `Post::votes.gt("ten")` a compile error (§15, probe p1) and
`Post::created_at.gt(5)` one too (p7). There are no string parses, and no widenings but the
numeric ones below. A value outside the column's range cannot be written (an overflowing literal
is a compile error); an in-range value that matches nothing is an ordinary miss
(`NotFound`, `None`, `false`), with no range pre-check (Rails "large number").

Names follow `PartialOrd` (`lt`, `le`, `gt`, `ge`), not SQL folklore (`lte`, `gte`).

`eq` on a nullable column takes the inner type: `Post::body.eq("x")`. Passing
`None` is a compile error; write `is_null()`, or `is(v)` for a value that may be `None`. Rails: `where(body: nil)`
silently becomes `IS NULL`; in Rust the two are different types and the choice is
visible.

`in_list` of an empty list is the constant false (no SQL error, and a query whose
whole filter is constant false sends nothing, except a `Select` whose list may hold an aggregate and has
no column outside one, without `group`, which is sent because it returns one row); `not_in_list` of an empty list is
constant true. A statement whose lists pass the driver's variable limit is sent with the values of its
`IN` lists written as literals (§4.9.1), never as an error.

Tuples compare as row values: `(Rate::base, Rate::quote, Rate::day).in_list(keys)`. One tuple renders as `a = ? AND b = ?` (`NOT (..)` for `not_in_list`), as Rails does; two or more stay `(a, b) IN (..)`. `gt`, `ge`, `lt` and `le` compare a tuple with one tuple of values as a row value, `(a, b) > (?, ?)`: the keyset predicate (guide §410).

Numeric promotion (guide §411): `+ - * / %` with a decimal or `f64` on the left accepts an integer column or expression on the right, typed as the decimal/`f64` side and rendered as the plain operator; an integer column or expression is an `Operand` where a decimal or `f64` is expected (lossless, never the reverse). `gt`/`ge`/`lt`/`le` also compare integer columns or expressions of different widths (`i16`/`i32`/`i64`) in either direction.

Numeric pairs (guide §412): integer-left × decimal/`f64`, decimal × `f64` arithmetic (`ArithRhs`/`Common`: equal types stay, int→decimal→`f64`), `eq`/`ne` across integer widths, and decimal vs `f64` comparisons need no `cast`; the SQL is the bare operator. Mixed integer widths in arithmetic (`Common`: the wider width) and decimal/`f64` value literals against the other numeric type (`Comparand<_, Numeric>` for values, guide §413) need no `cast` either.

### 3.3 Conditions

```rust
pub struct Cond<S> { /* private */ }
impl<S> Cond<S> {
    pub fn always() -> Self;                       // `TRUE` (both dialects); the identity for &
    pub fn never() -> Self;                        // `FALSE`; the identity for |
    pub fn all_of<I: IntoIterator<Item = Cond<S>>>(conds: I) -> Self;   // AND; empty ⇒ always (named so `all`/`any` keep one meaning each)
    pub fn any_of<I: IntoIterator<Item = Cond<S>>>(conds: I) -> Self;   // OR; empty ⇒ never, written `1=0`
}
impl<A, B> BitAnd<Cond<B>> for Cond<A> { type Output = Cond<Union<A, B>>; }   // a & b
impl<A, B> BitOr<Cond<B>>  for Cond<A> { type Output = Cond<Union<A, B>>; }   // a | b
impl<S> Not for Cond<S> { type Output = Cond<S>; }                            // !a
impl RawCond { pub fn cond<S>(self) -> Cond<S>; }                             // `raw::condition("a > ?").bind(1)`, §4.12
```

The operators are the one binary spelling: `&` and `|` also join conditions of
different scopes (the result reads both). There are no `both`, `either`,
`Cond::and` or `Cond::or`.

`S` is the scope the condition reads: `Cond<Post>` for conditions on `posts`,
`Cond<(Post, User)>` when it reads two tables (a column-to-column comparison across
models produces this directly; `V::Out` in §3.2 denotes that: the left side's scope for a
value, the pair for an expression of another model). `Union<A, B>` is the same rule for
`&` and `|`: two conditions on the same model stay `Cond<Post>`, so
`fn recent() -> Cond<Post> { a & b }` type-checks; different scopes give the pair
`Cond<(A, B)>`. `!` keeps the scope. Sameness is decided on a type-level key
`#[model]` derives from the table name (`ScopeKey`, hidden), so no specialisation is
needed; a tuple, `Opt<_>` or `Agg<_>` scope never merges and gives the pair.
`all_of`/`any_of` fold an iterator of same-scope conditions; `all_of([])` is
`always()`, `any_of([])` is `never()`, and a constant side is simplified before
rendering, so `any_of([])` makes the query an empty set that sends no statement.
`Option<Cond<S>>` is accepted wherever a condition is (`None` adds nothing), which is
how optional filters compose without a mutable builder. Because a `None` leaves the
query unfiltered, `delete_all` and `update_all` on a query with no filter return
`Error::UnfilteredWrite` unless the query says `.all_rows()`.

A `Cond<S>` is also an expression of type `bool` (`IntoExpr<Type = bool>`), so it can
be selected and grouped: `group(customer_id.is_null())`,
`select((device, country_code.is_not_null()))`. It reads back as `bool` on both
dialects.

### 3.4 Scope checking

```rust
pub trait Within<S, I> { type Null: Nullability; }     // Nullable for a left-joined table
pub trait IntoCond<S, I> { /* hidden */ }               // Cond<T>, Option<Cond<T>>, raw::RawCond
```

`T: Within<S, I>` holds when every model in `T` is in scope `S`; `I` is an inferred
position witness and is never written. A query over `Post` has scope `Post`; each
join appends a model: `(Post, User)`, `(Post, User, Comment)`, up to 8 (a column of a ninth table does not compile, so neither does a `join_on` to one). A
left-joined model is recorded as `Opt<User>` so that projecting one of its columns
yields `Option<T>`. `filter`, `order`, `group`, `having`, `select` all take
arguments bounded by `Within<S, I>`.

Using a column of a model that is not in the query is a compile error (probe p3).
A model can appear once per scope; a second occurrence needs an alias (§4.4).

---

## 4. Queries

### 4.1 `Query<M, S = M, L = ()>`

`M` is the model returned, `S` the scope, `L` the set of loaded relations. A query is
a value: cloneable, inert until a terminal method is awaited, usable as a subquery.

```rust
impl<M: Model, S, L> Query<M, S, L> {
    // -- refine
    pub fn filter<C, I>(self, cond: C) -> Self where C: IntoCond<S, I>;
    pub fn order<O, I>(self, order: O) -> Self where O: IntoOrder<S, I>;      // appends
    pub fn reorder<O, I>(self, order: O) -> Self where O: IntoOrder<S, I>;    // replaces
    pub fn reverse_order(self) -> Self;      // flips each term and swaps nulls_first/last; unordered ⇒ implicit order and key DESC; unordered and keyless ⇒ Err(IrreversibleOrder) at the terminal; also on Select<S, T>
    pub fn limit(self, n: u64) -> Self;
    pub fn offset(self, n: u64) -> Self;
    pub fn distinct(self) -> Self;                                           // `distinct_on(exprs)`: PostgreSQL
    pub fn scope(self, f: impl FnOnce(Self) -> Self) -> Self;                // apply a reusable refinement
    pub fn none(self) -> Self;
    // -- combine with another query of M (querying guide §54, §77)
    pub fn merge<O>(self, other: O) -> Query<M, S, ..>;
    pub fn or<S2, L2>(self, other: Query<M, S2, L2>) -> Self;                // also `and`; the two must differ only in their conditions
    pub fn rewhere<C, I>(self, cond: C) -> Self where C: IntoCond<S, I>;     // also `invert_where`, `unscope(..)`, `only([..])`
    // -- soft delete (only when M has #[soft_delete])
    pub fn with_deleted(self) -> Self where M: SoftDelete;
    pub fn only_deleted(self) -> Self where M: SoftDelete;
    // -- locking (§4.8): a Locked query runs only on a Lockable executor
    pub fn lock(self) -> Locked<M, S, L>;                                    // FOR UPDATE
    pub fn for_no_key_update(self) -> Locked<M, S, L>;
    pub fn for_share(self) -> Locked<M, S, L>;
    pub fn for_key_share(self) -> Locked<M, S, L>;
    // -- joins (§4.4)
    pub fn joins<R>(self, relation: R) -> Query<M, S::Plus<R::Target>, L> where R: Relation, R::Source: Within<S, _>;
    pub fn left_joins<R>(self, relation: R) -> Query<M, S::Plus<Opt<R::Target>>, L> where R: Relation, R::Source: Within<S, _>;   // `left_outer_joins` is the same
    pub fn join_on<N: Model, T, I>(self, on: Cond<T>) -> Query<M, S::Plus<N>, L> where T: Within<S::Plus<N>, I>;
    pub fn left_join_on<N: Model, T, I>(self, on: Cond<T>) -> Query<M, S::Plus<Opt<N>>, L> where T: Within<S::Plus<N>, I>;
    // -- table aliases: `alias!(pub Above = Item as "above");` declares a type
    //    `Above: TableAlias<Model = Item>`; `Above::col(Item::name)` is
    //    `Expr<Above, String>` (`"above"."name"`). Renders `JOIN "items" AS "above" ON …`.
    pub fn join_as<A: TableAlias, T, I>(self, on: Cond<T>) -> Query<M, S::Plus<A>, L> where T: Within<S::Plus<A>, I>;
    pub fn left_join_as<A: TableAlias, T, I>(self, on: Cond<T>) -> Query<M, S::Plus<Opt<A>>, L> where T: Within<S::Plus<A>, I>;   // also `right_join_as`, `full_join_as`
    pub fn correlate<O: Model>(self) -> Correlated<O, S::Plus<O>>;           // §4.9
    // -- loading (§5.3); not available after select()
    pub fn includes<P: Preload<M>>(self, relation: P) -> Query<M, S, (P::Spec, L)>;   // also `preload`; `eager_load` loads with a LEFT JOIN
    pub fn with_count<R>(self, relation: R) -> Query<M, S, (WithCount<R>, L)>;
    // -- projection and grouping (§4.6)
    pub fn select<P, I>(self, projection: P) -> Select<S, P::Output> where P: Projection<S, I>;
    pub fn select_as<T: ProjectionOf<M>>(self) -> Select<S, T>;
    pub fn group<G, I>(self, keys: G) -> Grouped<S, M, G::Output> where G: Projection<S, I>;
    // -- set operations (same M; each arm keeps its own joins and filters)
    pub fn union<S2, L2>(self, other: Query<M, S2, L2>) -> Query<M, M, L>;
    pub fn union_all<S2, L2>(self, other: Query<M, S2, L2>) -> Query<M, M, L>;
    pub fn intersect<S2, L2>(self, other: Query<M, S2, L2>) -> Query<M, M, L>;
    pub fn except<S2, L2>(self, other: Query<M, S2, L2>) -> Query<M, M, L>;
    //    Rendered bare (`a UNION b`) while the result has no clause of its own, and as a
    //    derived table named for the model (`SELECT cols FROM (a UNION b) AS "posts" …`) once it has.
    // -- CTEs (§4.11)
    pub fn with_cte<N, S2, L2>(self, cte: &Query<N, S2, L2>) -> Self;
    // -- inspection
    pub fn to_sql(&self, dialect: Dialect) -> Result<String>;
}
```

(`_` in a bound stands for the inferred witness of §3.4.)

### 4.2 Terminals

All take `&E where E: Executor` in the sketch (left out by a caller, or named with `.on(&e)`) and answer `Result<..>`.

| Method | Returns | Notes |
|---|---|---|
| `all(db)` | `Vec<L::Output>` | `Vec<M>` when nothing is loaded, `Vec<M::Loaded<L>>` otherwise |
| `first(db)` | `Option<..>` | adds the implicit order (`implicit_order_column`, then the primary key) when the query has none; `M: Ordered` |
| `last(db)` | `Option<..>` | reverses the order (primary key when none); `M: Ordered`; without a key, `last_in_order(order)` / `first_in_order(order)` name one |
| `first_n(n, db)`, `last_n(n, db)` | `Vec<..>` | Rails `first(n)`/`last(n)`: `LIMIT n` in SQL, order as `first`/`last`; `last_n` returns the rows in the query's order |
| `nth(i, db)`, `nth_last(i, db)` | `Option<..>` | Rails `second`..`fifth` (`nth(1)`..`nth(4)`) and `second_to_last`, `third_to_last` (`nth_last(1)`, `nth_last(2)`): `OFFSET i LIMIT 1` in `first`'s / `last`'s order; the Rails names exist too |
| `find_by(cond, db)` | `Option<..>` | `filter(cond).take(db)`: `LIMIT 1` with no added order |
| `first_or_create(new, db)` | `(M, bool)` | §6.1; `bool` = created |
| `sole(db)` | the row | `Err(NotFound)` for zero rows, `Err(MultipleRows)` for more than one (fetches at most 2) |
| `find(key, db)` | the row | the query's filters **and** the key; `Err(NotFound)`; `M: Keyed` |
| `count(db)` | `i64` | `COUNT(*)`; with `distinct()`, or an `eager_load` of a `has_many`, `COUNT(DISTINCT key)`; ignores order and preloads; honours `limit`/`offset` (`SELECT COUNT(*) FROM (… LIMIT n OFFSET m)`); a constant-false filter returns 0 without a statement |
| `exists(db)` | `bool` | `SELECT 1 … LIMIT 1`; a `distinct()` query with an `offset` counts whole distinct rows (keeps its columns and the offset), so `left_joins(..).distinct().offset(n).exists()` is true only past the nth distinct row (guide §39) |
| `ids(db)` | `Vec<M::Key>` | `M: Keyed` |
| `paginate(page, page_size, db)` | `Page<..>` | §4.7 |
| `keyset(&ks)` | `KeysetQuery<..>` | §4.7 |
| `size(db)`, `is_empty(db)`, `many(db)`, `has_none(db)`, `exactly_one(db)`, `take(db)`, `load(db)` | `usize`, `bool`, `Option<..>`, `Loaded<..>` | relation state: `size` is `COUNT` (a limit applies); `is_empty`/`has_none` one `SELECT 1 .. LIMIT 1`; `many`/`exactly_one` count at most two; `take` is `LIMIT 1` with no added order; `load` returns the `Loaded` rows, whose `size`/`any`/`many`/`reset` send nothing. `update_all` with nothing to set is `Error::Configuration` |
| `Select::size(db)`, `is_empty(db)`, `many(db)` | `usize`, `bool` | the same predicates on a relation that carries a `select(..)`: `COUNT(*)` over the select as it is, `SELECT 1 .. LIMIT 1`, a count capped at two |
| `from_query(inner)` | `Query` | Rails `Model.from(relation, table_name)`: the rows come from `inner` (a query of the same model) as a derived table aliased as the model's table |
| `create_or_find_by` reads back with `rewhere` | `(M, bool)` | after a unique collision the row is read with the condition replacing the query's own conditions on the same columns (Rails `rewhere(attributes).take!`); a failed validation is returned as it is |
| `first_or_create_many(shapes, db)`; `change().touch_all(time, db)`, `.touch_all_columns(cols, time, db)` | `Vec<M>`; `u64` | Rails `first_or_create([..])` (the first row alone, else `create_all`); `touch_all(:created_at, time:)`: the named stamp columns and the managed `updated_at` ones, one `UPDATE .. WHERE` |
| `in_batches()`, `find_each(db, f)`, `find_in_batches(db, f)` | `InBatches<..>`, `u64` | §4.10 |
| `stream(db)` | `RowStream<M>` | §4.10; no joins, no loads |
| `change()` | `PostChangeset<ManyRows>` | bulk update, §6.3; joins are allowed |
| `to_sql_inline(dialect)` | `Result<String>` | Rails `to_sql`: the SQL with every value written in place as a literal, for logs and tests; a read of all the model's columns is `"t".*`. `to_sql` keeps the placeholders. `invert_where()` is `NOT (all conditions)` (Rails `invert_where`), and a single condition takes the opposite operator, as `!cond` does |
| `update_all(db)` over `group`/`having`, joins | `u64` | a grouped query is `WHERE key IN (SELECT key .. GROUP BY .. HAVING ..)` (`Grouped::change()`; a `having` is the filter `UnfilteredWrite` wants); joins without a limit, offset or grouping are Rails' `UPDATE t AS alias SET .. FROM t <joins> WHERE .. AND t.key = alias.key` (PostgreSQL: no `AS`), so a SET value may read a joined table: `.change().set(Toy::name, joined::<Toy, _>(Pet::name))`; `coalesce_of(a, b)` is `COALESCE(a, b)`. `update_all` and `touch_all` move a `#[lock_version]` up by one. `unscope(Clause::With)` drops the query's common table expressions. An `order` with no limit stays in the key subselect (`WHERE key IN (SELECT key .. ORDER BY ..)`), and `change().rekey_with(expr)` writes a single-column key (`id = id + 1`). Tuples of 2-4 expressions compare as row values: `(Topic::title, Topic::author_name).in_list([(a, b)])`. A `#[polymorphic]` field has `eq`, `any_of([..])`, `is_a::<M>()` and `in_query::<M>(select)` |
| `delete_all(db)` | `u64` | rows deleted; soft-delete models: sets the marker (use `force_delete_all` to remove). With `order` + `limit` it is rendered as `WHERE key IN (SELECT key … ORDER BY … LIMIT n)`, like `update_all` (§6.3); the model needs a key then. Joins, `offset` and `group`/`having` (`Grouped::delete_all`) render the same `key IN (SELECT key …)` form (row values for a composite key); preloads are ignored; `distinct`, a set operation, a derived table or a CTE is `Error::Unsupported` for both (Rails 8.1 refuses `delete_all` with `distinct` or `with`, and warns for `update_all`); `M: Writable`, so a `#[cte]` or view query has no `delete_all` |
| `force_delete_all(db)` | `u64` | `M: SoftDelete` |
| `scalar()` | scalar subquery expression | on `Select<S, T>` with a single column, §4.9 |
| `explain(db)` | `String` | the dialect's `EXPLAIN` text |
| `to_sql(dialect)` | `Result<String>` | SQL text with placeholders, not a future and no executor; `Err(Unsupported)` exactly when the terminal would fail to render. For logs and tests, never for execution; `to_sql_with_binds(dialect)` adds the values |

### 4.3 Ordering

```rust
pub struct Sort<S, K = ()> { /* private */ }     // loco_orm::Sort; `K` is the type it orders by, for a keyset cursor
impl<S, K> Sort<S, K> {
    pub const fn nulls_first(self) -> Self;
    pub const fn nulls_last(self) -> Self;
}
impl<M: Model, S, L> Query<M, S, L> {          // Rails `in_order_of`: WHERE expr IN (..) ORDER BY CASE WHEN expr = v0 THEN 1 …
    pub fn in_order_of<X, V, W, I>(self, column: X, values: V) -> Self
        where X: IntoExpr, X::Scope: Within<S, I>, V: IntoIterator, V::Item: NullSafe<X, W>;
}                                              // `in_order_of_unfiltered` keeps the other rows
```

`order` takes one `Sort`, a bare expression (ascending), or a tuple of up to 8.
`nulls_first`/`nulls_last` render natively on both dialects. A `#[db_enum(text)]` column sorts as text; use
`.in_order_of(Post::status, [Status::Draft, Status::Scheduled, Status::Published])` for declaration order.

### 4.4 Joins and aliases

`joins(Post::author)` joins through a declared relation; the `ON` clause is the
relation's key equality, target column first as Rails renders it
(`"authors"."id" = "posts"."author_id"`) (plus the target's soft-delete filter). `join_on::<N, _, _>(cond)`
joins any model on any condition whose scope is within the extended scope — the
form for joins that have no foreign key (legacy tables, event tables). Joining a
`through` relation (nested or not) emits one `INNER`/`LEFT` join per link of the chain,
but only the target enters the scope; join an intermediate model itself to filter on
it. `join_unscoped(rel)` is the same `INNER` join without the target's `default_scope` (an STI `type IN` and the soft-delete term stay; `left_join_unscoped(rel)` is the `LEFT` form; both drop the scope's own joins too); `related_unscoped(rel)` and `includes(rel.unscoped())` do the same for a read and an include (Rails `Klass.unscoped { Post.joins(:assoc) }`).
`eager_load(rel)` is Rails': a `LEFT JOIN` whose target is read from the same statement (guide §78).
A relation joins `INNER` or `LEFT`; `right_join_as` and `full_join_as` (`RIGHT`/`FULL OUTER JOIN`) take an alias and a condition.

A model joined to itself needs an alias, declared once:

```rust
alias!(pub Manager = Employee as "managers");         // a type implementing TableAlias<Model = Employee>
let q = Employee::query()
    .join_as::<Manager, _, _>(Employee::manager_id.eq(Manager::col(Employee::id)))
    .select((Employee::name, Manager::col(Employee::name)));
// … FROM "employees" INNER JOIN "employees" AS "managers" ON "employees"."manager_id" = "managers"."id"
```

`Manager::col(c)` is the aliased column, an `Expr<Manager, C::Type, C::Null>`; the
alias is a member of the scope exactly as a joined model is, so it is `Opt` after
`left_join_as` and unreadable in a query that has not joined it. The SQL name is
written in the declaration because a Rust type name is not a table name. An alias is
joined on an explicit condition, or along a relation with
`join_alias::<A, _, _>(Employee::manager)` / `left_join_alias` (`ON "managers"."id" =
"employees"."manager_id"`), and from an aliased table with `join_alias_from::<F, A, _, _>`;
the relation must be one link. An alias of the table the query starts from is `from_alias::<A>()`.

### 4.5 Scopes

A scope is a function. Condition scopes are `fn published() -> Cond<Post>`; query
scopes are `fn recent(q: Query<Post>) -> Query<Post>` applied with `.scope(recent)`.
Rails `scope :published, -> { … }` is `#[scope]` on such a function inside a
`#[scopes] impl Post` block: each one becomes a model static (`Post::published()`, from
`Post::query()`) and a method of one generated `PostScopes` trait on the query type, so
scopes chain in any order and mix with the builder: `Post::published().recent().limit(5)`,
`Post::query().min_votes(3)`. The body stays a hidden associated function; there is no
registry and the expansion is two forwarders and one trait method per scope, with no
generic impls. All scopes of one block take the same query type; a scope cannot share a
column's name (both are associated items); callers in another module import `PostScopes`
to chain. `#[scope]` outside a `#[scopes]` block does not compile.

A default scope is typed and named on the model: `#[model(default_scope = f)]`, `f: fn(Query<M>) -> Query<M>`; `default_scope_all_queries = f` also scopes a record's own update, delete and reload (Rails `all_queries: true`). It applies to `Query::new`/`query()`, count, `update_all`, `delete_all` and association load and preload, and its equality conditions are the default values of a new row. `Model::unscoped()` and `.unscope(Clause | column | tuple)`, `unscope_joins()`, `unscope_loads()` take it off. A model may also name a default load list, `#[model(default_load = [rel, ..])]` (`Model::DefaultLoads`): `query()`, `filter()` and `none()` return `Query<M, M, M::DefaultLoads>`, `unscoped()` and `Query::unscope_loads()` drop it, and a default scope may join: `default_scope = |q| q.joins(..).filter(..)` (a closure, or a fn returning `Query<M, impl Sized>`, guide §355). The join is on every read, `update_all`/`delete_all` rewrite it to a key subselect, `unscoped()` drops it, and a join to a scoped model carries the target's scope join and filter in its ON. Soft delete is built in (§6.7).

Single-table inheritance is typed: a `#[db_enum]` of class names (`#[stored("Firm")]`), a base model with `#[model(sti(column = type_))]`, one model per subtype with `sti(column = type_, kinds = [Own, Descendants..])` and a closed `#[sti_enum(base = B, kind = Kind, column = f)]` family. A subtype's queries carry `WHERE type IN (..)` (also `unscoped()`), its create writes its own kind, the base's `sti(column = type_, default = Kind::A)` is the kind a create starts with when it names none (Rails' `inheritance_column` default), `becomes::<T>()` / `becomes_as::<T>()` read a row as a sibling, and an unknown discriminator is `Error::Decode`.
STI second pass: a link to a subtype (join, preload, through hop) carries the subtype's `type IN (..)` as part of its scope, not only `related`; `Query::widen::<N>()` reads a query of a subtype as a query of a model over the same table (`Post::filter(..).or(SpecialPost::query().widen())`); `Query::create`, `insert_all` and `upsert` write the subtype's own discriminator unless the row sets one.

Relation surface: `rewhere(cond)` replaces every earlier condition on the columns `cond` tests; `create_with` / `scope_for_create` start a new row; `related(rel).unscope(Target::col)` reads a link without the target's default-scope condition on `col`; `regroup(keys)` replaces a grouping; `extending::<Ext>()` records an `Extension` marker (`extensions()`, `is_extended_by::<Ext>()`; a merge unions them); the methods themselves are a trait the application implements for `Query<M, S, L>` (guide §117).

### 4.6 Projections and grouping

```rust
impl<S, T> Select<S, T> {
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<T>>;
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<T>>;
    pub async fn one<E: Executor>(self, db: &E) -> Result<T>;          // NotFound, MultipleRows
    /// Does the select return a row at all (offset included)? A grouped select asks whether
    /// a group is left after `HAVING`.
    pub async fn exists<E: Executor>(self, db: &E) -> Result<bool>;
    pub async fn count<E: Executor>(self, db: &E) -> Result<i64>;      // the values of one selected column, NULLs left out
    pub async fn size<E: Executor>(self, db: &E) -> Result<usize>;     // the rows
    pub fn filter<C, I>(self, cond: C) -> Self where C: IntoCond<S, I>;
    pub fn order<O, I>(self, order: O) -> Self where O: IntoOrder<S, I>;
    pub fn limit(self, n: u64) -> Self;
    pub fn offset(self, n: u64) -> Self;
    pub fn distinct(self) -> Self;                                     // `DISTINCT ON` is `Query::distinct_on(exprs)`: PostgreSQL, else Unsupported
    pub fn union<S2>(self, other: Select<S2, T>) -> Self;              // also `union_all`, `intersect`, `except`
    pub fn scalar(self) -> Expr<(), U, Nullable>;                      // single-column selects only, §4.9
}
impl<S, M, K> Grouped<S, M, K> {                                       // K: the type of the grouping keys
    pub fn having<C, I>(self, cond: C) -> Self where C: IntoCond<S, I>;
    pub fn select<P, I>(self, projection: P) -> Select<S, P::Output> where P: Projection<S, I>;
    pub async fn count<E: Executor>(self, db: &E) -> Result<HashMap<K, i64>>;   // also `sum`, `average`, `minimum`, `maximum` of an expression
}
```

A projection is one expression or a tuple of up to 16 (9 to 16 built; std's `Debug`, `PartialEq` and `Clone` stop at 12-tuples, so the rows of a 13 to 16 entry projection cannot be `assert_eq!`'d or `{:?}`'d as a whole); its output is the tuple of
their Rust types, `Option<T>` where the expression is nullable or comes from a
left-joined model:

```rust
let per_author: Vec<(Id<User>, i64)> = Post::query()
    .group(Post::author_id)
    .select((Post::author_id, count()))
    .all().on(&db).await?;
```

A whole record is not an entry of a projection (`(Post, User)` does not compile). To read a record
beside others, load the relation (§5.3); beside some expressions, `eager_load(..).all_with(exprs)`
gives `Vec<(record, values)>` (§4.6.2).

Named projections for wide tables:

```rust
#[projection(Customer)]
pub struct CustomerLine { pub custno: String, pub name: String, pub city: Option<String> }
let lines: Vec<CustomerLine> = Customer::query().select_as::<CustomerLine>().all().on(&db).await?;
```

`#[projection(M)]` checks at compile time that each field names a column of `M` with
exactly that type. Rails: `select(:a, :b)` returns partially filled models whose
other attributes raise when read; Loco returns a different type that has only what
was selected.

`pluck(exprs)` and `pick(exprs)` are Rails' names for `select(exprs).all()` and `.first()`; over the
`eager_load` of a `has_many`, `pluck` answers one entry per joined row and `select` one per record.

Select-list names. `Alias` is implemented for every `IntoExpr`:

```rust
pub trait Alias: IntoExpr {
    fn as_<C: Column<Type = Self::Type>>(self, name: C) -> Expr<Self::Scope, Self::Type, Self::Null>;
}
pub fn aliased<C: Column>(name: C) -> Expr<(), C::Type, C::Null>;
```

`e.as_(Shape::total)` renders `e AS "total"` as a select-list entry and plain `e`
anywhere else; `aliased(Shape::total)` renders the bare name `"total"` and is meant
for `order`. The name is a column marker (of any model; typically a shape model
declared for the query), so no column name is ever a string, and the expression's
type must equal the column's. A name no select-list entry carries is the database's
error.

### 4.7 Pagination and calculations

`Query::sum(expr, db)` / `minimum` / `maximum` / `average` (Rails `sum(:col)`, `minimum`,
`maximum`, `average`) run one aggregate over the matching rows and answer `Option<_>`:
`sum` is the column's `Summable::Sum` (integers widen to `i64`), `Some(0)` over no rows as in Rails;
`minimum` / `maximum` the column's own type and `average` an `f64`, `None` over no rows. The query's order is
dropped (a grouped database rejects it); `distinct()` makes `sum` and `average` those of the distinct values.
`calculate(aggregate, db)` runs any one aggregate. `select((sum(x),))` decodes to `(Option<T>,)`:
a one-element tuple is a projection.

`Query::find_or_create_by(condition, new, db) -> (M, bool)` reads first and creates on a
miss (`bool` is "created"); `create_or_find_by` inserts first, and when a unique index says the row
exists reads the one matching `condition`. The insert of both
runs in a savepoint when the executor is a transaction, so the failed insert leaves it
usable, and both survive a race when that index exists: `find_or_create_by` reads back the row
another transaction committed in between, as Rails does.

```rust
pub struct Page<T> { pub items: Vec<T>, pub page: u64, pub page_size: u64, pub total_items: u64, pub total_pages: u64 }
impl<T> Page<T> {
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U>;
}

pub struct Keyset<M, C> { /* private */ }                    // C = the cursor tuple
impl<M: Keyed, C> Keyset<M, C> {
    pub fn by<T: KeyTerms<M, Cursor = C>>(terms: T) -> Self;   // one to four: (Post::created_at.desc(), Post::id.desc())
}                                                            // `by_unique`: another unique column than the key
impl<M: Model, S, L, C> KeysetQuery<M, S, L, C> {
    pub fn after(self, cursor: impl Into<Option<C>>) -> Self;
    pub fn limit(self, n: u64) -> Self;
    pub async fn page<E: Executor>(self, db: &E, cursor_of: impl Fn(&L::Output) -> C) -> Result<KeysetPage<L::Output, C>>;   // `page`, and `all` for the rows alone
}
pub struct KeysetPage<T, C> { pub items: Vec<T>, pub next: Option<C> }
```

`paginate` runs the count and the page as two statements on the same executor; pages
are 1-based; `page = 0` is page 1 and `page_size = 0` is 1 (kaminari, Loco's `PaginationQuery`), never an error. A keyset
must name every column of the primary key, so that the order is total: `Keyset::by` without one is
`Error::Configuration` when the query runs. A nullable column sorts its NULLs last unless the term says
`nulls_first`, and its cursor value is an `Option`. It renders as the expanded
`a < ? OR (a = ? AND b < ?)` form, which is correct for mixed directions on both
dialects. The cursor type is the tuple of the order columns' types, so a
cursor from one ordering cannot be passed to another.

### 4.8 Locking

```rust
pub struct Locked<M, S = M, L = ()> { /* private */ }
impl<M: Model, S, L> Locked<M, S, L> {
    pub const fn skip_locked(self) -> Self;
    pub const fn nowait(self) -> Self;
    pub fn unlocked(self) -> Query<M, S, L>;
    pub fn to_sql(&self, dialect: Dialect) -> Result<String>;
    pub async fn all<E: Lockable>(self, db: &E) -> Result<Vec<..>>;
    pub async fn first<E: Lockable>(self, db: &E) -> ..;   // Option<..>
    pub async fn one<E: Lockable>(self, db: &E) -> ..;
}
impl<M: Keyed, S, L> Locked<M, S, L> {
    pub async fn find<E: Lockable>(self, key: impl Into<M::Key>, db: &E) -> ..;
}
```

`lock()` (`FOR UPDATE`), `for_no_key_update()`, `for_share()`, `for_key_share()` refine a
query into a `Locked`, which has only the row-returning terminals: `count`, `exists`
and the writes are not available on it (a compile error). The terminals require
`E: Lockable` — `Db`, `Connection`, `Transaction`, `Savepoint` — so a lock on a
`Replica` is a compile error whose first line is
`` `Replica` cannot take row locks; … ``. PostgreSQL renders the clause;
with joins it is `FOR UPDATE OF <table>` so only the queried table's rows are
locked (the nullable side of an outer join cannot be). There, a lock on a
`distinct`, grouped or derived select (a set operation is one) is `Error::Unsupported`.
SQLite has no row locks: the clause renders as nothing, as it does in Rails, and
the statement runs, `skip_locked` and `nowait` are no-ops, and `with_lock`-style
code is portable. A SQLite transaction takes the write lock at `BEGIN` (`BEGIN IMMEDIATE`, Rails'
default) unless `TxOptions::deferred()` says otherwise (§7.3).

### 4.9 Subqueries

```rust
pub trait InQuery: Compare {             // blanket for every comparable expression; in the prelude
    fn in_query<Q, I>(self, query: Q) -> Cond<Self::Scope> where Q: ValuesOf<Self::Type, I>;
    fn not_in_query<Q, I>(self, query: Q) -> Cond<Self::Scope> where Q: ValuesOf<Self::Type, I>;
}
pub fn exists<Q: Subquery>(query: Q) -> Cond<Q::Out>;
pub fn not_exists<Q: Subquery>(query: Q) -> Cond<Q::Out>;
pub struct Correlated<O, S> { /* private */ }
impl<O, S> Correlated<O, S> { pub fn filter<C, I>(self, cond: C) -> Self where C: IntoCond<S, I>; }
// a one-expression select as one value, and a select with no FROM
impl<S, T> Select<S, T> { pub fn scalar(self) -> Expr<(), U, Nullable>; }   // T is U or Option<U>
// one value over the enclosing table `O`
impl<O, S> Correlated<O, S> { pub fn scalar<X, I>(self, expr: X) -> Expr<O, X::Type, Nullable> where X: IntoExpr, X::Scope: Within<S, I>; }
pub fn select<P: Projection<(), I>, I>(projection: P) -> Select<(), P::Output>;
```

`in_query` takes a one-column `Select<S, T>` (or `Select<S, Option<T>>`) whose type
is the left side's; any other select is a compile error,
`` `…` is not a one-column select of `T` ``. `select.scalar()` is the
select as one value, `(SELECT …)`: an expression of the selected type, always
nullable (no row is NULL), with scope `()`, so it is an operand, a projection entry or
a `set` value in any query: `Item::filter(Item::price.gt(mug_price.scalar()))`. It
takes a select of exactly one expression (anything else has no `scalar`), and it
reads nothing from the enclosing query: the correlated form is `correlate::<Outer>().filter(..).scalar(expr)`. More than one row is the database's error on PostgreSQL; SQLite
takes the first. The free function `select(exprs)` is a statement with no
`FROM`: its expressions have scope `()`, so they are values, `exists(..)` conditions
and scalar subqueries, never a table's columns: `select(exists(q)).one()` is
`SELECT EXISTS(SELECT 1 FROM …)`. A condition selected as a value is
`Option<bool>`. `exists(query)`/`not_exists(query)` take a `Query`,
a `Select` or a `Correlated`; an uncorrelated subquery gives `Cond<()>`, which joins
any scope. Both fold an empty-set subquery (`none()`, a constant-false filter,
`limit(0)`) to a constant, and drop an order that has no limit or offset. A
subquery that refers to the enclosing query's table must say so:

```rust
let captured = Payment::query()
    .correlate::<Order>()                                    // Order's columns are in scope, not joined
    .filter(Payment::order_id.eq(Order::id) & Payment::kind.eq(PaymentKind::Capture));
let pending = Order::filter(Order::status.eq(OrderStatus::Pending) & not_exists(captured));
```

`correlate::<O>()` returns a `Correlated<O, S + O>`: it has no terminals (it cannot
run alone), its `filter` type-checks against both tables, and `exists` on it is a
`Cond<O>`, so using it in a query over another model is the p3 scope error.
Relation shorthands cover the common case (§5.4).

### 4.10 Batches and streams

```rust
impl<M: Keyed, S, L> Query<M, S, L> {
    pub async fn find_each<Fut, E: Executor>(self, db: &E, each: impl FnMut(L::Output) -> Fut) -> Result<u64>;               // rows handed over
    pub async fn find_in_batches<Fut, E: Executor>(self, db: &E, each: impl FnMut(Vec<L::Output>) -> Fut) -> Result<u64>;    // batches
    pub fn in_batches(self) -> InBatches<M, S, L>;                    // each batch as a relation
    pub const fn batch_size(self, n: u64) -> Self;                    // 1000 when not set
}
impl<M: Model> Query<M, M, ()> { pub async fn stream<E: Executor>(self, db: &E) -> Result<RowStream<M>>; }
impl<M: Model> RowStream<M> {
    pub async fn next(&mut self) -> Result<Option<M>>;
    pub async fn each<Fut>(self, each: impl FnMut(M) -> Fut) -> Result<u64>;
}
```

A batch walk goes by primary-key keyset (`key > last ORDER BY key
LIMIT size`), one statement per batch, so other statements — including writes to the
same table — may run on the same executor between batches. It ignores the query's
own order (Rails `find_each` does the same) and requires `M: Keyed`. A `limit` caps
the total rows walked and an `offset` skips rows of the key order before the first
batch, as Rails `in_batches` honours limits. The relations a query loads are loaded for each batch.

`stream(db)` is one statement read row by row from a cursor, in the query's own order. On a pool it holds a
connection until it is drained or dropped, so on a pool of size 1 another statement
ends in `Error::PoolTimeout`; on a transaction, which has one connection, its rows are read before the first
is handed over. `on_statement` hears of it when it ends, with the rows handed over.

`in_batches()` (`batch_size(n)` sets the size, 1000 by default) is the walk that hands each batch over as a *relation*: a [`Batch`]
whose `relation()` is `key IN (..)` or the range `key > previous AND key <= last`, so
`batch.delete_all()` or `batch.relation().change()..update_all()` is one statement per
batch. Builder: `start`, `finish`, `order(BatchOrder::Desc)`, `load(bool)`, `use_ranges(bool)`,
`error_on_ignore(bool)`; terminals: `each`, `all`, `first`, `first_n(n, db)`, `each_record`,
`update_all(db, |c| c.set(Post::title, "x"))`, `delete_all`, `destroy_all`, `touch_all(time, db)`. An
unconstrained query batches by range (`SELECT key .. LIMIT 1 OFFSET of-1` finds each end), a
constrained one by `IN`, as Rails does. Rows already in memory (a Rails `loaded?` relation) are
sliced with `loaded_batches(rows, of, start, finish, order)`, no statement. The cursor is the
model's key, one column or a composite key: `orders([Asc, Desc])` gives each key column
its own direction (`order(o)` is one for all; any other count is `Error::Configuration`), and
`start` / `finish` / the next-batch bound are Rails' chain `a > ? OR a = ? AND b < ?`, strict on all
but the last column and each in its column's direction. A walk over a query that has an order logs a
`tracing` warning (target `loco_orm::batches`), or fails with `error_on_ignore(true)`;
`loaded_batches_by(rows, of, start, finish, &[Asc, Desc])` slices loaded rows by a direction per
column. An invalid direction cannot be written (`BatchOrder` is an enum). `cursor(Post::title)` / `cursor((Post::author_id, Post::id))` walks by one to four typed unique columns
instead of the key; `start` / `finish` then take the column's value or the tuple of values (the
arity is the type, so Rails' ":finish must contain one value per cursor column" cannot be written).
The columns must include the primary key or cover a full unique index read from the schema
(partial and expression indexes do not count), else `Error::Configuration` with Rails' message.
`Db::set_error_on_ignored_order(true)` is `ActiveRecord.error_on_ignored_order`: an ordered
query then fails instead of warning, and a walk's own `error_on_ignore(..)` wins. `Loaded::in_batches(of)` slices loaded rows with no executor.

`load_async().on(db)` is Rails' `load_async`: it returns a `Loading` that is read with
`get().await` / `wait().await`, with `is_scheduled()` (`scheduled?`), `loaded()`,
`is_async()`, `reset()`; `count_async` and `exists_async` are `async_count` / `async_exists?`; the aggregate forms return `Result<Loading>` and fail with `Error::AsynchronousQueryInsideTransaction` in a joinable transaction on a concurrent pool, `load_async` runs in the foreground there.
On a pool that can run statements concurrently the query is spawned at once; on a transaction,
a savepoint, a connection, or a pool of one it runs when first read; `load_now().on(db)` loads at
the call (Rails' null executor).

### 4.11 CTEs and derived tables

A `#[model]` whose table does not exist is a CTE shape.
`Query::<M>::cte(select)` takes a `Select<S, M::Row>` (the model's field types in
order; `Option<T>` for a nullable field, the bare type for a one-field model) and
returns an ordinary `Query<M>` rendered as `WITH "m" ("cols") AS (…) SELECT … FROM "m"`;
`recursive_cte(base, |this| step)` is `WITH RECURSIVE … base UNION ALL step`, where
`this` is the CTE itself, a query to join in the step. `q.with_cte(&cte)` attaches another
query's CTEs so `q` can `join_on` the CTE model. A select of the wrong shape is a
compile error (mismatched types).

The column list is written only when it renames something. A select whose
entries are plain columns or `as_` aliases already called by the model's field
names renders `WITH "m" AS (…)`; any other entry (an aggregate, a bind, a column of
another name) keeps `WITH "m" ("cols") AS (…)`. `recursive_cte_distinct(base, step)`
is the `UNION` form (`WITH RECURSIVE … base UNION step`): a row already in the table
is not added again, so walking a graph that has cycles ends. Inside a subquery the
common table is read by name, `M::query()`, and its definition is attached to the
statement with `with_cte`. `cte_materialized` and `cte_not_materialized` write that hint.
`#[derive(Row)]` and `#[projection(M)]` with `select_as` name the rows of a statement (models guide §354):
`derive(Row)` reads a raw row by column name (`#[row(rename = "..")]`, `Option<T>` for NULL), and
`select_as` reads the columns or `#[select(expr)]` expressions a `#[projection]` struct declares, from
a `Query` or a grouped query of the model. Not built: a projection over a joined model's columns,
`#[derive(Row)]` on a tuple struct.

`#[cte]` declares the shape and its two constructors at once: a model-shaped type backed by a query
instead of a table (querying guide §426):

```rust
#[cte]
pub struct Ranked { pub post_id: Id<Post>, pub author_id: Id<User>, pub rank: i64 }

let ranked = Ranked::from(
    Post::query().select((
        Post::id, Post::author_id,
        row_number().over(Window::new().partition_by(Post::author_id).order(Post::views.desc())),
    )));
let top: Vec<Ranked> = ranked.filter(Ranked::rank.le(2)).all().on(&db).await?;
```

`#[cte]` generates column constants and `fn from(Select<S, Tuple>) -> Query<Self>`
where `Tuple` must equal the struct's field types in order; the common table is called `ranked`,
or what `#[cte(name = "..")]` says. The result is an ordinary
`Query` (it can be joined with `join_on`, filtered, grouped). Recursive form:

```rust
pub fn recursive<S, S2, F>(base: Select<S, Tuple>, step: F) -> Query<Self>
    where F: FnOnce(Query<Self>) -> Select<S2, Tuple>;        // UNION ALL; `WITH RECURSIVE`
```

Self-referential relations get the two common recursive queries directly (§5.6).

`Query::select_partial(cols)` (a column of the query's own model, an expression with `read_as(column)`, or a tuple of up to 8 of them)
returns `Select<S, Partial<M>>`: a row that knows which columns it carries (`attribute_names`, `has`, `len`) and reads one
at its own type with `get(C)`; a column the select did not name is `Error::MissingAttribute { model, column }` (Rails
`MissingAttributeError`). `Query::from_cte(&cte)` attaches a common table and reads it as the model's own table
(`FROM "cte" AS "model_table"`; Rails `with(..).from("cte AS table")`); `merge` takes it, and two CTEs of one name
with different definitions are both sent (the database decides). `Query::<M>::derived(select)` reads a select as a
derived table `FROM (..) AS "m_table"` for a shape model with columns of its own. `Query::join_derived::<N, _, _, _>(select, cond)` / `left_join_derived` join a select as a derived table
`JOIN (..) AS "n_table" ON ..` under the shape model `N` (the select's row is `N::Row`; the condition reads `N`'s columns; left join makes them `Option`). `Loaded::pluck(cols)` / `pick(cols)` (a column or a tuple),
`ids()` and `sole()` read a loaded relation's rows, no statement.

### 4.12 Raw SQL

```rust
pub mod raw {
    // The two verbs are named for what comes back: rows, or a row count. There is no `raw::sql`.
    pub fn query<T: FromRow>(sql: &str) -> RawQuery<T>;      // T: a model, a #[derive(Row)] struct, a tuple, or `WithValues<M, (..)>`
    pub fn execute(sql: &str) -> RawExecute;
    impl<T> RawQuery<T> {
        pub fn bind<V: IntoBind>(self, v: V) -> Self;
        pub fn bind_null<V: SqlType>(self) -> Self;
        pub const fn portable(self) -> Self;                 // write `?` as `$1`, `$2`, .. on PostgreSQL
        pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<T>>;
        pub async fn first<E: Executor>(self, db: &E) -> Result<Option<T>>;
        pub async fn one<E: Executor>(self, db: &E) -> Result<T>;              // `sole` is the same
    }
    impl RawExecute {
        // `bind`, `bind_null` and `portable` as above
        pub async fn run<E: Primary>(self, db: &E) -> Result<u64>;         // rows affected; not on a `Replica`
    }
    // A condition for the typed builder: `Post::filter(raw::condition("views > ?").bind(10_i64))`
    pub fn condition(text: &str) -> RawCond;                 // also `bind_list`, `bind_named("name", v)`, ..
    impl RawCond {
        pub fn cond<S>(self) -> Cond<S>;                     // to combine with & and |
        pub fn expr<T: SqlType>(self) -> Expr<(), T, Nullable>;
    }
}
```

A raw statement is sent as written, so its placeholders are the database's own (`?` on SQLite, `$1` on
PostgreSQL) unless it says `portable()`; a `raw::condition` always writes `?`. Inside the typed builder
the escape hatches are `raw::condition(sql)` and `sql::raw_expr::<T>(sql)`, beside the few methods that
take SQL text (`joins_sql`, `from_raw`, ..; querying guide §582). `raw::select_all`, `raw::exec_query` and
`raw::insert` answer Rails' result object (§4.12.1).
Raw SQL returns the same `Error` variants as typed queries and
runs on the same executors.

---

## 5. Relations and loaded state

### 5.1 Declaring relations

Relations are struct attributes placed after `#[model]`. Each creates a relation
marker and constant (`Post::comments`) — never a field.

| Attribute | Key used | Cardinality |
|---|---|---|
| `#[belongs_to(author: User)]` | `self.author_id` → `User` key; optional when the field is `Option<..>` | one / optional one |
| `#[has_one(profile: Profile)]` | `Profile::user_id` | optional one |
| `#[has_many(comments: Comment)]` | `Comment::post_id` | many |
| `#[has_many(tags: Tag, through = taggings)]` | via relation `taggings` on self, then the join model's `tag` relation | many |
| `#[has_one(account_history: AccountHistory, through = account)]` | via a `has_one`/`belongs_to` | optional one |
| `#[has_many(courses: Course, join_table = "courses_students")]` as `#[has_and_belongs_to_many(..)]` | the join table, named by a string; columns `<this model>_id` and `<target>_id` | many |
| `#[has_many(live: Post, scope = Post::only_live)]` | a typed scope on the rows the relation reaches; `limit`, `offset` and joins read one owner | as the relation |
| `#[has_many(mine: Post, scope_with = |q, owner| ..)]` | a scope that reads the owner record; `related` and `includes` read it | as the relation |
| `#[has_many(no_joins_comments: Comment, through = posts, source = comments, disable_joins)]` | `through` read one statement per link, no `JOIN`; the links before the last are read when a terminal method runs, the last is the query's own `WHERE key IN (ids)`; an ordered link before an unordered last one orders and limits in memory (Rails `disable_joins: true`); `includes(..)` reads one statement per link for every owner; a flag on a plain relation is a compile error | as the relation |
| `#[has_many(comments: Comment, as = commentable)]` | the target's `#[polymorphic]` field (§5.5) | many |
| `#[has_one(image: Picture, as = imageable)]` | same | optional one |

A `through` or `source` may itself be a `through` relation, to any depth; the chain
loads in one statement. The cardinality is many if any link is many, and `has_one`
over such a chain is a compile error. Rows reached twice are returned twice (Rails)
unless the relation's scope or the query calls `.distinct()`.

Options, all checked at compile time because they expand to references to the other
model's constants: `foreign_key = field` (on `belongs_to`: a field of self; on
`has_*`: a field of the target), `primary_key = field` (when the key referenced is
not the primary key), `source = relation` and `source_type = Model` (for `through`, on
`has_one` as on `has_many`; guide section 41),
`counter_cache = field` (on `belongs_to`; on `has_many` it names the owner's column), `touch`,
`dependent = delete | delete_all | nullify | restrict | restrict_with_error | restrict_with_exception | destroy_async` (on `has_*`, §6.6; `restrict_with_error` answers `Err(Error::Validation)` carrying Rails' base message; a `belongs_to` takes `delete`, `delete_all` and `destroy_async`). There is no `order` or `distinct` option: they go in the scope.
`scope = <fn(Query<Target>) -> Query<Target>>` is a closure or a named function.
It applies to the rows the link reaches in every consumer: `joins` (in the `ON`, where order is
ignored, as Rails), `includes`, `related`, `exists`/`any`/`missing` and `dependent`. A scope with a `limit` or an `offset` shapes one owner's
rows, so it applies to `record.related(..)` only, and `joins`, `includes` and `exists` over such a relation are
`order_by = expr`, `distinct`, `counter_cache = field` (on `belongs_to`), `touch`,
`dependent = delete | delete_all | nullify | restrict | restrict_with_error` (on `has_*`, §6.6; `restrict_with_error` answers `Err(Error::Validation)` carrying Rails' base message).
`scope = <fn(Query<Target>) -> Query<Target>>` is a closure or a named function:
`filter`, `order_by` and `distinct` are kept; `limit`, `offset`, joins and the like are `Unsupported`.
It applies to the rows the link reaches in every consumer: `join` (in the `ON`, where order is
ignored, as Rails), `with`, `related`, `exists`/`any`/`missing` and `dependent`. A scope may also `limit`, `offset` and `join` / `left_join`: those read one owner's
rows, so they apply to `record.related(..)`, its writers and `dependent`, and `join`, `with` and `exists` over such a relation are
`Unsupported`. `scope_with = |q, owner| ..` (Rails `->(owner) { .. }`) also receives the owner
record: `record.related(..)` applies it, and `includes` reads one statement per distinct owner scope; `eager_load` and `joins` refuse it, as Rails does. Scope functions may return a query over a wider
scope (a join), which `related` hands back as the target's rows; a write along such a relation is `Unsupported`. On a `through`
record and is read through `record.related(..)`; scope functions may return a query over a wider
scope (a join), which `related` hands back as the target's rows. On a `through`
chain the scope of each named relation applies to its own link. `has_and_belongs_to_many` takes `join_table = "<table>"` (the one string
name, there is no join model), optional `foreign_key = ".."` / `association_foreign_key = ".."`;
`record.assoc(Rel).push(&target, db)` inserts a join row, `.delete(&target, db)` deletes it (§5.2.4),
and deleting the record deletes its join rows (Rails), never the other side.
`dependent` on a `through` relation acts on the join rows that reach a target through the
relation's `source`: `delete_all` one `DELETE`, `delete` each join row's own delete, `nullify` clears the
source key on the join row, `restrict` refuses while there are any. The `through` must be one plain
link; a nested `through` with `dependent` is `Unsupported`. `through` takes no `foreign_key` or `as`
(put those on the relation it names),
and `source` defaults to the singular of the relation's name for `has_many` (`tags` reads
`tag` on the join model), the relation's own name for `has_one`; write `source = tags` when
the join model's relation is plural. `inverse_of = relation` names the target's relation that points back: rows loaded
through the relation carry a copy of the row they were loaded through in that relation's slot,
so `comment.post()` after `Post::query().includes(Post::comments)` reads from memory, with no
statement and no lazy load. The slot is filled when the inverse reaches one row (a `belongs_to`
or `has_one`); a `has_many` inverse is declarative only (Rails' `has_many_inversing` is off
by default). On a `through` it is declarative too. An `as =` relation needs none: its rows carry the owner as their `#[polymorphic]` reference; a `#[polymorphic]` declares none. The other model's relation is named
explicitly, since a macro cannot see another model's declarations. Without it the inverse Rails finds
(the target's relation named after the source, over the same foreign key; `inverse_of = false` turns it off)
is looked up at run time: it is reported and counts for nested children, and fills no slot. `has_inverse(Post::comments)` and `inverse_of(Post::comments)` introspect it.
A polymorphic reference is `#[polymorphic]`, not a `polymorphic` option; a polymorphic `as`
relation filters the type column in `joins`, `includes`, `related`, `any`/`exists`/`missing`
and in `dependent`. A relation over a composite key
names tuples: `foreign_key = (shop_id, order_id)` on a `belongs_to` names the owner's fields and
maps them onto the target's key in key order; on a `has_many` / `has_one` it names the target's columns and maps them
onto the owner's key (`primary_key = (a, b)` names other owner fields). The arity is checked against the key's width at
compile time and the component types by the key type (a mismatch is a compile error). `joins`, `left_joins`, `includes`,
`eager_load`, `exists` / `missing` / `any`, `is`, `related` and the writers (`set`, `create`, `clear`, `push`, `delete`,
`dependent`, `touch`, `counter_cache`) address every column of the link: `a = ? AND b = ?` for one key,
`(a = ? AND b = ?) OR (..)` for a preload. A `belongs_to` `clear` leaves a column the owner's own key shares with the
link (Rails `replace_keys`). A writer on a `through` over a composite link and a composite `belongs_to` with
`primary_key` are `Error::Unsupported` / a compile error, not a wrong statement.

A relation needs no database foreign key; a "manual" relation between legacy tables
is the same attribute with `foreign_key`/`primary_key` spelled out.

`#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]` is provided: the
join table has no model and `post.assoc(Post::tags)` is the writer. A join table that grows
a column becomes a model and the two sides `has_many … through`; both spellings write through
the same proxy.

```rust
pub trait Relation: Copy + Send + Sync + 'static {
    type Source: Model;
    type Target: Model;
    type Card: Cardinality;             // One | OptionalOne | Many
    type Key;                           // the type of the link's column
    const NAME: &'static str;
}
```

### 5.2 Using a relation from one record

`post.related(Post::comments)` is a `Query<Comment>` already filtered to that post
(`Record::related`, §2.7); every query method applies. There is no `post.comments`
field, no lazy load, no `Deref`: reading related rows always shows an `.await`.

Creating a child is an ordinary create with the key set:
`Comment::new().set(Comment::post_id, post.id).set(Comment::body, "…").create()`. Rails' `post.comments.create`
is `post.assoc(Post::comments).create(new)` (§5.2.1) or `post.related(Post::comments).create(new)`; neither changes `post`.

Linking and unlinking rows of a `has_many … through` or `has_and_belongs_to_many` is the
writer proxy of §5.2.1 (`post.assoc(Post::tags).push(&tag, db)`); there is no separate
`attach` / `detach` trait.

### 5.2.1 Association writers

`record.assoc(Rel)` (`Record::assoc`) is the writer proxy, chosen by the kind of `Rel`:
`HasManyOf` (`build`, `create`, `create_all`, `push`, `delete`, `delete_many`, `destroy`, `clear`, `delete_all`, `replace`,
`set_ids`), `HasOneOf` (`build`, `create`, `set`, `clear`), `BelongsToOf` (`build`, `set`, `create`, `clear`),
`ThroughManyOf` and `ThroughOneOf` (over the join model, keyed or keyless). The owner's key
is injected into a `PartialRow`; `delete` follows `dependent`, `clear` does so for every child; `destroy` runs the child's own
delete whatever `dependent` says (`ThroughManyOf::destroy` destroys join rows). Each call is one transaction. `HasManyOf::replace` answers the
collection as it now is; `set_ids`, and `replace` on a `through` or habtm, answer how many links they added; `first_or_create` / `find_or_create_by` answer `(row, created)`.
is injected into a `PartialRow`; `delete` follows `dependent`, `clear` is `delete_all`; a child
is destroyed with `child.destroy(db)` (no `destroy` on `HasManyOf`; `ThroughManyOf::destroy`
destroys join rows whatever `dependent` says). Each call is one transaction. `db` is the last
argument of every writer; `replace` and `set_ids` answer how many links they added
(read the collection with `related` afterwards); `first_or_create` / `find_or_create_by` answer
`(row, created)`.

A writer that takes rows out (`clear`, `delete_all`, `delete`, `replace`, `set_ids`, and `dependent`
when the owner is destroyed) reaches the rows `related` reads and no others: the relation's own scope,
the target's default scope, a `limit`, an owner argument and a join all count. A `has_one` lets go of
the one record it holds, also when more rows have the owner's key. For a `has_many … through` or a
habtm the members' join rows go: one whose target the relation does not read stays, and `replace`
links such a target again. This is one statement with an `EXISTS` over the target; a scope with a
`limit`, a grouping or an owner argument reads the members' keys first, as Rails always does.


`reload(db)` on `HasOneOf`, `BelongsToOf` and `ThroughOneOf` reads the current target
again (`Option<Target>`); `BelongsToOf::build` is a create shape for the target (nothing is
written). `HabtmOf::replace(&targets, db)` and `set_ids` make exactly those targets linked
through a `has_and_belongs_to_many`.

### 5.2.2 Autosave graphs

`Graph::create(shape)` / `Graph::update(changes)` / `Graph::of(&record)` plus `.has_many(rel, x)`, `.has_one(rel, x)`, `.belongs_to(rel, x)` (`x`: a create shape, a nested `Graph`, or `Destroy(record)`) and `.save(db)`: one transaction, `belongs_to` targets, the record, then children with its key. `#[has_many(.., autosave | autosave = false | validate = false)]` select what is saved and validated; failures are filed under `rel.col` (`on_assoc`) or `rel` (`on_relation`). Nothing is loaded implicitly.

`Graph::mark_for_destruction()` marks a never-saved record's graph for destruction when attached to another graph (Rails `mark_for_destruction`); `validate_presence_of` / `validate_absence_of` ignore marked targets.

`Graph::belongs_to_both(R1, R2, x)` attaches one new parent to two `belongs_to` of the same model (saved once, its key in both foreign keys); `Graph::belongs_to_morph(field, x)` attaches the parent of a `#[polymorphic]` field (saved first, kind and key written).

- `Model::__counted_parents()` (the `belongs_to` and `morph_to` counters the child maintains) lets a `has_many` `counter_cache` move the owner's counter on `create`, `push`, `delete`, `destroy`, `clear` and `delete_all`, unless the child already moves that column. `Deferred` carries `(model type, key)` and the op; at commit one entry per record survives (the last write's callbacks, a create stays a create, a delete wins), as Rails keys class and id.
A relation that reaches one record holds the last one attached to a graph. `through_parent` and `through_one` write one join record per join relation: the owner's stored one, one attached before, or a new one (D4810). A `size(..)` rule counts the records of every kind of attachment.

- `Model::__counted_parents()` (the `belongs_to` and `morph_to` counters the child maintains) lets a `has_many` `counter_cache` move the owner's counter on `create`, `delete`, `destroy`, `clear` and `delete_all` (`push` not wired), unless the child already moves that column. `Deferred` carries `(model type, key)` and the op; at commit one entry per record survives (the last write's callbacks, a create stays a create, a delete wins), as Rails keys class and id (§12.16).

### 5.2.4 Nested attributes

`#[has_many(.., nested(allow_destroy, limit = n, reject_if = path | reject_all_blank | reject_empty, update_only, index_errors))]` (also `has_one`, `belongs_to`; a bare `nested` is the defaults) turns `autosave` on and makes the relation take `<Target>Params`, the serde shape `#[model(.., params)]` generates (`id`, `_destroy`, one optional field per column; unknown keys are an error). `Graph::..nested(Rel, params)` takes one record, a list, or `NestedMany<P>` (a list, Rails' position hash in the order written, or one record) and applies Rails' rules at `save`, in the graph's transaction; `Error::NestedNotFound` and `Error::TooManyRecords` are the typed failures. Failures are filed on the owner as `rel.col` (`rel[i].col` with `index_errors`).

`Graph::habtm(rel, x)` attaches a record to a `has_and_belongs_to_many` (saved as the relation's `autosave` says, then linked once; `Destroy` unlinks and keeps the row). A new owner also saves the stored records attached to it; a relation without `autosave` leaves an invalid new `belongs_to` parent, or an invalid child of a `validate = false` collection, unsaved.

`Graph::through(rel, x)` / `through_with(rel, x, join)` attach a record to a `has_many … through` over one plain link: the target is saved as `has_many` saves it, then one join row with both keys is written in the same save (once per pair); the join record's rules are checked first and a failure is the join relation's `is invalid`; `Destroy` removes the join rows. `Graph::save_saved` is `save` that also answers what the write changed. `Chain::autosave(Rel)` marks where a `has_one` / `has_many` / habtm / through autosave runs among `after_create` / `after_update` (a relation without a marker runs after the chain); `#[has_many(.., before_add = f, after_add = f, before_remove = f, after_remove = f)]` (also habtm) take `fn(Owner<Source>, Member<Target>) -> Result<()>` (`Owner::New` / `Member::New` for a record with no row), run on every `has_many` / through / habtm writer (`create`, `push`, `delete`, `destroy*`, `clear`, `replace`, `set_ids`) and on `Graph` attachments (both add callbacks at the attach under a new owner), and a `before_*` `Err` aborts; an `after_add` runs in the write's transaction. `before_add_in`, `after_add_in`, `before_remove_in`, `after_remove_in` take an `async fn(Owner, Member, &E) -> Result<()>` with `E: Primary`, run right after them, always at the write and in its transaction. `Graph::attached(rel)` counts what a graph holds under a relation, `Graph::detach(rel, shape)` takes back an unsaved attached create shape; `Member::New(values)` carries the columns of a record with no row (`values.get(Column)`). `Graph::targets(rel)` also lists the entries of a `nested` relation (`Attached::new_record`, `key_text` = the key an entry names, `get`, `marked_for_destruction`); `before_add` / `after_add` of a nested relation run for each new entry inside the save, just before its insert (Rails runs them at assignment; a graph runs nothing until `save`), an `Err` aborts the save, and an update or destroy entry fires neither.

`assoc(rel).set_over(held, target, db)` is `set` for a `has_one` owner that already holds its target (Rails `firm.account = account` over a loaded `firm.account`): `held` is the held record (`None`: loaded, and there is none). The same row sends nothing; another row replaces `held` as `dependent` says and is then saved, with no read of the current target. `assoc(rel).clear_over(held, db)` is `= nil` over a held target (`None`: sends nothing, `false`; `Some`: the `dependent` runs on that record, no read of it). `Callbacks::before_destroy_in(&self, db)` is `before_destroy` with the delete's executor, so the hook can read associations; `Err` stops the delete.

### 5.2.3 Collection operations

The `has_many`, `has_many … through` and habtm proxies (`HasManyOf`, `ThroughManyOf`, `HabtmOf`)
read what needs the owner's key: `load`, `collection`, `contains`, `ids`, `size`, `is_empty`, `any`, `has_none` and `query`. The
other reads are `record.related(Rel).<verb>` (`count`, `exists`, `first`, `last`, `first_n`,
`last_n`, `find_each`, `find_in_batches`). They write `first_or_create(new, db)`,
`find_or_create_by(cond, new, db)` and (`has_many`, through) `delete_all(Dependent, db)`.
`Collection<R>` is the explicit loaded collection (`load`, `reload`, `reset`, `size`, `append`,
`remove`); no proxy holds or fills one. `Query::find_each` / `find_in_batches` walk the key
in batches. `Dependent` is in the prelude.

### 5.2.4 Nested habtm, `set_ids` in the update, polymorphic columns, aggregates

- `nested(..)` on a `has_and_belongs_to_many`: a new entry inserts the target and its join row, an `id` updates that target among the owner's linked ones (`Error::NestedNotFound` otherwise), `_destroy` (`allow_destroy`) deletes the join row only; `limit`, `reject_if`, `index_errors` as for a `has_many`, `update_only` is refused. `Graph::update(..).set_ids(Rel, ids)` replaces a `has_many`, `through` or habtm inside the graph's transaction (`CollectionIds`). `#[polymorphic(.., foreign_type = col, foreign_key = col)]` names the reference's two columns, `has_many(.., as = f, foreign_type = col, foreign_key = col)` repeats them and is checked at compile time; `foreign_type_of(f)` / `foreign_key_of(f)` read them. `Composed::aggregate() -> AggregateInfo` and `aggregate_of::<M, V>()` reflect a `composed_of`. `counter_cache(column = c, active = false)` (`RelationInfo::counter_cache_active`; `size` counts rows). `Error::UnknownPrimaryKey { model, table }` is returned by `RelationInfo::try_association_primary_key` / `try_active_record_primary_key` (guide §122).

### 5.2.4 Collection writes and `has_and_belongs_to_many`

`record.assoc(Rel)` on a `has_and_belongs_to_many` answers `HabtmOf` (reads as the other proxies):
`push`, `push_all` (`<<`, `concat`), `create` (the target, then its join row; the relation's
equality scope fills columns the shape leaves out), `delete`, `delete_all_of`,
`clear` (join rows only, never the targets), `replace`, `set_ids`
(`NotFound` when an id is missing), `first_or_create`, `find_or_create_by`. `HabtmOf` is the only habtm writer
(no `Record::attach` / `detach` / `reattach`); every writer needs a primary executor
(`Suits<Target::Write>`). `replace` reads only the linked keys (the join table alone), links a target listed twice
once (a through proxy links it twice, as Rails does) and adds only the missing links. The through proxy gains `push_with` / `create_with`
(attributes of the join row, `people.where(readers: { skimmer: true }).create`); a through link's scope equalities (`favorite_memberships: -> { where(favorite:
true) }`) are written on every join row it creates. `has_many` `clear` / `delete_all` move the
owner's counter cache (`COUNTS` children go one row at a time).

**Reflection and extensions (guide §118).** Rails' `reflect_on_association` is typed relation
metadata: `RelationInfo::describe(Model::rel)` answers `kind` (`macro`), `target` / `target_table`
(`klass` / `table_name`), `collection`, `through`, `nested`, `foreign_key`, `association_primary_key`,
`active_record_primary_key`, `type_column`, `join_table` and `chain`; `chain_of(rel)` lists the links
of a `through`, and `habtm_join_table(a, b)` is the join table Rails would derive from two table names.
A `RelationInfo` is a value (no run-time registry); a relation is a marker, so a name or class passed
as a string is not a question it can be asked. An association extension (`extend:`, `extending`, a
block) is a trait implemented for the proxy of one relation (`impl Ext for HabtmOf<'_, post::tags>`),
reading the collection through `query()` on `HasManyOf`, `HabtmOf` and `ThroughManyOf`.

`Model::counters(keys)` (guide §71) is Rails' `update_counters` / `increment_counter` / `decrement_counter` / `reset_counters`: `.add(col, n)`, `.reset(relation | (a, b))` (a `has_many(.., counter_cache = col)` names the count column), `.touch()` / `.touch_columns(cols)` / `.touch_at(t)`, `.update(db)`; one `UPDATE col = COALESCE(col, 0) + n` per call, no `updated_at` unless touched.

### 5.3 Preloading and typed loaded state

`With<M, (a, b)>` names the loaded row type (also `post::With<(post::author, ..)>`); a relation
loaded with relations of its own is `Nested<post::comments, (comment::author,)>` inside the tuple.

`includes(relation)` loads a relation for every row of the result with **one extra
statement per relation** (never a join, never a statement per row), on the same
executor, after the main statement. The result type records what was loaded:

```rust
let posts = Post::query()
    .includes(Post::author)
    .includes(Post::comments.includes(Comment::author))
    .all().on(&db).await?;                  // Vec<post::With<(post::author, Nested<post::comments, (comment::author,)>)>>

for post in &posts {
    let title: &str = &post.title;          // Deref<Target = Post>
    let author: &User = post.author();      // exists because Post::author was loaded
    for c in post.comments() {              // &[comment::With<(comment::author,)>]
        let who: &User = c.author();
    }
}
```

Contract of `LoadedPost<L>` (generated; the same for every model):

- `Deref<Target = Post>`, `into_model(self) -> Post`, `Clone`, `Debug`.
- One inherent accessor per relation, named after it, bounded by
  `L: Has<post::comments, I>`. Calling the accessor of a relation that was not loaded
  is a compile error whose first line names the relation (§15, probe p5).
- Return type by cardinality: `&T` (one), `Option<&T>` (optional one), `&[T]` (many),
  where `T` is the target model, or its loaded wrapper when the preload was nested.
- `with_count(Post::comments)` adds `comments_count() -> i64`; `into_parts` carries it as an `i64`. `with_count(Post::comments.filter(..))` counts a subset and `includes(Post::comments.with_count(Comment::replies))` loads the count for the preloaded rows; `with_count_as::<Alias, _, _>(rel.filter(..))` counts the same relation a second time under its own accessor `count_as::<Alias, _, _>()`.
- `into_parts(self) -> (Post, L::Values)` gives ownership of everything loaded.
- `Serialize` when the model and the loaded targets are, as the model's fields plus
  one key per loaded relation.

A relation in `includes` can be refined; the refinements apply to the loading statement:

```rust
pub trait RelationOps: Relation {
    fn includes<P: Preload<Self::Target>>(self, nested: P) -> Include<Self, (P::Spec, ())>;
    fn filter<C, I>(self, cond: C) -> Include<Self, ()> where C: IntoCond<Self::Target, I>;
    fn order<O, I>(self, order: O) -> Include<Self, ()> where O: IntoOrder<Self::Target, I>;
    fn limit_per_parent(self, n: u64) -> Include<Self, ()>;  // ROW_NUMBER() OVER (PARTITION BY fk ORDER BY …) <= n
    fn with_deleted(self) -> Include<Self, ()> where Self::Target: SoftDelete;     // also `only_deleted`, `unscoped`
    fn with_count<A, I>(self, rel: A) -> Include<Self, (WithCount<A::Rel>, ())>;  // nested count
    // conditions on the source (§5.4)
    fn any<C, I>(self, cond: C) -> Cond<Self::Source> where C: IntoCond<Self::Target, I>;
    fn exists(self) -> Cond<Self::Source>;
    fn missing(self) -> Cond<Self::Source>;
    fn is(self, target: &Self::Target) -> Result<Cond<Self::Source>>;             // the link points at this record
    fn in_query<S, L>(self, targets: Query<Self::Target, S, L>) -> Result<Cond<Self::Source>>; // the link points at one of these
    // counts for rows you already hold
    fn count_for<E: Executor>(self, sources: &[Self::Source], db: &E)
        -> impl Future<Output = Result<Vec<i64>>> + Send;  // aligned to `sources`; `Model::count_for(rel, &rows)` too; `count_for_keyed` answers `HashMap<Key, i64>`
}
// loading for rows you already hold (§6.3, "Preload rows in hand")
impl<M: Model, S, L> Query<M, S, L> {
    pub async fn preload_onto<E: Executor>(self, rows: Vec<M>, db: &E) -> Result<Vec<L::Output>>;
}
```

Nesting depth is not limited by the design. A relation may be
loaded once per level. The loaded row has one public name, for use in a function
signature: `post::With<(post::author, post::comments)>` (generated; the relations in
the order of the `includes` calls). An entry may be a `Nested<R, (..)>` for a nested or
refined load; `Include` is the preload spec, the value `Post::comments.includes(..)`
builds, and is never a row. There is no `loaded!` macro; `Loaded<T>` is a query's rows kept in memory (§4.2).

Rails: `includes` may pick a join or separate queries, and an association that was
not included loads lazily (N+1). Loco: separate statements unless the query `references` the
included table (then a join, as Rails) or says `eager_load`, and "not loaded"
is a type, so N+1 cannot be written by accident.

### 5.4 Conditions through a relation

`Post::filter(Post::comments.any(Comment::approved.eq(true)))` renders a correlated
`EXISTS`. `.exists()` and `.missing()` in a `filter` are the joins Rails writes (`where.associated`, an `INNER JOIN` with one row per
related row; `where.missing`, a `LEFT OUTER JOIN` and `IS NULL`); under `|` or `!` they are `EXISTS` and `NOT EXISTS`. To filter **and** read the related table, join it (§4.4).

`Author::posts.related_count()` / `.related_count_where(cond)` is the correlated `(SELECT COUNT(*) FROM <related> WHERE <link to the row>)` as an `i64` expression of the source row (Rails `reset_counters`' recount, read instead of written): `Author::posts_count.ne(Author::posts.related_count())` finds drifted counters. Through relations count the far table.

`Query::limit_per(partition, order, n)` keeps the first `n` rows of each `partition` value in `order`: `ROW_NUMBER() OVER (PARTITION BY ..)` in a derived table named for the model (columns unchanged), `"__rn" <= n` outside, result ordered by partition then `order`. Rails' `limit_per_parent` on a preload is `Rel::limit_per_parent(n)` inside `includes(..)` (guide §352). Composes with `includes(..)`.

### 5.5 Polymorphic relations

The reference is one field whose type is a closed enum generated from the attribute:

```rust
#[model]
pub struct Comment {
    pub id: Id<Comment>,
    #[polymorphic(Post, Page)]                  // columns commentable_type, commentable_id
    pub commentable: Commentable,            // generated: enum Commentable { Post(Id<Post>), Page(Id<Page>) }
    pub body: String,
}
```

Generated: `enum Commentable` (the key; `From<Id<Post>>`, `From<Id<Page>>`), `enum
CommentableRecord { Post(Post), Page(Page) }` (the loaded form), the column constant
`Comment::commentable` and the relation of the same name. `Option<Commentable>`
makes both columns nullable together. The stored type string is the variant name;
`#[polymorphic(Post = "post", Page = "page")]` overrides it; a stored string outside the
set is `Error::Decode`.

- Filter: `Comment::commentable.eq(Commentable::Post(id))`,
  `Comment::commentable.is_a::<Post>()`.
- Load: `.includes(Comment::commentable)` runs one statement per variant present;
  `comment.commentable()` returns `&CommentableRecord`. A reference whose target row
  is gone is `Error::NotFound` unless the preload is written
  `Comment::commentable.optional()`, whose accessor returns `Option<&CommentableRecord>`.
- Optional reference (guide §109): `#[polymorphic(Post, Page)] pub commentable: Option<Commentable>` makes both columns nullable together. A row with both NULL reads `None`; a kind without a key or a key without a kind is `Error::Decode`. `new()` and `change()` take the key enum, a model key, `Some(..)` or `None` (`.set(Comment::commentable, None)` clears both columns); `Comment::commentable.none()` / `.some()` are `id IS NULL` / `id IS NOT NULL` (Rails `where(commentable: nil)` tests the key column only) and `any_of([None, Some(..)])` ORs the kinds with `id IS NULL` (Rails `where(commentable: [nil, a])`). `.includes(Comment::commentable)` loads `Option<CommentableRecord>`: NULL, and a target row that is gone, are `None` (the `.optional()` of a required field is not needed). A touch or counter cache skips a `None` side. A polymorphic `has_many`'s `delete` / `clear` with no `dependent` (and `dependent = nullify`) clears the type column together with the key. `#[has_many(.., as = commentable, dependent = nullify)]` and a has_many's `delete` clear both columns, and require the target's field to be optional (a compile error otherwise).
- Delegated types (guide §128): `#[delegated_type(entryable(Message, Comment))]` on the model, over the
  `#[polymorphic]` field of that name (`over = field` for another), is Rails' `delegated_type`. The columns are the
  morph field's; the types must be among its targets (a compile error otherwise). Generated: `<Key>Class` (a
  fieldless enum: `name()`, `singular()`, `is_<singular>()`, `from_stored`, `build()`), `<Key>Built`,
  and on the model `<role>_types()`, `<role>_class()`, `<role>_name()`, `build_<role>(class)`, and per type
  `<plural>()` (the scope), `is_<singular>()`, `<singular>_id()`, `<singular>(db)` (one explicit load) and
  `Model::DELEGATED: &[DelegatedInfo]`. `#[polymorphic(A = "stored", touch = col)]` names the target column that moves
  with `updated_at` on the old and new target. `#[polymorphic(.., no_from)]` skips the `From<Key>` per target, for targets that share a key type (two `Uuid` keys): build the key enum from its variants.
- Inverse: `#[has_many(comments: Comment, as = commentable)]` on `Post` and on `Page`.
- Through a polymorphic join: `#[has_many(posts: Post, through = taggings, source =
  taggable, source_type = Post)]`.

No `TypeId`, no string-to-type registry: the set of targets is the enum.
Rails: `commentable_type` holds any class name and is resolved by `constantize` at
run time; Loco's set is closed so that `match` is exhaustive.

### 5.6 Self-referential relations

```rust
#[model]
#[belongs_to(parent: Page)]                       // parent_id: Option<Id<Page>>
#[has_many(children: Page, foreign_key = parent_id)]
pub struct Page { /* … */ }

impl<M: Model> Query<M, M, ()> {        // `key`: the key column, `parent`: the column that holds the parent's key
    pub fn descendants_of<K, P, V>(key: K, parent: P, root: V) -> Self;   // the root and every row below it
    pub fn ancestors_of<K, P, V>(key: K, parent: P, root: V) -> Self;     // the root and every row above it
}
let below = Query::<Page>::descendants_of(Page::id, Page::parent_id, root.id).order(Page::id).all().on(&db).await?;
```

Both render one `WITH RECURSIVE` statement, joined with `UNION`, so a cycle ends; the result is an ordinary query (querying guide §189).

---

## 6. Writes

### 6.1 Create

There are two spellings. `Post::new()` returns the create builder, filled with `.set(column, value)`.
A required column (NOT NULL, no `#[column(default)]`, not the key, not generated, not
managed) that was not set is `Error::Validation` (`ErrorKind::Blank`; for the key of a `belongs_to`, `Required` on the
relation, "must exist"), before any statement.
`Post::create(NewPost { .. })` takes a struct in which each required column is a plain field, so one that
is left out does not compile (probe p4). `..Default::default()` fills the rest only when the type of every required
column has a `Default` (`Id` has none, so not with a foreign key), and then a required column left out takes that default, an empty text for instance.
The key, the managed timestamps, the lock version and `#[column(generated)]` columns are not fields of it.

```rust
let post: Post = Post::new()
    .set(Post::author_id, user.id)
    .set(Post::title, "Hello")
    .create().on(&db).await?;
```

```rust
pub struct Build<M> { /* private */ }          // Post::new(), one type for every model
impl<M: Model> Build<M> {
    pub fn set<K, V, W>(self, key: K, value: V) -> Self where K: SetKey<M, V, W>;   // a column, a `belongs_to` and `&record`, a `#[polymorphic]` reference; a nullable column also takes Some(..) and None; a later call wins
    pub async fn create<E: Executor + Suits<M::Write>>(self, db: &E) -> Result<M>;
    pub async fn insert<E: Executor + Suits<M::Write>>(self, db: &E) -> Result<u64>;   // without RETURNING
    pub fn validate(&self) -> Result<(), ValidationErrors>;                            // `validate_with(db)` also runs the rules that query
    pub fn skip_validation(self) -> Self;
    pub fn context(self, context: impl ValidationContext) -> Self;
}
pub struct NewPost {                           // generated; `Deserialize`, and `Default` where the required types have it
    pub author_id: Id<User>, pub title: String,     // required: T
    pub body: Option<String>, pub votes: Option<i32>,   // nullable or defaulted: Option<T>; None is left out of the INSERT
}
impl<M: Writable + Keyed, S, L> Query<M, S, L> {
    pub async fn first_or_create<E, N>(self, new: N, db: &E) -> Result<(M, bool)>
        where E: Executor + Suits<M::Write>, N: PartialRow<M>;   // first() in key order, else create(new) with its validations and hooks; bool = created
}
```

- `None` cannot be passed to a NOT NULL column (`set` takes a `Value`, which
  `Option<T>` does not implement — probe p6).
- `create` runs validations (§6.8) and hooks (§6.9), sets managed timestamps from the
  executor's clock unless they were set explicitly, sends one `INSERT … RETURNING`
  and returns the row **as stored** (defaults and generated keys included).
- `first_or_create`: `Tag::filter(cond).first_or_create(new_tag)` selects, and
  inserts only when nothing matched; under a concurrent insert it returns
  `UniqueViolation` — use `find_or_create_by` or `create_or_find_by` (§4.7) when a unique key backs the lookup.

Why a builder beside the struct: the builder names only the columns it sets and takes a relation or a
decimal text as Rails' assignment does; the struct is what a request body deserializes into, and has the
compiler check for the required columns. Rails: `Post.create(title: …)` accepts any hash and reports
a missing column at run time, from the database.

### 6.2 Bulk insert and upsert

```rust
impl<M: Writable> InsertMany<M> {
    pub fn on_conflict_ignore(self) -> Self;                             // ON CONFLICT DO NOTHING
    pub async fn run<E: Executor + Suits<MultiStatement>>(self, db: &E) -> Result<u64>;            // rows inserted
    pub async fn returning<E: Executor + Suits<MultiStatement>>(self, db: &E) -> Result<Vec<M>>;   // in input order
    pub async fn returning_keys<E: Executor + Suits<MultiStatement>>(self, db: &E) -> Result<Vec<M::Key>> where M: Keyed;     // RETURNING the key alone
    pub async fn returning_with<P: Projection<M, I>, I, E: Executor + Suits<MultiStatement>>(self, p: P, db: &E) -> Result<Vec<P::Output>>;  // RETURNING upper(name), ...
}
impl<M: Writable, R> Upsert<M, R> {                     // R: Single | Bulk
    pub fn on_conflict<C: ColumnSet<M>>(self, target: C) -> UpsertOn<M, Pending, R>;  // a column or a tuple of up to 5
    pub fn on_conflict_expr<X: IntoExpr<Scope = M>>(self, target: X) -> UpsertOn<M, Pending, R>;  // ON CONFLICT (lower(external_id)): an expression index
}
impl<M: Writable, S, R> UpsertOn<M, S, R> {
    pub fn target_where<W, I>(self, cond: W) -> Self where W: IntoCond<M, I>;  // partial unique index predicate
}
impl<M: Writable, S: CanCopy, R> UpsertOn<M, S, R> {            // nothing chosen yet, or `update` already
    pub fn update<C: ColumnSet<M>>(self, columns: C) -> UpsertOn<M, Copying, R>;    // col = excluded.col and no others (Rails update_only)
}
impl<M: Writable, S: CanSet, R> UpsertOn<M, S, R> {             // Rails `on_duplicate:`; not after `update`
    pub fn update_all_columns(self) -> UpsertOn<M, Updating, R>;       // every column the rows set, but not the target, key, readonly columns and the stamps Loco sets
    pub fn set<C: Column<Model = M>, V>(self, column: C, value: V) -> UpsertOn<M, Setting, R>;
                                                               // col = expr; may use excluded(col); a value, None (NULL) or an expression
}
impl<M: Writable, R> UpsertOn<M, Pending, R> {
    pub fn ignore(self) -> UpsertOn<M, Ignoring, R>;           // DO NOTHING
}
impl<M: Writable, S: Updates, R> UpsertOn<M, S, R> {
    pub fn filter<W, I>(self, cond: W) -> Self where W: IntoCond<M, I>;   // DO UPDATE … WHERE
}
impl<M: Writable, S: Ready> UpsertOn<M, S, Single> {            // not Pending; any Suits<M::Write> executor
    pub async fn run<E>(self, db: &E) -> Result<u64>;           // rows inserted or updated
    pub async fn returning<E>(self, db: &E) -> Result<Option<M>>;   // None when the conflict skipped the row
}
impl<M: Writable, S: Ready> UpsertOn<M, S, Bulk> {              // E: Executor + Suits<MultiStatement>
    pub async fn run<E>(self, db: &E) -> Result<u64>;
    pub async fn returning<E>(self, db: &E) -> Result<Vec<M>>;  // skipped rows are absent
}
impl<M: Model> InsertSelect<M> {
    pub const fn on_conflict_ignore(self) -> Self;
    pub fn to_sql(&self, dialect: Dialect) -> Result<String>;
    pub async fn run<E: Executor + Suits<M::Write>>(self, db: &E) -> Result<u64>;   // rows inserted
}
```

Rows are sent in as few statements as the bind limit allows (§13); because that can
be more than one statement, a bulk form on a pool opens a transaction of its own when it needs
more than one, and joins the open transaction or savepoint otherwise: all or
nothing either way. `Replica` does not compile. A whole record is a row (`impl NewRow<M>
for M`): `User::insert_all(users)` writes every column as the record holds it, key and
timestamps included, with no `generate` fill, STI default or validation.

`Post::insert_all(rows)` takes any `IntoIterator` whose items
are `NewRow<Post>` — a builder, a `NewPost` or a whole record — and gives
`InsertMany<Post>`. Every row names the same columns as the first (the generated key aside), as in Rails;
another list is `Error::Configuration` ("All objects being inserted must have the same keys"). The columns
no row names are left to the database default. The rows go out as multi-row `INSERT`s, cut at
`floor(limit / columns)` rows; a row that sets nothing is its own `DEFAULT VALUES` statement.
Unlike Rails' `insert_all`, a conflicting row is an error (Rails `insert_all!`) unless the call says
`on_conflict_ignore()`.
Bulk forms run the validations that need no query (Rails runs none), set managed timestamps, and **skip hooks and counter
caches** (as Rails `insert_all` does). `insert_all` and `upsert_all` validate every
row; `insert_select` does not (its values are a query, not in hand). An empty
`insert_all`/`upsert_all` sends nothing: `run` is `Ok(0)`, `returning` is
`Ok(vec![])` (Rails `insert_all([])`). `upsert` without `update`/`update_all_columns`/
`set`/`ignore` is a compile error (the state type has no `run`).

`Post::upsert(row)` and `Post::upsert_all(rows)` follow Rails'
`upsert_all`. The conflict target is a typed set of columns, not an index name: the
columns of the unique index (or the primary key), in any order; a partial index adds
`.target_where(cond)` (or `target_where_sql("active")`, the predicate as the index has it, which SQLite and
PostgreSQL need when it holds a value). Rails' `unique_by: :index_name` is that index's columns plus its
predicate. A target that is neither the primary key nor a unique index of the table is
`Error::Configuration` ("No unique index found for ..") before the statement. There is no `ON CONSTRAINT` (Postgres only). With
`update_all_columns` rows whose target values are equal collapse into the last, since a database refuses to touch one
row twice in a statement; with `update(cols)`, `set` or a `filter` such a row starts another statement, so it meets
what the one before it wrote (PostgreSQL gives Rails an error there); `ignore` keeps the first. The rows start with the
default scope's values, and the base of a shared table does not write its empty type column. `update_all_columns` updates every column the rows set except the target, the
primary key, `#[column(readonly)]` columns and a `created_at` Loco stamps itself; with it and with `update`, `updated_at` is set from the clock **only when a value
the conflict writes changes** (`CASE WHEN stored IS NOT DISTINCT FROM proposed … THEN
updated_at ELSE now END`, as Rails), unless the rows set `updated_at` themselves; `set` writes what it is given
and stamps nothing, as Rails' `on_duplicate:`. An
upsert with nothing left to update is `DO NOTHING`. `Single` runs on any executor
`create` accepts and `returning` gives an `Option`; `Bulk` follows `insert_all` (a pool opens its own transaction when chunked).

A model may declare several `#[timestamp(created)]` and several
`#[timestamp(updated)]` columns (`updated_at` and `updated_on`); each is a `Timestamp`,
`NaiveDateTime` or `Date`, and the stamp is written in that type. On an upsert every
`updated` column moves only when a written value changes, and `created` columns Loco stamps are never
in `DO UPDATE`. `.no_touch()` on a one-row changeset (`update`) leaves every
`updated` column and every `belongs_to(.., touch)` parent alone (Rails `save(touch:
false)`); `update_all` is a bare `UPDATE` (Rails `relation.rb:602`) and `.touch()` on its
changeset opts in to the `updated` stamp; `db.no_touching::<M>()` is Rails' `no_touching` as a guard (§6.6).

**Bulk-write options.** `#[model(record_timestamps = false)]` (`Model::RECORD_TIMESTAMPS`) leaves the managed stamps out of a create, a bulk write and the `updated_at` of an update; `.record_timestamps(bool)` on `insert_all`, `upsert` and `upsert_all` overrides it for that call and decides whether an upsert's conflict moves `updated_at`. `author.assoc(Author::books).insert_all(rows)` / `.upsert_all(rows)` carry the owner's key (it wins over a row's); `Query::create_with(..).insert_all(rows)` / `.upsert_all(rows)` start every row with the query's scope. `sql::greatest(x, v)` / `sql::least(x, v)` are scalar `GREATEST` / `LEAST` (SQLite `MAX(a, b)` / `MIN(a, b)`). A `before_create` hook may
`set` the key column, and the row is stored under it. `#[model(table_name = "schema.t")]` quotes
each part (`"schema"."t"`, `"schema"."t"."col"`); migrations take a `schema.t` table name
and hold each part to the identifier limit.

`Post::insert_select(columns, query)` is `INSERT INTO posts
(columns) SELECT …` (Laravel's `insertUsing`): `columns` is one column or a tuple of up
to eight of the model, `query` a `Select` whose row type is exactly the columns' types
(`Option<T>` for a nullable column), so a select that does not fit does not compile
(`tests/ui/a4_insert_select_type_mismatch.rs`). One statement is sent, so `run` takes
any primary executor that `create` takes, not only a transaction. Managed timestamps the
columns do not name are appended to the select as binds of the executor's clock; columns
the statement does not name keep their database defaults. A column named twice is
`Error::Configuration`; a select that can return nothing sends nothing and `run` is
`Ok(0)`. `to_sql(dialect)` returns the statement. Hooks, validations and counter caches
are skipped (the values are a query, not in hand). `on_conflict_ignore()` is `ON CONFLICT DO NOTHING`; `run` answers the rows that went in.

### 6.3 Update

PATCH: every changeset `PostChangeset<..>` has `set_some(Post::title, Option<V>)` (`V: Into<C::Type>`; the key, the lock version and a readonly column are refused at compile time): `Some` writes the column, `None` leaves it out of the statement. The struct `PostChanges` has one `Option` per column a
changeset may set (`Option<Option<T>>` for a nullable one) and deserializes from a request body: `post.update(PostChanges { title: Some(..), ..Default::default() })`.

Loaded wrappers: `LoadedPost<L>` implements `Serialize` when the model and every loaded value do: the model's fields flattened, then one field per loaded relation by its name. Known gap: an `inverse_of` seed and a loaded polymorphic reference (`#[polymorphic]`) are omitted from the JSON (the morph record enum is not generic over the load list, so it has no bound to wait on; to be built with the loader work).

`record.change()` starts a changeset bound to one row; `query.change()` one bound to
every row the query matches. A column is set with `.set(Post::col, value)`:

```rust
let post = post.change().set(Post::title, "Edited").set(Post::votes, Post::votes + 1).update().on(&db).await?;
let n = Post::filter(Post::author_id.eq(user.id)).change().set(Post::status, Status::Archived).update_all().on(&db).await?;
```

```rust
// `Changes<M, T>` is #[doc(hidden)]; applications name `PostChangeset<T>`, which has these methods
// (`update`, `no_touch`, .. come from traits the prelude imports).
impl<M: Model, T> Changes<M, T> {
    pub fn set<K, V, W>(self, key: K, value: V) -> Self where K: ChangeKey<M, V, W>;   // a value or an expression over M alone that cannot be NULL; a nullable column also takes Some(..), None and a nullable expression
    pub fn no_touch(self) -> Self;                                  // leave updated_at alone
}
impl<M: Keyed + Writable> Changes<M, OneRow> {
    pub fn has_changes_to_save(&self) -> bool;
    pub fn will_save_change_to<C: Column<Model = M>>(&self, column: C) -> bool;
    pub fn validate(&self) -> Result<(), ValidationErrors>;         // as Build::validate
    pub async fn update<E>(self, db: &E) -> Result<M> where E: Executor + Suits<M::Write>;
    pub async fn update_columns<E>(self, db: &E) -> Result<M> where E: Executor + Suits<M::Write>;   // the assigned columns alone: no validation, hooks, updated_at or lock version
}
impl<M: Writable> Changes<M, ManyRows> {
    pub async fn update_all<E>(self, db: &E) -> Result<u64> where E: Executor + Suits<M::Write>;   // rows matched
}
```

One row (`update`):

- A value equal to the row's current value is not written. With no
  recorded change, `update` sends **no statement**, does not move `updated_at`, and
  returns the row unchanged.
- Otherwise it sends `UPDATE … SET <changed columns>, updated_at = <clock> WHERE
  <key> … RETURNING *` and returns the row as stored. Zero rows matched is
  `Error::NotFound`, or `Error::Stale` on a locked model (§6.5).
- `set` does not take the key (`rekey(key)` does) or the lock version.
- The original value is untouched: `change()` borrows the row and copies it, and `update`
  returns a new one. The model has no dirty flags. Rails: the record tracks its own
  changes and `save` decides at run time what to write.

Many rows (`update_all`): exactly the listed columns are written, and a `#[lock_version]` moves up by one (§6.5); `updated_at` is
**not** added (same as Rails `update_all`), no validations, no hooks, no lock
check. Expressions may use the row's own columns, `excluded` is not available, and a
correlated scalar subquery (§4.9) is allowed as a value.

`update_all` and `delete_all` on a query with a `limit`, an
`offset` or an order (and `delete_all` with joins) render `WHERE "t"."key" IN (SELECT "t"."key" FROM "t" … WHERE …
ORDER BY … LIMIT n OFFSET m)` on both dialects, one statement; `update_all` over joins alone is an `UPDATE .. FROM` (§4.2). A limit or offset
counts as a filter for `Error::UnfilteredWrite`; a join does not. A composite key is a row value; a model without a
key is `Error::Unsupported`; so is a query that is
`DISTINCT`, a set operation, a derived table or carries a CTE. A row lock on the
query is dropped from the subquery.

`record.increment(col, n)`, `decrement` and `toggle` answer a changeset that sets the column to the record's own value plus `n`
(Rails `increment`); `increment_now(col, n)` is Rails' `increment!`, one `UPDATE col = COALESCE(col, 0) + n`. An atomic
change inside an update is `change().set(Col, Col + n)`.

- Dirty tracking: a record is a value, so "dirty" is the changeset's. On
  `post.change().set(Post::title, "x")`: `changed()` (`Vec<ColumnRef>`), `changes()` (`Vec<AttributeChange>` with
  typed `was(col)` / `now(col)`), `has_changes_to_save()`, `will_save_change_to(col)`,
  `attribute_was(col)`, `attribute(col)`, `attribute_change(col)`, `restore(col)` and
  `restore_all()`. `update_saved(db)` and a create shape's `create_saved(db)` return
  `Saved<M>` (dereferences to the record): `saved_changes()`, `has_saved_changes()`,
  `saved_change_to(col)`, `saved_change_to_attribute(col)`, `attribute_before_last_save(col)`.
  A column is a typed constant; `ColumnRef::name()` only reports. `Tracked::new(record)` is a record
  changed in place with Rails' dirty methods, `Unsaved<M>` an unsaved record as a value. `will_change(col)` (`attribute_will_change!`) lists the column
  as changed with the stored value on both sides and `update` writes it; `clear_change(col)`
  (`clear_attribute_change`) drops the pending write and keeps the value readable through `attribute(col)`.
  `Keyed::query_constraints_list()` (`None` for a one-column key) is the reflection reader. `will_change` is not offered for a readonly column.
- `has_one … through` over a `has_many` source (guide §139): the first row, and a through preload keeps the first row of a `has_one` link per owner before the next hop.
- `Changes::cascade(rel)` (guide §139): carries an owner key change into the rows of a `has_one` / `has_many` in the same save (`UPDATE child SET fk = new WHERE fk = old`, only when a linked column moved). Only a direct `has_one` / `has_many` (the relation must be `Owns`; a `belongs_to` or `through` does not compile, trybuild `kq_cascade_belongs_to` / `kq_cascade_through`); a NULL old key sends nothing (it would match every orphan); a polymorphic link (`as =`) also matches the type column and a scoped link its scope. `update_cascading(rel, children)` is `cascade(rel).update()` that also sets the new key (and the next lock version) in the children passed to it that held the old one.
- Dirty-tracking remainders (guide §131): `change().rekey(key)` assigns the key (`UPDATE .. SET key = new WHERE key = stored`; a composite key takes its tuple; `attribute_was` reads the stored key); a changeset is `Clone`; `Saved::rolled_back(original)` is the changeset a rolled-back write leaves (each changed column at the value the write gave it, managed `updated_at` and lock version left to the retry) and `Saved::and_then(later)` takes two saves of one transaction together; a create shape answers `changes()`, `will_save_change_to(col)` and `attribute_change(col)` (`(None, Some(v))`); `Changes::association_changed(rel)` / `Saved::association_previously_changed(rel)` read a relation's link columns (foreign key, and a polymorphic type); `BelongsToOf::set_saved` and `Model::touch_saved` answer the `Saved`. `Db::raw_connection()` switches lazy transactions off for the pool (`enable_lazy_transactions()` back on); `Transaction::raw_connection()` sends the `BEGIN` and `SAVEPOINT`s first. `Query::optimizer_hints(..)` renders `/*+ .. */` after `SELECT` (deduplicated across `merge`, sanitised as `annotate`); `sanitize_like(text, escape)` and `LikePattern::literal(text, escape)`; `t.timestamps().index()`; `foreign_key_columns(rel)`; `query_constraints` on a `has_many` / `has_one` is a compile error. A `Saved` also answers `new_record()`, `persisted()`, `destroyed()`, `previously_new_record()` and `current_key()` as Rails' record does after a rollback (`Record::destroy_saved` answers one for a destroy).
- `create_with`: `Query::create_with(shape)` (later calls replace per column),
  `without_create_with()`, `scope_for_create()` (typed `get(col)`), `create(new, db)` and
  `first_or_create(new, db) -> (M, bool)` start a row from `new`, over `create_with`, over
  the query's equality conditions (the later `where` of a column wins; `IN`, ranges, `OR`
  pin nothing).
- `annotate` and `create_all`: `Query::annotate("note")` (and on `Select`) writes `/* note */` after the
  select's clauses, before `ORDER BY` / `LIMIT` / a lock; repeats are dropped, `merge` appends, `/*` and `*/`
  inside a note are spaced apart. A relation `scope = |q| q.annotate(..)` annotates `related` and preloads
  (not joins). `Query::create_all(shapes, db) -> Vec<M>` is one `create` per shape (guide §72).
- `destroy` on a has_many: `rec.assoc(R).destroy(&child, db)`, `destroy_many(&[..], db)` and `destroy_all(db)` (Rails `collection.destroy`) each answer the destroyed records (`Vec<Child>`, by value; Rails' `frozen?` has no counterpart) and delete each child through its own `DELETE` and callbacks whatever `dependent` says, in one transaction; `delete` still honours `dependent` (no `dependent` clears the key). A record that is not a member is skipped; `destroy_all` reads and destroys inside one transaction (guide §80). `HasManyOf::replace(&[..], db)` answers the collection as it now is (`Vec<Child>`, Rails returns the target; `set_ids` still answers how many were added).
- Preload rows in hand: `Model::query().includes(rel)..preload_onto(rows, db)` loads the query's `includes(..)` relations for rows already held (Rails `Preloader.new(records:, associations:).call`): one statement per relation, the query's own conditions are not run, rows come back wrapped in the order given; an `Include` filter is the preload's scope (guide §87).
- Standalone preloader (guide §109): `Preloader::on(rows).includes(rel)..run(db)` is Rails `Preloader.new(records:, associations:).call` over rows of one model; `Include::available(pool)` / `rel.available(pool)` (a `belongs_to` or `has_one` only; a `has_many` has no such method) hands target rows that stand in for the statement: a parent whose key a pool row carries gets that row and its key leaves the `IN` list, no statement is sent when every key is covered, and the pool is not used when the link is a `through` chain, has a relation scope, the include has a `filter`/`order`, or the link is polymorphic (Rails "queries when scoped"). `preloader_a.also(preloader_b)` loads rows of several models together: includes with an equal statement shape (target, key column, scope, filter, order) send one statement over the union of their keys; the result is the pair of the two outputs. Only the first level is grouped; a `through` relation is never grouped.
- Dependent cascades: the recursion is boxed, and a delete keeps the `(table, key)` pairs it is walking on the transaction: a cascade that reaches one again leaves it to the outer delete (each hook runs once, a `dependent` cycle ends, a missing row is still `NotFound`; guide §90).

- Store-accessor dirty tracking (guide §141): `Key::<M, T, V>::new(M::settings, |s| s.color.clone())` (a const next to the model) is a typed field of a `Json<T>` column, `T: Default`; a changeset, the create shape and a `Saved` answer `will_save_change_to_key(K)` / `attribute_change_key(K) -> Option<(V, V)>` / `attribute_was_key(K) -> Option<V>` (`None` for an unchanged column) and `saved_change_to_key(K)` / `saved_key_change(K)` / `key_before_last_save(K) -> Option<V>` (Rails `color_changed?`, `color_change`, `color_was`, `saved_change_to_color?`, `saved_change_to_color`, `color_before_last_save`). A NULL document reads as `T::default()`; a whole new document that reads the same value leaves the key unchanged. A key of a non-`Json<T>` column or of another model does not compile.
- Attribute predicates and `composed_of` assignment (guide §141): `Attribute::present()` / `predicate()` (Rails `attribute_present?` / `attr?`) on every column type and `Option` of one; `row.present(col)` / `row.predicate(col)` (`Attributes`, every model) and the same two on a create shape; a computed select-list column is a typed projection whose value answers `predicate()`. `impl ComposedWrite<M> for V` (`decompose() -> Vec<Part<M>>`, `Part::new` / `null` / `opt` over an assignable column of `M`), `ComposedNil` (`allow_nil: true`), `Convert<M, In>` / `ConvertNil<M, In>` (`converter:`, one impl per input type) give a changeset `compose(&v)`, `compose_none::<V>()`, `compose_from::<V, _>(input)`, `compose_from_nil::<V, _>(input)` and `composed::<V>()` (the aggregate as written); nil for an aggregate without `allow_nil` and a value with no converter do not compile (Rails `NoMethodError`).
- `Serialized<T>` / `SerializedBlob<T>` (guide §143): Rails' `serialize :content, type: Hash`; `Option<Serialized<Hash>>` is a `Json<T>` column (text/JSON) and `Option<SerializedBlob<Array>>` the document as JSON bytes in a `binary` column, and a NULL, the JSON text `null` or a blank blob reads `Some(Serialized(T::default()))` (`T: Default`); a document of another type is `Error::Decode`; `None` and `T::default()` are written as NULL, any other value as the document. `AsText<Json<T>>` / `AsText<Serialized<T>>` is the same document in a `text` column: it binds as the JSON text, so `eq` / `in_list` compare `text` with `text` on PostgreSQL, where a bare `Json<T>` binds `jsonb`.
- `filter_attributes` (guide §141): a model's `Debug` (and `{:#?}`) shows a filtered non-NULL column as `[FILTERED]`. `#[model(filter_attributes = [AttrFilter::column(M::col), AttrFilter::name_contains("token"), AttrFilter::name_where(|n| ..), AttrFilter::rewrite::<M>(|col, text| ..)])]` replaces the process-wide default (`filter::set_default([..])`, a guard that restores the previous one; `[]` filters nothing); `record.attribute_for_inspect(M::col)` is the shown text. `Debug` is generated by `#[model]` and is the derived output when nothing is filtered. A `#[model(inspect)]` model's `Debug` is its own `inspect` text; new, changed and partly read records follow its `impl Inspect` too, and show each value as `[FILTERED]` where no record can be made of them (D4551).
- `Composed` and `implicit_order`: `impl Composed<M> for Value` (`matches`, `blank`, `compose`) is Rails'
  `composed_of`; `filter(v.matches())`, `filter(V::blank())` and `filter(V::matches_any(&values))` are
  `where(address: v)`, `where(address: nil)` and `where(address: [a, b])`. `#[model(implicit_order_column = [a, b])]` (a trailing `none` leaves the key out) is `implicit_order_column`
  and `query_constraints` order: `first`, `last`, `nth`, `nth_last` and `paginate` order an unordered query by those
  columns before the key. `alias_attribute` is a second associated const of the column type (guide §68).
  `unscope(column)` also removes an `OR` group whose every branch tests that column.

### 6.4 `excluded`

Inside `UpsertOn::set` and `UpsertOn::filter`, `excluded(Counter::value)` is the
value the insert proposed and the bare column is the stored one:
`.set(Counter::value, Counter::value + excluded(Counter::value))`,
`.set(Stat::peak, greatest(Stat::peak, excluded(Stat::peak)))`
(`render/dml.rs`).

### 6.5 Optimistic locking

A model with a `#[lock_version]` field: `update` and `destroy` add `AND lock_version =
<loaded value>` and `update` sets `lock_version = lock_version + 1`. Zero rows
matched is `Error::Stale { model, key, action }` whether the row changed or vanished (Rails
`StaleObjectError`). A changeset with no changes sends nothing and does not bump the
version. The changeset's `set` does not take the field (the database moves it); `delete` does not check it; the create shape
may set it, as Rails allows. `touch` and `touch_columns` check and bump the version
as `update` does. `update_all` sets `lock_version = lock_version + 1` besides its SET, with a column
expression or a value alike (Rails' hash form); `.keep_version()` on the changeset
leaves the lock column out (Rails' string form). `.bump_lock_version()` is kept for
generated code and changes nothing. Counter updates (Rails `update_counters`, `increment_counter`) are `Model::counters(keys)` (§5.2), which bumps the lock itself.
Upserts do not check or bump the lock.

The lock field may be an `Option<i32>`/`Option<i64>` for a column without a default
(Rails' `lock_without_default`): a NULL counts as 0. The check is `lock_version IS NULL`
for a record that holds NULL (`= NULL` matches nothing), and the bump is `lock_version =
COALESCE(lock_version, 0) + 1`, so the first write leaves 1. A record loaded from a NULL
reads `None`, not 0. A create that does not give the field inserts 0, so a record the ORM
made starts at 0 and never holds NULL. The field may have any name: a legacy `version` column is `#[lock_version]
pub version: i32` and `Error::Stale` names the record by its key.

`change().expect_lock_version(n)` makes an update expect the row to hold `n` instead of the version the record was read with (Rails `record.lock_version = n; record.save`); another version is `Error::Stale`. One that differs from the record's is a change (`changes()`, `will_save_change_to`), and an update that sets nothing else is sent; 0 matches a NULL. `#[polymorphic(A, B, touch)]` touches the target row of a write, and the old and the new target when the reference moves, as `belongs_to(.., touch)` does. A model with hooks has its managed `created_at` / `updated_at` set before `before_create` runs. A `counter_cache` count up or down moves the parent's `#[lock_version]`; a parent deleted with its `dependent` children checks its version first and is then deleted by key.

### 6.6 Delete, dependents, counter caches, touch — and when a transaction is required

`record.destroy(db)` deletes by key (and lock version) with the hooks and dependents below; `record.delete(db)` is
one `DELETE` by key and nothing else (Rails `delete`). `query.delete_all(db)` deletes
by filter and returns the count; it runs no hooks and no dependents. `query.destroy_all(db)` loads the rows and destroys each.

Preferred: declare `ON DELETE CASCADE / SET NULL / RESTRICT` in the migration and let
the database do it. When the relation attribute says `dependent = ..`, `counter_cache = field`, or `touch`, a write of that model is more than
one statement. The macro then sets `Model::Write = MultiStatement`, and:

```rust
pub trait Primary: Executor {}              // sealed: Db, Connection, Transaction, Savepoint; not Replica
pub trait Suits<W>: Primary {}
impl<E: Executor + Primary> Suits<SingleStatement> for E {}
impl<E: InTransaction + Primary>   Suits<MultiStatement>  for E {}
impl                               Suits<MultiStatement>  for Db {}
```

Every typed write is bounded by `Suits<..>`, and every `Suits` impl requires `Primary`,
so a write through a `Replica` does not compile. For a `MultiStatement` model,
`create`, `update`, `destroy` and `delete` accept a transaction, a savepoint or the pool. On a
transaction or savepoint the write joins it. On the pool (`&Db`) the write opens a
transaction of its own, runs the hooks and the other statements inside it, and commits
(`after_commit` then runs), as Rails wraps every `save` and `destroy`. A `Connection`
has no `begin` and is refused at compile time. The implicit transaction is the write's
only: a one-statement write sends no `BEGIN`.

- `counter_cache = comments_count` on `Comment`'s `belongs_to(post)`: create adds 1,
  delete subtracts 1, a change of `post_id` moves 1 — each as
  `SET comments_count = comments_count ± 1` (never read-modify-write). `update_all`,
  `delete_all` and bulk inserts do not maintain it.
- `touch` (a bare flag on `belongs_to`): a create, an update that changes a column, or a delete
  of the child sets the parent's `updated_at` to the clock (and moves its `#[lock_version]`
  up by one, as `touch` does), in the same transaction as the write. An update that moves the
  foreign key touches the old parent too. A changeset with no change, a `NULL` key, a parent
  without `updated_at` and a parent that is gone send nothing and fail nothing. A `touch` of the child
  touches the parent too, as in Rails; `update_all`, `delete_all` and bulk inserts do not.
- `dependent = restrict`: `Error::ForeignKeyViolation` before any delete if a
  dependent row exists; `restrict_with_exception` is `Error::DeleteRestricted`, `restrict_with_error` `Error::Validation`.
- `dependent = destroy_async`: after the commit, a `DestroyJob` destroys the children (the pool's `AsyncDestroyer`).
- `dependent = delete` destroys each child through its own delete (Rails `:destroy`):
  the children's hooks and their own dependents run. `dependent = delete_all` is one
  `DELETE … WHERE fk = key` (Rails `:delete_all`), nothing of the children runs.
  `nullify` is one `UPDATE … SET fk = NULL` (the field must be `Option`; on
  a polymorphic `as` it clears the type too). All run inside the delete's transaction, before the parent's row
  goes. On a `through` relation it acts on the join rows (§5.1).
- `counter_cache = field` on a `belongs_to` adds 1 on create, subtracts 1 on delete and
  moves the count when an update changes the key (one `UPDATE .. SET c = c ± 1` per
  parent, in the write's transaction). A cached count is read as the plain field;
  `with_count`/`count_for` always run `COUNT`. A `#[polymorphic(.., counter_cache = col)]`
  counts on every target.

`record.touch(db)` sets `updated_at` to the clock with one `UPDATE` and returns the
row as stored; on a model with no update timestamp it sends nothing and returns the
record (Rails: touching a record without timestamps is unexceptional).
`record.touch_at(time, db)` and `touch_columns_at(cols, time, db)` (`touch(time: t)`) stamp `time`
instead of the clock. `record.touch_later(db)` / `touch_columns_later(cols, db)` queue the touch on a
transaction or savepoint: one `UPDATE` per record, sent just before the transaction's
commit (releasing a savepoint sends nothing; a test harness's fixture transaction, Rails' non-joinable one, makes a
savepoint opened directly on it the outermost user-level transaction, which does send), dropped by the rollback of the
savepoint that queued it; rows read meanwhile still hold the old stamps, the row it returns holds
the new ones, and an immediate `touch` of the same record takes the queued columns with it (`touch_later` on a
pool executor is `touch`). `db.no_touching::<M>()` / `db.no_touching_all()` (`Model.no_touching { }` as a guard value: `NoTouch`, an executor) make `touch`, `touch_later` and the touches of `belongs_to`/`has_one` leave those tables alone while the write goes through it; `guard.no_touching_for::<M>()` is `no_touching?` and a plain executor answers `false`; a guard has no effect on code that holds another executor. `db.suppress::<M>()` (`Suppressed`) makes a `create` or `update` of `M` through it send nothing and answer `Error::Suppressed` (Rails answers the unsaved record; the callback chain the write belongs to decides whether that is an error). A relation declared `readonly` (`#[has_many(.., readonly)]`, any kind) loads `Readonly<T>` rows. `touch_columns` takes only columns a write may set: a `#[column(readonly)]` one does not
compile (Rails: `ActiveRecordError`). `#[belongs_to(owner: Owner, touch = happy_at)]` also stamps the parent's `happy_at`.
`record.touch_columns(Post::read_at, db)` (or a tuple of up to five) also sets those
timestamp columns, all to the same clock reading; a column that is not `Timestamp` or
`NaiveDateTime` is a compile error. Nothing else is written, no validations run, of the callbacks only `after_touch` and the
commit ones do, and a `#[lock_version]` is checked and bumped. The relation `touch` attribute is a
separate feature (§5.1).

### 6.6.1 Queued parent touches

`belongs_to(touch)` queues the parent's `UPDATE` (`Executor::__later`, keyed by table and key) in any transaction, savepoint or `Db::transaction` closure, when the parent has no callbacks to run; a harness's fixture transaction (which never commits) sends it with the write. Repeated touches of one parent are covered by one `UPDATE`, sent before the outer commit. Repeated touches of one parent that name different columns are one `UPDATE` with the union of the columns, stamped with the latest clock reading; a parent deleted in the transaction drops its queued touch. Without a transaction the touch is sent with the write.

`has_one(touch)` queues the owned row's `UPDATE` the same way: it is keyed by the child table and the owner's key, and sent when the savepoint block of a graph save ends, so a child the same save inserts is touched after its `INSERT` (INSERT owner, INSERT child, UPDATE child). A child with callbacks to run is touched at once, before the write.

A `belongs_to` or `#[polymorphic]` with both `touch` and `counter_cache` (`counter-touch-merge`) is one `UPDATE` for the counter, the `updated_at` stamp, the named touch column and the parent's `#[lock_version]` bump (Rails' `update_counters(.., touch:)`): a create, a delete, or an update that moves the reference sends it for each parent it counts, and the touch of that write is not sent again. An update that moves no counter still touches alone. A parent with callbacks to run, or one inside `no_touching`, keeps the touch and the counter as two statements (touch first); a relation with a composite key keeps two statements.

`loco_orm::after_all_commit(&[&outer, &inner], f)` (Rails `ActiveRecord.after_all_transactions_commit`) names the blocks to wait on, `Transaction` or `Savepoint`, of any `Db`, as no ambient connection exists to ask. `f` runs once every block has committed, is dropped if any rolls back, and runs at once for an empty list.

### 6.7 Soft delete

A model with `#[soft_delete] pub deleted_at: Option<Timestamp>` implements `SoftDelete`:

- every query on it adds `deleted_at IS NULL`, including as a join target, a preload
  target and inside `any`/`exists`; `with_deleted()` removes the filter,
  `only_deleted()` inverts it;
- `record.destroy(db)` sets `deleted_at` and `updated_at` to the clock (one `UPDATE`,
  lock-checked); `record.delete(db)` marks the row without hooks or a lock check, and `query.delete_all(db)` does the same in bulk;
- `record.restore(db)` clears it (an update: its hooks run, validations do not); `record.force_destroy(db)` and
  `query.force_delete_all(db)` really delete;

  ```rust
  pub trait SoftDelete: Record {
      fn restore<E>(self, db: &E) -> impl Future<Output = Result<Self>> + Send
          where E: Executor + Suits<Self::Write>;   // an update of deleted_at and updated_at: update hooks, no validation
      fn force_destroy<E>(self, db: &E) -> impl Future<Output = Result<()>> + Send
          where E: Executor + Suits<Self::Write>;   // as `destroy` on a plain model: hooks, dependents, lock check
  }
  ```
- `unscoped()` and `unscope(..)` lift a default scope, not this filter; only `with_deleted()` and `only_deleted()` do. A soft `destroy` runs the destroy hooks and cascades only to soft children, which it soft-deletes: plain children are left alone, `nullify` does not run and `restrict` still checks; a force delete cascades in full; `restore` does not restore children;
- unique keys that must ignore deleted rows are partial indexes (§10.3).

Rails has no soft delete and people reach for `default_scope`, which then leaks into
every association and `unscoped` call. Loco builds in the one case and makes any other default scope an explicit, typed function named on the model (§4.5), so `unscope` and `unscoped` are visible at the call site.

### 6.8 Validation

```rust
#[validate(length(minimum = 1, maximum = 200))]  pub title: String,
#[validate(range(min = 0))]                      pub votes: i32,
#[validate(format = is_slug)]                    pub slug: String,       // fn(&str) -> bool
#[validate(uniqueness(scope = site_id))]         pub email: String,      // SELECT before the write
```

| Rule | Applies to | Checks |
|---|---|---|
| `presence`, `absence` | text, numbers, `bool`, dates, lists, `Option<_>` of them | not (or) `None`, empty, whitespace-only or `false` |
| `length(minimum, maximum, is, within)` | `String`, lists, integers | Unicode scalar values (not bytes), items, or characters as written; `too_short`, `too_long`, `wrong_length` give each failure its text |
| `range(min, max)` | any ordered value | inclusive bounds; `digits = n` rounds a `Decimal` first |
| `numericality(..)` | numbers, `String`, `validate::Numeric` | a number, with Rails' options |
| `comparison(..)` | any `validate::Comparable` | six bounds: a constant or a function of the record |
| `acceptance(accept)` | `bool`, `String`, any `PartialEq` with `accept` | an accepted value |
| `confirmation` | any `PartialEq` | equal to the field or `#[transient]` named `<attribute>_confirmation`, when that is given |
| `inclusion`, `exclusion` | any value a list or range can hold | membership: `= [..]`, `([..], message = ..)`, or `list_by = fn(&Draft<M>) -> list` |
| `format = f`, `format(with \| without = ".." \| f)` | any with `f: fn(&T) -> bool` (`fn(&str) -> bool` on a `String`), `String` with a regex | the predicate or the regex; `with_by` / `without_by` make the regex from the draft, `multiline` allows line anchors |
| `email`, `url`, `uuid` | `String` | the shape; `url` is `http`/`https` with a host |
| `custom = f` | any | `fn(&T) -> Result<(), String>` |
| `with = v` | any | an `EachValidator`: a struct, or `fn(&Validator<M>, &'static str, Option<&T>)` |
| `uniqueness`, `uniqueness(scope = col)` | any column | a `SELECT`; racy by nature — keep the unique index. `None` is compared with `IS NULL`, so a second NULL fails (Rails); `uniqueness(allow_null)` skips the check for `None` |
| `#[model(validate = f)]` | the model | `fn(&Validator<M>)`; `v.error(Post::title, "…")`, `v.base("…")` |

Every rule accepts `message = "…"` (except `custom`, whose function gives the text, and `with`); the default messages are
Rails'. The text changes, the kind stays typed (`ValidationErrors::add_kind_with`). Rules also share Rails' options:
`allow_nil`, `allow_blank`, `on`, `except_on`, `when` / `unless` (`fn(&Draft<M>) -> bool`; `if` is a keyword) and `strict`.
Failures carry a typed `ErrorKind` (`kinds_on`, `full_messages`).

`None` fails `presence`, `length` (but for `maximum` alone), `range`, `numericality`, `comparison`, `inclusion` and `format` unless `allow_nil`; `format` on a `String` reads it as the empty text (Rails matches `value.to_s`).
An update checks the whole record, stored values included, as Rails does.
`.skip_validation()` on a create shape and on a changeset is `save(validate: false)`.

`uniqueness` also takes `scope = (a, b)`, `case_insensitive`, `case_sensitive`, `conditions = f`
(`f: fn(&Draft<M>) -> Cond<M>`, counts only the rows the condition selects, Rails `conditions: -> { where(..) }`; a non-function is
a compile error) and `within = Base` (the whole STI family). It runs on the write's own executor (inside its transaction),
leaving the record's own key out on an update. As in Rails, an update skips the query when neither the column nor a scope column
changes or is `NULL`, the rule has none of `conditions`, `case_insensitive`, `case_sensitive`, and a unique index already covers them (§7.10).
`validate_with(db)` on a create shape and on a changeset runs it without writing.

Contexts: `#[validate(.., on = create | update | name)]` limits a rule; a
write runs the rules without `on` plus its own context (`Create` on insert, `Update` on update), and
`.context(PostContext::Name)` adds a named one (Rails `valid?(:name)`).

`#[model(validate = f)]` and `#[model(validate(with = f, on = create | name))]` are repeatable and run in the order written, after the field rules. `Validator::get(col)` is the record as the write leaves it: the value set, else the stored one. The function runs wherever the field rules run, and `skip_validation()` skips it. `record.valid(db)` is Rails `valid?` on a stored record, uniqueness included; `record.valid_without_queries()` is the same without the rules that query, and is not async. `ValidationErrors::associated(relation, results)` / `associated_with(.., message)` is `validates_associated` (one `is invalid` under the relation). An error on `base` is its message alone in `full_messages`.

`Model::human_name()` / `Column::human_name()` and `loco_orm::messages::Messages` give names and texts: typed per-model and per-attribute overrides of the default messages, attribute names and the full-message format, resolved attribute, model, record-wide, global, built-in, and applied with `translate::<M>(&errors)`. `Messages::fallback(parent)` chains a parent locale's catalogue, asked per scope; `Messages::generate_message` makes one message. `message = ".."` interpolates `%{attribute}` and `%{count}`.

`Valid` is a public trait (`check`, `check_in(Option<&'static str>)`) so a caller's type may be held as a child; `Owner::rel.holding(&children).on(ctx).message(..)` (`validates_associated .., on:, message:`), `Record::valid_in_with(ctx, children)` and `Build::validate_children_in(ctx, children)` validate children in the owner's named context (`create` / `update` are not passed along).
Validations run in `create`, `update`, `insert_all`, `upsert` and `upsert_all`, before the statement; the bulk calls
and `upsert` do not run `uniqueness`. `validate()` (on a create shape and a changeset) is synchronous and runs every
rule except `uniqueness`, which needs a query. Failure is `Error::Validation(ValidationErrors)`:

```rust
pub struct ValidationErrors { /* private */ }
impl ValidationErrors {
    pub fn new() -> Self;
    pub fn is_empty(&self) -> bool;
    pub fn add<C: ErrorKey>(&mut self, column: C, message: impl Into<String>);          // a column constant
    pub fn add_base(&mut self, name: impl Into<String>, message: impl Into<String>);    // not about one column
    pub fn on<C: ErrorKey>(&self, column: C) -> Messages<'_>;   // the messages of one column; iterates over &str
    pub fn base(&self) -> Messages<'_>;
    pub fn objects(&self) -> impl Iterator<Item = ValidationError>;
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)>;
}
pub struct ValidationError { /* private */ }    // attribute(), kind(), options(), message(), full_message()

pub struct Validator<'a, M: Model> { /* private */ }      // the values about to be written
impl<'a, M: Model> Validator<'a, M> {
    pub fn get<C: Column<Model = M>>(&self, column: C) -> Option<C::Type>;    // None for NULL
    pub fn error<C: Column<Model = M>>(&self, column: C, message: impl Into<String>);
    pub fn base(&self, message: impl Into<String>);
}
pub struct Draft<'a, M: Model> { /* private */ }          // §6.9
```

What a column can hold is not a validation. A value the database cannot give back is refused with `ValueTooLong`,
`ValueOutOfRange` or `UnstorableValue` naming the column. `#[column(decimal(p, s))]` rounds to `s` places and refuses a number with too
many digits before the statement; text longer than a PostgreSQL column's `limit` is the database's `ValueTooLong`, and SQLite stores it.
`NaN` in a float is `NotNullViolation` on SQLite and is stored by PostgreSQL; both store infinities.

### 6.9 Callbacks

```rust
pub trait Callbacks: Record {
    fn callbacks(chain: &mut Chain<Self>) {}                                  // any number per point, below
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> { Ok(()) }
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> { Ok(()) }
    fn before_destroy(&self) -> Result<()> { Ok(()) }
    fn after_commit(&self, op: Op) {}
    fn after_rollback(&self, op: Op) {}
    // The rest are async and return Result<()>.
    fn before_save_in<E: Primary>(draft: &mut Draft<'_, Self>, op: Op, db: &E);    // may read and write
    fn validate_in<E: Primary>(draft: &Draft<'_, Self>, errors: &mut ValidationErrors, db: &E);   // after the rules
    fn after_validation_in<E: Primary>(draft: &mut Draft<'_, Self>, db: &E);
    fn before_destroy_in<E: Primary>(&self, db: &E);
    fn after_write<E: Executor>(&self, op: Op, db: &E);
    fn after_write_in<E: Primary + Lockable>(&self, op: Op, db: &E);
    fn before_commit_in(&self, op: Op, tx: &Transaction<'_>);                 // inside the transaction, once per row
    fn after_commit_in(&self, op: Op, db: &Db);                               // on the pool, once per row
}
pub enum Op { Create, Update, Delete }
impl<M: Model> Draft<'_, M> {
    pub fn record(&self) -> Option<&M>;                      // the stored row (update); None while creating
    pub fn is_set<C: Column<Model = M>>(&self, c: C) -> bool;
    pub fn get<C: Column<Model = M>>(&self, c: C) -> Option<C::Type>;  // None: not set, NULL, or an expression
    pub fn current<C: Column<Model = M>>(&self, c: C) -> Option<C::Type>;  // the value set, else the stored one
    pub fn set<C: Column<Model = M>>(&mut self, c: C, v: impl Into<C::Type>);
    pub fn clear<C: Column<Model = M, Null = Nullable>>(&mut self, c: C);
}
impl Error { pub const fn aborted<M: Model>(op: Op) -> Error; }   // Error::Aborted { model, operation }, label "aborted"
```

`Query::update(db, |c| ..)` loads the matching rows and updates each through its own `update`, so validations, `before_update` and `after_write` run per row (Rails `relation.update(attrs)`); the first failure stops the run and is returned (Rails `update!`); `Query::try_update` tries every row and answers each outcome. `Query::update_ids(db, keys, |i, c| ..)` is the ids form (Rails `relation.update(ids, attrs)`): it goes through the model by key, ignoring the receiver's conditions, and a missing key is `NotFound`. `update_all` stays one statement and runs no callbacks.

- Callback chain: `Callbacks::callbacks(chain: &mut Chain<Self>)` registers any number of
  callbacks per point (`before|around|after_save|create|update|destroy`, `before_validation`,
  `validate`, `after_validation`, `after_initialize`, `after_find`, `after_touch`,
  `before_commit`, `after_commit`, `after_rollback`; `_on(..)` for the ones Rails gives
  `on:`), in Rails' order; `after_commit` / `after_rollback` in registration order, unless the pool's
  `run_after_transaction_callbacks_in_order_defined(false)` or the chain's `commit_in_reverse_order()` says otherwise. A callback halts by returning `Err`; an `around_*`
  callback returns the closure that is its after half. `before_create`, `before_update` and `before_save_in` run
  before the validations and the chain; `after_write` and `after_write_in` run after the chain's `after_save`.
  `try_before_commit`, `try_after_commit`, `try_after_rollback` register callbacks that may return `Err`: a `before_commit` error rolls the transaction back and is the write's error; an `after_commit` error is returned after the commit and stops the chain; an `after_rollback` error is returned when the block itself returned `Ok`. SQLite transactions begin with `BEGIN IMMEDIATE` (Rails' default): every one, read-only included, takes the write lock at `BEGIN`, unless it is opened with `TxOptions::deferred()` (§7.3).
- `#[model(callbacks)]` requires `impl Callbacks for M` (a missing impl is a compile error)
  and makes the model's `Write` `MultiStatement`: a hooked model's write runs in a
  transaction, so that an `after_write` error can take the statement back. On a
  `Transaction` or `Savepoint` it joins the caller's; on the pool (`&Db`) it opens its
  own (Rails wraps every save), runs the hooks inside it and commits, and `after_commit`
  runs then.
- `before_*` are synchronous and see a `Draft` (typed `get(column)` / `set(column,
  value)`); they normalise or reject. `before_update` runs before the comparison, so it
  also runs when nothing differs. A `before_*` returning `Err(e)` halts the write: no
  statement, and the call returns `e` unchanged. `Error::aborted::<M>(op)` is the typed
  halt (Rails `throw :abort`: `save!` raising `RecordNotSaved`); from a `before_destroy` it comes back as
  `Error::NotDestroyed { model, key }` (`destroy!` raising `RecordNotDestroyed`).
- `loco_orm::rails_time::{serialize, serialize_opt}` are opt-in `serialize_with` helpers writing a time as Rails' `to_json` does (RFC 3339, milliseconds, `Z`; a naive time as UTC). The record dump is unchanged.
- `after_write_in<E: Primary + Lockable>` runs right after `after_write` with a lockable primary executor, so the hook can take a row lock (`after_save { with_lock { } }`: `Self::query().lock().find(self.id).on(db)`); an `Err` fails the write like `after_write`.
- `after_write` runs on the same transaction, after the statement, before `create`/
  `update`/`destroy` returns; an error fails the call, so the block that holds the
  transaction rolls back (Rails: an exception in `after_save`).
- `after_commit` is queued on the enclosing transaction and runs after a successful
  commit, in the order the writes were made; it cannot fail the write.
  `tx.after_commit(|| ...)` queues an arbitrary closure the same way.
- `after_rollback` runs for every queued write when the write was undone: the
  transaction rolled back or failed to commit (callbacks run after the ROLLBACK, in
  write order), or a savepoint around the write rolled back (they run when the
  savepoint rolls back and the queued `after_commit` of those writes is dropped). It also
  runs when the block is left by a panic or a dropped future, and for a guard dropped
  without `commit`/`rollback`: the rollback and the callbacks then run in the background.
- Once `COMMIT` has been sent, the outcome and the callbacks are carried through even if
  the caller's future is dropped, for a single write on the pool too. A connection lost
  during `COMMIT` leaves the outcome unknown: neither callback runs (Rails).
- What a callback fails with when no caller is left goes to `Db::on_callback_error`;
  `Db::finish_callbacks` and `Db::close` wait for callbacks in progress.
- `insert` (the create that does not read back) on a hooked model reads the row back (hooks see the stored row).
- Bulk operations (`insert_all`, `upsert`, `upsert_all`, `update_all`, `delete_all`,
  `insert_select`) and `delete` run no hooks, save the chain's `validate` callbacks where rows are validated; `touch` runs `after_touch` and the commit callbacks.

The chain holds Rails' callback points, halting included; a condition Rails writes as `if:` / `unless:` is an `if` in the
closure. The functions on the trait are the short form for a model with one callback per point.

---

## 7. Executors, transactions, timeouts

### 7.1 `Db` and `Executor`

```rust
pub struct Db { /* cloneable handle to a pool */ }
impl Db {
    pub async fn connect(url: &str) -> Result<Db>;
    pub async fn connect_with(options: ConnectOptions) -> Result<Db>;
    pub fn dialect(&self) -> Dialect;                     // Dialect::{Sqlite, Postgres}; #[non_exhaustive]
    pub fn now(&self) -> Timestamp;                       // the clock, truncated to microseconds
    pub fn replica(&self) -> Replica;                     // read executor; the primary when no replica is configured
    pub fn connected_to(&self, role: Role) -> RoleDb;     // Rails `connected_to(role:)` as a value; not `Primary`
    pub fn scope<F: IntoFuture>(&self, fut: F) -> impl Future<Output = F::Output>; // `self` is the database of statements that name none
    pub async fn acquire(&self) -> Result<Connection>;    // one dedicated connection
    pub async fn begin(&self) -> Result<Transaction<'_>>;
    pub async fn begin_with(&self, options: TxOptions) -> Result<Transaction<'_>>;
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>  // one verb; Er is the block's own error type
        where F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er>, Er: From<Error>;
    pub async fn create_database(url: &str, options: Option<&str>) -> Result<bool>; // `db:create`: false when it existed
    pub async fn drop_database(url: &str) -> Result<bool>;            // `db:drop`: false when there was none
    pub async fn reset_key_sequence<M: Keyed>(&self) -> Result<()>;   // PostgreSQL `setval` to MAX(key); SQLite no-op
    pub async fn transaction_with<F, T, Er>(&self, options: TxOptions, f: F) -> Result<T, Er>
        where F: AsyncFnOnce(&Transaction<'_>) -> Result<T, Er> + Clone, Er: From<Error> + AsDbError;
    pub async fn check_schema<M: Model>(&self) -> Result<Vec<Drift>>;
    pub async fn ping(&self) -> Result<()>;
    pub fn pool_status(&self) -> PoolStatus;              // size, idle, waiting
    pub async fn close(&self);
}

pub trait Executor: Send + Sync { /* sealed */
    fn dialect(&self) -> Dialect;
    fn now(&self) -> Timestamp;
}
pub trait InTransaction: Executor {}                       // sealed
pub trait Transact: Primary { /* transaction(f) on Db, Transaction, Savepoint */ }   // sealed; exported at the crate root
```

| Type | `Executor` | `InTransaction` | Writes through typed API |
|---|---|---|---|
| `Db` | yes; each statement takes a connection from the pool and returns it | no | yes |
| `Connection` | yes; every statement on this connection | no | one-statement writes only |
| `Transaction<'_>` | yes | yes | yes |
| `Savepoint<'_>` | yes | yes | yes |
| `Current` | yes; the executor in scope (`Current::get()`) | no | yes |
| `Replica` | yes | no | **no**: `create`, `update`, `delete`, bulk writes and `raw::execute` require `E: Primary`, which `Replica` does not implement, so a write to a replica is a compile error. A read that changes rows (`INSERT .. RETURNING` as raw SQL) or locks them is `Error::ReadOnly`. |

Every operation in §2–§6 is the same code path for all of them. It takes no executor
argument: awaited, it runs on the executor in scope (the enclosing `db.scope(..)` or
transaction block; in a Loco app a request, job or task has one), and `.on(&e)` names
another. With none in scope it is `Error::Scope`. The scope belongs to the task: a task
started with `tokio::spawn` has none.

```rust
pub struct ConnectOptions { /* private */ }
impl ConnectOptions {
    pub fn new(url: impl Into<String>) -> Self;
    pub fn replica_url(self, url: impl Into<String>) -> Self;
    pub fn max_connections(self, n: u32) -> Self;             // default 10
    pub fn min_connections(self, n: u32) -> Self;
    pub fn acquire_timeout(self, d: Duration) -> Self;        // default 5 s → Error::PoolTimeout, or Error::ConnectionNotEstablished when no connection could be opened (at once when the server refuses or its host is not found; opening the pool waits for it, at least 5 s)
    pub fn idle_timeout(self, d: Option<Duration>) -> Self;
    pub fn max_lifetime(self, d: Option<Duration>) -> Self;
    pub fn statement_timeout(self, d: Option<Duration>) -> Self;   // §7.5; default 30 s; PostgreSQL startup option, SQLite: Unsupported
    pub fn default_isolation(self, level: Isolation) -> Self;      // §7.3
    pub fn lock_timeout(self, d: Option<Duration>) -> Self;        // §7.5; default 5 s
    pub fn statement_cache_capacity(self, n: usize) -> Self;  // per connection, LRU; default 100; 0 = off
    pub fn row_buffer_size(self, n: usize) -> Self;           // SQLite: rows a worker thread may run ahead; default 50
    pub fn test_before_acquire(self, on: bool) -> Self;       // ping a pooled connection before handing it out; default false
    pub fn copy_threshold(self, rows: Option<usize>) -> Self; // PostgreSQL: plain multi-row INSERT of >= rows goes through COPY; default Some(5000)
    pub fn schema_search_path(self, schemas: &[&str]) -> Self;     // PostgreSQL; SQLite: Unsupported at connect
    pub fn journal_mode(self, mode: JournalMode) -> Self;     // SQLite; default Wal for file databases, untouched in memory
    pub fn synchronous(self, mode: Synchronous) -> Self;      // SQLite; default Normal for file databases, untouched in memory
    pub fn pragma(self, name: impl Into<String>, value: impl Into<String>) -> Self; // SQLite; run last on every connection
    pub fn clock(self, clock: impl Clock) -> Self;
}
pub trait Clock: Send + Sync + 'static { fn now(&self) -> Timestamp; }
```

A SQLite file database also gets Rails 8's other pragmas (`mmap_size = 134217728`,
`journal_size_limit = 67108864`, `cache_size = 2000`); `pragma` overrides any of them.
A pooled connection idle for over one second is pinged before use (`test_before_acquire(true)` pings every
acquire). An option only the other dialect has is `Error::Unsupported` at connect. WAL is unsafe on
network filesystems; `-wal`/`-shm` travel with the database file. `db.close()` closes the pool and the replica's. Migrations on PostgreSQL hold a session
advisory lock (§10.4), so two instances migrating at once serialise.

Set on every new connection: PostgreSQL `TimeZone = 'UTC'` (the process zone under
`default_timezone(DefaultTimezone::Local)`), `standard_conforming_strings = on`,
`intervalstyle = iso_8601`, `client_min_messages = warning`; SQLite `PRAGMA foreign_keys = ON`,
`busy_timeout = <lock_timeout>`. `session_variable` and `pragma` are applied after them. `like` is the database's own LIKE, as in Rails
(case-sensitive on PostgreSQL, ASCII case-insensitive on SQLite; no
`case_sensitive_like` pragma). `contains`, `starts_with`, `ends_with` render
`instr`/`strpos` and are case-sensitive on both; `ilike` renders `lower(a) LIKE lower(b)` on SQLite. Timestamps Loco writes come from `Clock`, never from
`now()` in SQL, so a test can fix time and a statement is replayable.

### 7.2 Transactions

```rust
let order = db.transaction(async |_tx| {               // statements in the block run in the transaction
    let order = Order::new().set(Order::customer_id, c.id).create().await?;
    Line::new().set(Line::order_id, order.id).set(Line::sku, "A-1").create().await?;
    Ok::<_, Error>(order)
}).await?;
```

- `Ok` commits, `Err` rolls back and returns the error; a panic or a dropped future
  (cancellation) rolls back before the connection is reused. The connection is never
  returned to the pool inside a transaction.
- `tx.set_rollback_only()` makes the block roll back while still returning its `Ok`
  value (as `raise ActiveRecord::Rollback` ends a Rails block without an error). On the guard
  form, `commit()` then rolls back and returns `Error::RolledBack`; the same holds for a savepoint.
- `after_commit` callbacks registered in a savepoint that is rolled back are
  discarded.
- A commit that fails returns the commit's error; `ConnectionLost { phase: Commit }`
  means the outcome is unknown (§8).
- `begin()` returns a guard for the cases a closure cannot express (a transaction
  held across an `await` on something else, test barriers): `tx.commit().await?`,
  `tx.rollback().await?`; dropping it rolls back. While it is open, a statement of the
  same scope that names no executor fails with `Error::Scope` instead of running on another
  connection: `.on(&tx)` puts it in the transaction, `.on(&db)` outside it.
- A transaction is used through `&Transaction`; statements issued concurrently on one
  transaction (two futures joined) are serialised in the order they are polled.
- An error inside a PostgreSQL transaction aborts it: later statements return
  `Error::TransactionAborted` until rollback. To recover and continue, put the risky
  statement in a savepoint. Loco does not add a savepoint per statement.
- Calling `db.transaction` inside a transaction block on the same `Db` **joins** it, as a
  nested `transaction` does in Rails: no savepoint, no second connection. When the open block
  was begun with `TxOptions::joinable(false)` it opens a savepoint. `tx.transaction(..)` on a
  `Transaction` or `Savepoint` always opens a savepoint (Rails `requires_new: true`). The
  `Transact` trait (`Db`, `Transaction`, `Savepoint`) lets one function do either.
  `loco_orm::transaction(f)` and `transaction_with(options, f)` run a block on the database in scope.
  The surface is two pairs: blocks with `transaction` (generic in the block's error
  type, `Er: From<Error>`; annotate it when nothing else fixes it:
  `db.transaction::<_, _, loco_orm::Error>(..)` or a typed `let`), guards with
  `begin` / `begin_savepoint` (and the named `savepoint`); `Writes<M>` (`Executor + Suits<M::Write>`) is the bound of a helper that
  writes `M` on a pool or a transaction alike; there is no closure `savepoint(f)`.
  `transaction_with(options, f)` takes a `TxOptions` (§7.3).

```rust
impl Transaction<'_> {
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>     // a savepoint block
        where F: AsyncFnOnce(&Savepoint<'_>) -> Result<T, Er>, Er: From<Error>;
    pub async fn begin_savepoint(&self) -> Result<Savepoint<'_>>;
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>>;   // a named savepoint
    pub fn set_rollback_only(&self);
    pub fn after_commit<F: FnOnce() + Send + 'static>(&self, f: F);
    pub fn after_rollback<F: FnOnce() + Send + 'static>(&self, f: F);
    pub async fn commit(self) -> Result<()>;
    pub async fn rollback(self) -> Result<()>;
}
impl Savepoint<'_> {      // the same methods; `commit` is RELEASE, `rollback` is ROLLBACK TO
    pub async fn rollback_to(&self) -> Result<()>;   // ROLLBACK TO SAVEPOINT; the savepoint stays open
    pub async fn release(self) -> Result<()>;        // RELEASE SAVEPOINT (= commit); consumes the guard
}
```

A named savepoint (`tx.savepoint("first")`, Rails `create_savepoint`) is the same guard
under a name the caller chose. The name is a `&'static str` that is a plain identifier
(letters, digits, `_`, at most 63, not starting with a digit or `loco_sp_`); anything else
is `Error::Configuration` before any SQL, because the name is written unquoted.
`Savepoint::savepoint_name()` reports the Rails name of a block savepoint, `active_record_<depth>` from 1, or the name a `savepoint("..")` was given; the SQL sent keeps its own identifier.
`Transaction::state()` / `Transaction::handle()`: `TransactionState` is `Open`, `Committed` or `RolledBack`; the `TransactionHandle` is a cheap clone that keeps reading the end state after `commit` / `rollback` consumed the transaction. A failed commit reads `RolledBack`.

`rollback_to(&self)` undoes the writes since the savepoint opened and keeps it open, so
the block can write again and still `release`. Like Rails' `rollback_to_savepoint` it does not
touch the callbacks: a write it undid still gets its `after_commit` when the transaction
commits. `rollback()` and a failed block do drop them (§6.9). `release(self)` takes
the guard, so releasing twice, which Rails reports as `StatementInvalid`, does not
compile (ui probe `w2b_savepoint_released_twice`).

Savepoints nest to any depth; rolling back level *k* discards levels deeper than
*k*; an `Err` from a savepoint block rolls back that savepoint only and is returned
to the caller, who decides whether the outer transaction continues.

### 7.3 Options and retry

```rust
pub struct TxOptions { /* private */ }
impl TxOptions {
    pub fn new() -> Self;
    pub fn isolation(self, level: Isolation) -> Self;     // ReadUncommitted | ReadCommitted | RepeatableRead | Serializable (closed enum)
    pub fn read_only(self) -> Self;                       // PostgreSQL; writes fail with Error::ReadOnly; SQLite: Unsupported
    pub fn immediate(self) -> Self;                       // take the write lock at BEGIN: SQLite BEGIN IMMEDIATE (already the default); no effect on PostgreSQL
    pub fn deferred(self) -> Self;                        // SQLite: a plain BEGIN, the write lock at the first write; no effect on PostgreSQL
    pub fn joinable(self, joinable: bool) -> Self;        // false: a `transaction` inside opens a savepoint instead of joining
    pub fn deferrable(self) -> Self;                      // PostgreSQL; else Unsupported
    pub fn eager(self) -> Self;                           // BEGIN at once (Rails disable_lazy_transactions!); default of begin/begin_with
    pub fn lazy(self) -> Self;                            // BEGIN with the first statement; default of transaction/transaction_with
    pub fn lock_timeout(self, d: Duration) -> Self;       // PostgreSQL SET LOCAL; SQLite: Unsupported
    pub fn statement_timeout(self, d: Duration) -> Self;  // PostgreSQL SET LOCAL; SQLite: Unsupported
    pub fn retry(self, policy: Retry) -> Self;            // only honoured by transaction_with
}
pub struct Retry { /* private */ }
impl Retry {
    pub fn times(n: u32) -> Self;                         // attempts after the first
    pub fn backoff(self, base: Duration, max: Duration) -> Self;   // full jitter; default 10 ms … 1 s
    pub fn deadline(self, d: Duration) -> Self;           // no new attempt once this much time has passed
}
pub trait AsDbError { fn as_db_error(&self) -> Option<&Error>; }
```

`transaction_with` re-runs **the whole block** in a new transaction when it failed
with an error for which `Error::is_retryable()` is true (§8); the block is therefore
`Clone`, and must not have effects outside the database that it
cannot repeat. Retry never re-runs a single statement, and never retries after an
outcome-unknown error. Isolation on SQLite: a
transaction is serializable, so `isolation(..)` is `Error::TransactionIsolation` (Rails' SQLite
adapter raises `TransactionIsolationError`), except `ReadUncommitted` on a pool with
`shared_cache(true)`; `read_only`, `deferrable` and the timeouts are `Error::Unsupported`.

```rust
impl Transaction<'_> { pub fn isolation(&self) -> Option<Isolation>; pub async fn materialize(&self) -> Result<()>;
    pub async fn transaction_with<F, T, Er>(&self, options: TxOptions, f: F) -> Result<T, Er>; }  // Savepoint the same
impl Savepoint<'_> { pub fn isolation(&self) -> Option<Isolation>; }
impl Db { pub fn default_isolation(&self) -> Option<Isolation>;
    pub fn with_default_isolation(&self, level: Isolation) -> Result<Db>; }          // a handle with a default (Rails pool_transaction_isolation_level)
impl ConnectOptions { pub fn default_isolation(self, level: Isolation) -> Self; }    // PostgreSQL; SQLite: Unsupported at connect
pub async fn with_transaction_isolation_level<F: Future>(level: Isolation, f: F) -> F::Output;  // every pool, for the task (Rails ActiveRecord.with_transaction_isolation_level)
pub fn default_transaction_isolation_level() -> Option<Isolation>;
```

A block inside a transaction (`tx.transaction_with`) accepts `isolation(x)` only when `x` equals the
level the transaction has (`Error::TransactionIsolation` otherwise, Rails' "cannot set transaction isolation
in a nested transaction"), `joinable`, and none of `read_only`, `deferrable`, the timeouts and `retry` (`Error::Configuration`). `tx.isolation()` is the explicit
level, else the handle's default, else `None`; a savepoint answers its transaction's.

A handle that carries a default isolation level (`with_default_isolation`, `ConnectOptions::default_isolation`) runs every
implicit write (a single `INSERT` / `UPDATE` / `DELETE` on the `Db`) in a transaction at that level, as Rails wraps `create!`;
a handle without one sends the bare statement (§12.10). `Db::with_lock(&record, options, |tx, locked| ..)` is
`record.with_lock(isolation:)`: begin with `options`, re-read the row `FOR UPDATE` (`lock_for_share()`: `FOR SHARE`; `lock_nowait()`: `NOWAIT`), run the block.

**Lazy transactions.** `transaction` / `transaction_with` send `BEGIN` (and the `SET LOCAL`s
of the options) with the block's first statement; a block that runs none, a savepoint block
in it, and a block that raises before any statement send nothing. A savepoint block sends its `SAVEPOINT`
with its first statement, and none at all when its parent has written nothing: it restarts the parent
if it rolls back (`ROLLBACK` and `BEGIN` again, or `ROLLBACK TO` the parent's savepoint), as Rails'
`RestartParentTransaction`. `begin()` / `begin_savepoint()` and `TxOptions::eager()` send at once.

### 7.4 Cancellation

Dropping the future of any operation is safe. On PostgreSQL a statement in flight is
**cancelled on the server** (`pg_cancel_backend`) and its connection is **closed**, not
returned (its protocol state is unknown); a transaction block that is dropped is rolled
back. The caller does not wait for any of it. This holds for a query, a stream dropped
halfway, a transaction, a savepoint, and a bulk insert that goes through `COPY`.

- Until the statement has ended, its connection counts towards `max_connections`: the pool
  never has more connections than its limit, and the next caller gets the place as soon as
  it is free.
- A cancel that has no effect is sent again for up to `client_timeout` (5 s without one);
  then the connection is closed anyway.
- All cancels of a pool share one extra connection, opened when there is something to cancel.
- Code that holds the connection itself (`Connection`, `Transaction`) and goes on after it
  dropped a statement keeps the connection: its next statement first waits until the dropped
  one has been cancelled.
- A write that was running may have been applied, as with `ConnectionLost { AutocommitWrite }`.
- Behind a proxy that shares server connections between transactions, the server process of a
  connection is not known, and the cancel may miss. The connection is still closed.

SQLite runs a statement in the process: one that has started runs to its end, and the
connection takes the next statement after it.

After cancellation the pool has the same number of usable connections once it reconnects,
and no session setting, advisory lock or open transaction leaks to the next user of a
connection.

### 7.5 Timeouts

| Setting | PostgreSQL | SQLite | Error |
|---|---|---|---|
| `statement_timeout` | `statement_timeout` (server) | none on the server side | `StatementTimeout` |
| `lock_timeout` | `lock_timeout` | `busy_timeout` | `LockTimeout` (PostgreSQL), `StatementTimeout { by: DatabaseLocked { waited } }` (SQLite) |
| `client_timeout` (off by default) | every round trip | `Error::Unsupported` at connect | `ConnectionLost { phase }` |

Per-transaction values are set with `SET LOCAL` on
PostgreSQL (`TxOptions::lock_timeout` / `statement_timeout`; SQLite: `Error::Unsupported`).
There is no timeout for one query (gap `statement-client-deadline`). After any timeout the pool remains usable.
SQLite `SQLITE_BUSY` (and its subcodes) is `StatementTimeout { by: DatabaseLocked { waited } }`, with the time the statement waited for the lock, as Rails maps `SQLite3::BusyException` (`sqlite3_adapter.rb:739-740`); `SQLITE_LOCKED` stays `LockTimeout` (Rails has no mapping). `StatementTimeout` is not retryable: a caller that retries a busy SQLite write says so.
The client-side deadline
`ConnectOptions::client_timeout(Duration)` bounds each statement round-trip, commit and rollback, and on expiry returns `ConnectionLost { phase }` (the phase says whether the
outcome is unknown; `StatementTimeout { by: Client }` is not used, because a silent peer is a lost connection, not a slow
statement) and discards the connection.

### 7.6 Replicas

`db.replica()` reads the one pool that `replica_url` names, or the primary without it.
There is no automatic read/write splitting: a query goes to the replica when it says
`.on(&db.replica())` or runs in a scope on it. `Registry` (`connects_to`, shards, named roles)
routes by role and shard as Rails' `connected_to` does, and `DatabaseSelector` is Rails' rule
to read from the primary for a while after a write, as a value the caller holds.

### 7.7 Schema check

```rust
pub struct Drift { pub table: String, pub column: Option<String>, pub kind: DriftKind, pub detail: String }
pub enum DriftKind { MissingTable, MissingColumn, ExtraColumn, TypeMismatch, NullabilityMismatch, KeyMismatch, DefaultMismatch }
```

`db.check_schema::<Post>()` compares `Model::COLUMNS` with the live catalog. An extra
nullable or defaulted column is reported and harmless (Loco never selects `*`); every
other kind can make a statement fail or decode wrongly. `cargo loco doctor` runs it for every
model of `Hooks::models`. The columns
named by `Model::CREATED_AT` / `UPDATED_AT` are filled by Loco, so a missing database
default on them is not `DefaultMismatch`. The table is read through `db.schema()` (§10.7);
SQLite's declared types are compared by family.

### 7.8 Instrumentation

```rust
impl Db { pub fn on_statement<F: Fn(&StatementEvent<'_>) + Send + Sync + 'static>(&self, hook: F) }
impl ConnectOptions { pub fn on_statement<F: Fn(&StatementEvent<'_>) + Send + Sync + 'static>(self, hook: F) -> Self }
impl StatementEvent<'_> {
    pub fn sql(&self) -> &str; pub fn binds(&self) -> &[Value]; pub fn dialect(&self) -> Dialect;
    pub fn elapsed(&self) -> Duration; pub fn rows_returned(&self) -> Option<u64>;
    pub fn rows_affected(&self) -> Option<u64>; pub fn error(&self) -> Option<&Error>;
    pub fn is_transaction_control(&self) -> bool;
}
#[non_exhaustive] pub enum Value { Null, Bool, I16, I32, I64, F32, F64, Text, Bytes, Timestamp, NaiveDateTime, Date, Time, Uuid, Decimal, Numeric, Json, Array }
impl Query / Select / Locked { pub fn to_sql_with_binds(&self, d: Dialect) -> Result<(String, Vec<Value>)> }
```

Every statement an executor sends is reported after it finishes, to the hooks of the
`Db` it came from: reads, writes, raw SQL, migration DDL, `ping`, through the pool,
the replica, a `Connection`, a `Transaction` and a `Savepoint`. Not reported: `Query::stream`
on a `Db` or a `Replica`. `BEGIN`,
`COMMIT` and `ROLLBACK` are reported as events with no
binds (a dropped open transaction as `ROLLBACK`); savepoint statements are reported
as sent. Hooks are synchronous, run in registration order, and cannot be removed;
with none registered the cost is one check of a flag per statement. The hook lives in
`exec` (`exec/instrument.rs`); binds are converted from the driver's encoding in
`types` (`Bind::to_value`), so no `sqlx` type is public. A statement whose bind
cannot be encoded is refused before it is sent and not reported. `to_sql_with_binds`
renders without running, and its pair equals what the hook sees for the same query.
Rails: `ActiveSupport::Notifications` `sql.active_record`, which logs type-cast
binds; Loco hands typed values to a closure and has no global subscriber.

**Bulk-write statement names.** `StatementEvent::name()` also answers `Book Insert` (`InsertMany::insert()`, Rails `insert`), `Book Bulk Insert` (`insert_all`), `Book Upsert` (`Model::upsert`) and `Book Bulk Upsert` (`upsert_all`): `StatementKind::{Insert, BulkInsert, Upsert, BulkUpsert}`, the model's `NAME` as the prefix, as Rails' `payload[:name]` in `Book Bulk Insert (0.1ms) INSERT ...`. `run_asts`/`fetch_asts` take the label.

**Quoting under `default_timezone`.** `raw::quoting::quote_with_timezone(&Bind, Dialect, DefaultTimezone)` is `quote` with Rails' `quoted_date` zone: `Local` writes a `Timestamp` as the wall time of the process zone, `Utc` as UTC.

**Typed statement and instantiation events.** `StatementEvent::operation() -> Operation`
(`Select | Insert | Update | Delete | Transaction | Other`, the typed half of Rails' `payload[:name]`),
`is_async()` (the statement ran for a `Query::load_async` handle, Rails `payload[:async]`) and `lock_wait()
-> Option<Duration>` (time spent taking a pooled connection, measured when a hook listens, `None` on a held
connection). `Db::on_instantiation(Fn(&InstantiationEvent))` is `instantiation.active_record`: `model()`
and `record_count()` per non-empty result set (an eager-load JOIN counts every joined row; an empty one publishes nothing, as in Rails). `Model::counter_cache_columns()` lists the count columns the model's active `has_many(.., counter_cache = col)` keep (Rails `counter_cache_column?`). `Statement::asynchronous` is set by the executor a `load_async` handle runs on (a wrapper value,
like the `no_touching` guards): nothing is ambient.

**Transaction, explain and deprecation events.** `Db::on_transaction(Fn(&TransactionEvent))`
reports `Started { id, kind }` when a transaction or savepoint materializes (its first statement) and
`Finished { id, kind, outcome: Commit | Rollback | Restart | Incomplete }` when it ends, before its
`after_commit` / `after_rollback` callbacks; a block that sent nothing reports nothing.
`ExplainRegistry` (`Db::collect_explainable`) keeps the `(sql, binds)` of explainable statements while
started. `#[has_many(.., deprecated)]` (any relation kind) reports each use as an `AssociationUse` to
`Db::on_deprecated_association`, or fails it with `Error::DeprecatedAssociation`, per
`Db::set_deprecated_associations(DeprecatedAssociations { mode: Warn | Raise | Notify, backtrace })`.
`assoc(Rel).build_on(new, &db)` (has_one, belongs_to) is `build` that first reports `MethodKind::Build` (`build_<name>`).
A through preload reads hop by hop in include order: one owner binds `= ?`, a polymorphic link tests its type column on the table it reads, the relation's `annotate` rides every stage, and the middle table is read as `t.*` (keys by column name, `Node::TableStar`); the second hop is skipped when the first is empty.
`StatementEvent::transaction() -> Option<u64>` (Rails `payload[:transaction]`) is the `id` of the
`Started` event of the innermost open block (a savepoint that restarted its parent reports the parent's id),
`None` outside a transaction; it is filled only while an `on_transaction` hook is registered.
`Query::scoping() -> Scoped` is `relation.scoping { }` as a value: `all()`, `unscoped()`, `scoping(inner)`.

### 7.9 Query cache

```rust
pub struct Cached<'a, E> { /* the executor, shared cache state, enabled, dirties */ }
impl Db { pub fn query_cache(&self) -> Cached<'_, Db>; }    // sized by ConnectOptions::query_cache(QueryCacheSetting)
trait Executor { fn cached<F, T>(&self, f: F) -> impl Future<Output = T>
    where F: AsyncFnOnce(&Cached<'_, Self>) -> T }
impl<'a, E: Executor> Cached<'a, E> {
    pub fn new(inner: &'a E) -> Self;                       // DEFAULT_CAPACITY = 100
    pub fn with_capacity(inner: &'a E, capacity: usize) -> Self;
    pub async fn cached / uncached / uncached_clean<F, T>(&self, f: F) -> T;
    pub fn clear(&self); pub fn finish(self) -> CacheStats;
    pub fn stats(&self) -> CacheStats; pub fn len(&self) -> usize; pub fn is_enabled(&self) -> bool;
    pub fn on_hit<F: Fn(&CacheHit<'_>) + Send + Sync + 'static>(&self, hook: F);
    pub fn inner(&self) -> &E;
}
pub struct CacheStats { pub hits: u64, pub misses: u64, pub clears: u64, pub size: usize }
impl CacheHit<'_> { pub fn sql(&self) -> &str; pub fn binds(&self) -> Vec<Value>; pub fn in_transaction(&self) -> bool }
impl Query { pub fn skip_query_cache(self) -> Self; pub fn skips_query_cache(&self) -> bool }
```

`Cached` is an executor over another executor (`Primary`, `InTransaction` and `Transact` when
the inner one is). A plain read through it (`SELECT`, `WITH`, `VALUES`) is remembered by its
rendered SQL and binds; a repeat is answered from memory, sends nothing and is reported to
`on_hit`. Anything else that goes through it (an `INSERT .. RETURNING`, an `UPDATE`, `DELETE`,
DDL, raw `execute`) empties the cache *before* it is sent, and so does a transaction block
opened on it that ends in `Err`. A locking read (`FOR UPDATE`, `FOR SHARE`) is neither answered
from the cache nor stored, and does not empty it. A failed read is not stored; a read that
began before a clear is not stored. The oldest-unused statement goes when `capacity` is
exceeded (Rails' LRU `Store`). `uncached` runs a block whose reads are not cached but whose
writes still empty the cache (`uncached(dirties: true)`); `uncached_clean` leaves it alone
(`dirties: false`); `cached` inside turns caching back on. `Query::skip_query_cache()` bypasses
the cache for that query and for the relations it preloads. The cache lives in the `Cached`
value and its views; inside a `cached` block it is the executor in scope, so a statement that names
none goes through it. A statement sent with `.on(..)` to the inner executor or
another connection neither reads nor empties it (call `clear`). A write through a `Cached` empties the
others over its pool, and those of the blocks the task is in over any pool; a `reload` empties it too.
Rails: `ActiveRecord::Base.cache { }`, `uncached`, `skip_query_cache!`, and the `query_cache:` key of
`database.yml` (`QueryCacheSetting`).

---

### 7.10 Query logs, the statement cache and index-aware uniqueness

- **Query logs** (`loco_orm::query_logs`): `db.set_query_logs(QueryLogs)` / `clear_query_logs()` /
  `ConnectOptions::query_logs(..)` configure a pool; `QueryLogs { tags, format: TagFormat::{Legacy |
  SqlCommenter}, prepend, cache, application }`. `Tag` is a closed enum (`Application`, `Controller`,
  `Action`, `Job`) plus typed custom tags (`Tag::fixed | call | from_context | context`, each named by a
  `TagName` constant). Tags sort by name, a `None` value drops the tag, an empty comment is not written,
  and the text is Rails' `escape_sql_comment` (`escape_comment`). The context (`QueryContext`: controller
  and action, or job, plus typed values) is carried by a handle: `db.with_query_context(ctx) -> Db`; a
  transaction, connection or replica from it keeps it. A dedicated `Connection` names itself in the context
  (`QueryContext::connection() -> Option<ConnectionId>`, `Connection::id()`; Rails `context[:connection]`) unless the
  context already names one (`with_connection`). No thread-local state. Transaction control
  (`BEGIN`, `COMMIT`, `ROLLBACK` and the savepoint statements) carries the comment, as in Rails.
- **annotate** is written at the end of a select's clauses, before `ORDER BY`, and at the end of
  `update_all` / `delete_all`; Rails' sanitiser strips a note's own delimiters and spaces apart `*/` and
  `/*` (`escape_comment` is the one implementation).
- **Statement cache** (`loco_orm::statement_cache::StatementCache<M, (A, ..)>`): the query is built once
  with typed `Param` slots (`String`, `i16`/`i32`/`i64`, `Uuid`, `Id`), rendered once per dialect, and
  `execute(args).on(&db)` sends the shared text with the caller's values (`renders()` counts renders). A
  slot the query does not use is `Error::Configuration`.
- **Index-aware `unique`**: a stored record whose column and scope did not change and are not `NULL` is
  not queried only when a unique, non-partial, non-expression index over a subset of those columns exists
  (schema reflection, §10.7, read once per pool, forgotten by `db.clear_schema_cache()`). `conditions`,
  `case_insensitive` and `case_sensitive` always query. The read is `Statement::internal`: not reported to
  `on_statement`, as Rails' `SCHEMA` statements are left out of query counts; query logs still comment it (Rails does). A migration run clears the schema cache after each migration.

## 8. Errors

`Error` is `Clone`. `is_not_found()`, `is_unique_violation()` and `validation()` answer the
common branches. `ErrorKind::code()` is Rails' error type as a stable name (`blank`,
`present`, `too_short`, `too_long`, `wrong_length`, `greater_than_or_equal_to`,
`less_than_or_equal_to`, `inclusion`, `exclusion`, `invalid`, `taken`, `custom`, ..);
`ValidationErrors::details()` lists `(name, kind, message)` and `has_kind(column, &kind)`
asks Rails' `errors.added?`. The seam files each 422 entry's `code` from `code()`.

```rust
pub type Result<T, E = Error> = std::result::Result<T, E>;

#[non_exhaustive]
pub enum Error {
    // -- the row
    NotFound { model: &'static str, lookup: Option<Box<KeyLookup>> },
    MultipleRows { model: &'static str },
    Stale { model: &'static str, key: String, action: &'static str },   // action: update | destroy | touch
    StrictLoading { model: &'static str, association: &'static str, target: &'static str },
    Validation(ValidationErrors),                    // a `strict` rule: StrictValidation, StrictCustom
    Decode { model: &'static str, column: String, message: String },
    // -- what a hook or a guard refused
    Aborted { model: &'static str, operation: Op },  // also ReplaceNotSaved, HasOneNotSaved, OwnerNotSaved, NotDestroyed
    Suppressed { model: &'static str },
    DeleteRestricted { relation: &'static str },
    ReadonlyAttribute { model: &'static str, name: String },
    // -- constraints
    UniqueViolation(Violation),
    ForeignKeyViolation(Violation),
    NotNullViolation(Violation),
    CheckViolation(Violation),
    ExclusionViolation(Violation),
    ValueOutOfRange { column: Option<String>, message: String },
    ValueTooLong { column: Option<String>, message: String },
    InvalidText { message: String },
    UnstorableValue { column: Option<String>, message: String },
    // -- concurrency and time
    Deadlock,
    SerializationFailure,
    LockTimeout,
    StatementTimeout { by: TimeoutSource },          // Server | DatabaseLocked { waited }; Client is not raised today
    TransactionAborted,
    TransactionIsolation(&'static str),
    PreparedStatementCacheExpired(DatabaseError),    // a migration changed the table under an open transaction
    ReadOnly { sql: String },
    RolledBack,                                      // commit() after set_rollback_only
    UnfilteredWrite { operation: &'static str },     // delete_all/update_all with no filter and no all_rows()
    // -- connection and pool
    ConnectionLost { phase: Phase },
    ConnectionNotEstablished(Box<ConnectFailure>),   // reason, host, port, database, message; never the password
    NoDatabase { name: String, server: String },     // `Db::connect` to a database that does not exist
    PoolTimeout { timeout: Duration, waited: Duration },
    PoolClosed,
    Configuration(String),
    Scope(ScopeError),                               // a statement with no database to run on (§7.1)
    Io { path: String, kind: std::io::ErrorKind, message: String },
    // -- capability
    Unsupported { feature: &'static str, dialect: Dialect },
    // -- migrations
    Irreversible { version: i64, operation: String, reason: Option<&'static str> },
    MigrationLocked,
    MigrationDirty { version: i64, completed_operations: u32 },
    PendingMigrations { versions: Vec<i64>, names: Vec<String> },
    UnknownMigrationVersion { version: i64 },
    // -- of an application's own: `Error::other(e)`
    Other(Arc<dyn std::error::Error + Send + Sync>),
    // .. and variants for one feature each: see the rustdoc of `Error`
    // -- anything else the database said
    Database(DatabaseError),
}
pub struct Violation { pub constraint: Option<String>, pub table: Option<String>, pub column: Option<String>, pub message: String }
pub struct DatabaseError { pub code: Option<String>, pub message: String, pub dialect: Dialect, pub statement: Option<Arc<str>>, pub connection_pool: Option<u64> }
pub enum Phase { BeforeSend, InTransaction, AutocommitWrite, Commit }

impl Error {
    pub fn is_retryable(&self) -> bool;
    pub fn outcome_unknown(&self) -> bool;       // ConnectionLost { AutocommitWrite | Commit }
    pub fn constraint(&self) -> Option<&str>;
    pub fn label(&self) -> &'static str;         // "not_found", "unique_violation", … stable error labels
}
```

`Error: std::error::Error + Send + Sync + 'static`. One enum for the whole crate; no
operation has a second error type (a transaction block may answer its own, `Er: From<Error>`).
Where Rails has a pair, `save` and `save!`, a write is one method that returns `Result`; a finder that
answers `Option` has an `_or_fail` twin where Rails has a bang (`first_or_fail` is `first!`).

| Variant | PostgreSQL | SQLite | retryable |
|---|---|---|---|
| `UniqueViolation` | 23505 | 1555, 2067 | no |
| `ForeignKeyViolation` | 23503 | 787, 1811 | no |
| `NotNullViolation` | 23502 | 1299 | no |
| `CheckViolation` | 23514 | 275 | no |
| `ExclusionViolation` | 23P01 | — | no |
| `StrictLoading { model, association, target }` | — | — (raised client-side, label `strict_loading`, before any statement) | no |
| `ValueOutOfRange` | 22003; 22008 in a write; client check of a `decimal(p, s)` field | client check of a `decimal(p, s)` field; an expression whose result does not fit an `i16` or `i32` column | no |
| `ValueTooLong` | 22001 | — (SQLite does not enforce a length) | no |
| `InvalidText` | 22021, 22P05 (a NUL in a text or JSON value that names no column) | — (stored) | no |
| `UnstorableValue` | client check (a leap second, a NUL in an array, JSON too deep); 22021, 22P05 in a write | client check (a decimal that would not read back equal, §9.2; a JSON number past 64 bits; JSON too deep) | no |
| `Deadlock` | 40P01 | — | yes |
| `SerializationFailure` | 40001 | — | yes |
| `LockTimeout` | 55P03 | 6 (LOCKED), 262, 518 | yes |
| `StatementTimeout` | 57014 | 5 (BUSY), 261, 517, 773 (Rails `sqlite3_adapter.rb:739`) | no |
| `TransactionAborted` | 25P02 | — | no (roll back, then the cause decides) |
| `ReadOnly` | 25006; the `preventing_writes` guards | the `preventing_writes` guards; 8 (READONLY) is `Database`, as Rails raises a plain `StatementInvalid` | no |
| `ConnectionLost` | 08xxx, 57P01–03, I/O errors | I/O errors on the file | `BeforeSend`, `InTransaction`: yes; `AutocommitWrite`, `Commit`: no |
| `ConnectionNotEstablished` | no new connection: refused, unreachable, login cut, no answer in time, login refused (28xxx), no such database (3D000), TLS, too many clients (53300), server starting (57P03) | — | refused, unreachable, login cut, no answer, too many clients, starting: yes; the others: no |
| `PoolTimeout` | client: every connection was in use | client | yes |
| `PoolClosed` | client | client | no |
| `PreparedStatementCacheExpired` | 0A000 of a stale plan, in a transaction | — | yes |

`Violation.constraint` is filled from the server's field on PostgreSQL and parsed
from the message on SQLite (`UNIQUE constraint failed: posts.slug` gives table and
column but no constraint name). Applications match on the variant, and on
`constraint()` only where the dialect provides it.

Note: ActiveRecord reports SQLite busy as a statement timeout and PostgreSQL
57014 as `QueryCanceled`; Loco's mapping above is by cause, the same on both dialects.

---

## 9. Type and read policies

### 9.1 Time

- A `Timestamp` is an instant in UTC with microsecond precision. Values are truncated
  (not rounded) to microseconds when bound, so what is written is what is read.
- Reads never consult the process time zone or the session time zone: PostgreSQL
  sessions are pinned to UTC; a `timestamp without time zone` column read into
  `Timestamp` is interpreted as UTC; SQLite text is parsed as UTC, accepting
  `YYYY-MM-DD HH:MM:SS[.f{1,9}]`, the same with `T`, a bare date (midnight), and RFC 3339 with
  any offset, which is converted to UTC. A pool opened with
  `default_timezone(DefaultTimezone::Local)` stores and reads the process zone's wall time instead (Rails
  `ActiveRecord.default_timezone = :local`).
- SQLite writes Rails' form: `YYYY-MM-DD HH:MM:SS`, with `.ffffff` only when the value has
  microseconds. Text order is time order. A `Time` is `2000-01-01 HH:MM:SS[.ffffff]`.
- A plain `Timestamp` field is UTC. A zone-aware column is a type: `Attr<ZonedAttr>` and
  `Attr<ZonedTimeAttr>` show the value in `Time.zone` (`loco_orm::zone`, §12 row 20).
- `Date` and `Time` are zone-less. `date(expr)` is the UTC date.

### 9.2 Decimal

`Decimal` is exact (`rust_decimal`, 28 significant digits). Values never pass through `f64` on
PostgreSQL. A `#[column(decimal(p, s))]` field rounds a value to scale `s` when it is assigned,
half away from zero, as Rails' decimal type does; one with more than `p - s` digits before the
point is `Error::ValueOutOfRange` on both databases.

SQLite has no exact decimal. The column is declared `decimal(p,s)` (NUMERIC
affinity); a whole number that fits 64 bits is stored as INTEGER, any other value as REAL. A value that
would not read back equal (more than 15 to 16 significant digits) is
`Error::UnstorableValue` before the write. A REAL is read through its shortest text, cut to 16
significant digits (Ruby's `Float#to_d`), and a `decimal(p, s)` field is rounded to its scale.
Equality and ordering in SQL are numeric; `sum`/`avg` in SQL are binary floating point on
SQLite. Applications that need exact money sums on SQLite sum in Rust, or store cents in an integer.

### 9.3 `char(n)`

Rule: **a `#[column(char = n)]` field holds its content without trailing spaces, and the
database holds it padded to `n`, on both dialects.** A plain `String` field over a `char(n)`
column does nothing special: it reads what the driver returns, as in Rails (padded on
PostgreSQL, as stored on SQLite).

With the attribute:

- Read: trailing spaces (U+0020 only) are removed.
- Write: the value is padded with spaces to `n` characters. One longer than `n` is sent as it
  is: PostgreSQL answers `ValueTooLong`, SQLite stores it.
- Compare (`eq`, `ne`, `in_list`, ranges, `find`): the value is padded, so a lookup of `ACME`
  finds the row a legacy writer stored as `ACME    `, through the plain index on the column.
- `like`, `length` and raw SQL see the stored text; `rtrim(col)` is the expression without the
  padding.

### 9.4 JSON

`Json<T>` serialises with `serde_json`. `Option<Json<T>>`: `None` is SQL `NULL`;
`Some(Json(Value::Null))` is the JSON literal `null`; the two are written and read
distinctly on both dialects and can be told apart in SQL (`is_null()` versus
`Compare::eq` on the document). Integers up to 64 bits
round-trip exactly (`serde_json` keeps `i64`/`u64`); other numbers are `f64`. Object
key order is not preserved in a PostgreSQL `jsonb` column (`t.jsonb`); do not compare JSON as text.
A document that does not deserialise into `T` is `Error::Decode`. The path readers of `JsonPath`
render `jsonb_extract_path` with a cast on PostgreSQL and `json_extract` on SQLite.
They are strict about the JSON type: `number_at(&[..])` (an `f64`) is
SQL `NULL` unless the value is a JSON number, `bool_at` unless it is a JSON boolean, `text_at`
unless it is a string (PostgreSQL `jsonb_typeof`, SQLite `json_type` guard the cast), so the string `"42"`
never equals the number `42`.

### 9.5 Text, bytes, booleans, UUIDs, floats

- Strings are compared by the column's collation; Loco never lowercases or
  normalises (NFC/NFD are different strings). `lower`/`upper` are the database's.
  An empty string is not `NULL` and is never turned into one.
- `Vec<u8>` round-trips every byte value; empty is not `NULL`.
- SQLite booleans are 0/1; any other stored integer reads as `true`.
- `Uuid` on SQLite is 36-character lowercase text; uppercase input text is accepted
  on read.
- `f32`/`f64` round-trip bit-exactly for finite values including `-0.0`. Infinities are stored on
  both databases and `NaN` on PostgreSQL; SQLite would store `NaN` as `NULL`, so a write of one is
  `Error::NotNullViolation` there, in a nullable column too.

### 9.6 Integer width on SQLite

SQLite stores any 64-bit integer in any integer column and text of any length in a `varchar(n)`.
The migration DSL adds no `CHECK` for either, as in Rails (`#[validate(length(maximum = n))]`
checks a length on both databases). The field's Rust type bounds a value; an `update` whose
expression (`Book::copies + 1`) gives a result that does not fit an `i16` or `i32` column is
`ValueOutOfRange` on SQLite too, and the row is unchanged. Not checked on SQLite: raw SQL, and an `i32` counter moved by
less than 65,536 (it keeps Rails' SQL).
A value read from a column that does not fit the field's Rust type is `Error::Decode`.

---

## 10. Migrations

Loco's own module; no `sea-orm-migration`, no `sea-schema`, no CLI crate, no separate
migration crate.

### 10.1 Files

```
src/migrations/
  mod.rs                                   loco_orm::migrations![ m20261202_101500_create_posts, … ];
  m20261202_101500_create_posts.rs
```

`migrations!` declares the modules and defines `pub fn all() -> Migrations`; the
version (`20261202101500`, an `i64`) is parsed from the module name at compile time,
and two modules with one version are a compile error. `cargo loco generate
migration` writes the file, adds it to the list and edits the model struct.

```rust
use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.references("author_id", "users").foreign_key(true).on_delete(OnDelete::Cascade);
            t.string("title").limit(200);
            t.text("body").null();
            t.integer("votes").default(0);
            t.timestamps();
            t.index(["author_id", "created_at"]);
        });
    }
}
```

A `binary` or `text` column accepts `limit(n)` and ignores it; on PostgreSQL `n` above 1 GB - 1 byte is refused (Rails `type_to_sql(:binary, limit:)`).

```rust
pub trait Change: Send + Sync + 'static {
    fn change(&self, s: &mut Schema) {}                    // reversible description
    fn up(&self, s: &mut Schema) { self.change(s) }
    fn down(&self, s: &mut Schema) { s.revert(|s| self.change(s)) }
    fn transactional(&self) -> bool { true }
}
```

`Schema` records operations; nothing touches the database while `change` runs, so a
migration is checkable (`Migrations::check_reversible()`) and renderable
(`Migrator::plan`) without one; a `column_exists` in it answers `false` then. Names are strings here, on purpose:
a migration is a frozen record of a past schema and must keep compiling after the
model it once described has changed or gone. The DSL names no model (§1.3); a data step
(`s.run`) may use one.

### 10.2 Operations

| Operation | Inverse |
|---|---|
| `create_table(name, \|t\| …)` | `drop_table` |
| `create_join_table(a, b, \|t\| …)` / `drop_join_table(a, b, \|t\| …)` | each other; `join_table(a, b).table_name(n).columns(\|c\| …)` then `.create(\|t\| …)` / `.drop(\|t\| …)` sets the name and the two key columns (null, default, key type). The default name is Rails': the sorted names joined by `_`, a shared prefix written once (`audio_artists` + `audio_musics` → `audio_artists_musics`); the keys are `<singular>_id bigint NOT NULL`, unindexed |
| `drop_table(name)` | none → `Irreversible`; `drop_table_with(name, \|t\| …)` is reversible |
| `rename_table(from, to)` | swapped |
| `add_column(table, name, \|c\| …)` | `remove_column` |
| `remove_column(table, name)` | none; `remove_column_with(table, name, \|c\| …)` is reversible |
| `rename_column(table, from, to)` | swapped |
| `change_column(table, name, \|c\| …)` | none; `.from(\|c\| …)` makes it reversible |
| `change_column_null(table, name, nullable)` | opposite; `.backfill(value)` fills NULLs before `NOT NULL` |
| `change_column_default(table, name, from, to)` | swapped |
| `change_column_default_to(table, name, to)` | none (Rails' one-value form) |
| `add_index(table, cols)` / `remove_index(table, cols)` | each other (remove needs the same definition) |
| `add_foreign_key(table, ref_table)` / `remove_foreign_key(..)` | each other (columns inferred, `.column(..)` / `.primary_key(..)` to name them, §10.3) |
| `add_reference(table, name, ref_table)` / `remove_reference(..)` | each other (column + index + foreign key) |
| `add_morph(table, name, \|r\| …)` / `remove_morph(..)` | each other (`<name>_type` string + `<name>_id` + index on both; `r.uuid()` / `r.string()` key, `r.null()`, `r.type_default(v)`, `r.index(false)`, `r.index_with(\|i\| ..)`) — Rails `add_reference polymorphic: true` |
| `add_timestamps(table)` / `remove_timestamps(table)` | each other (`created_at` + `updated_at`, `datetime NOT NULL`); `_with(table, \|c\| …)` applies the closure to both columns |
| `add_check_constraint(table, name, sql)` / `remove_check_constraint(table, name, sql)` | each other; `remove_check_constraint_if_exists(..)` skips a missing one |
| `create_enum(name, values)` / `drop_enum(name, values)` | each other |
| `add_enum_value(name, value)`; `add_enum_value_with(name, value, \|v\| …)` takes `before`, `after` and `if_not_exists` | none (PostgreSQL cannot remove one) |
| `create_view(name, sql)` / `drop_view(name, sql)` | each other |
| `execute(sql)` | none; `execute_with_down(up_sql, down_sql)` is reversible |
| `run(\|db\| ..)`: an async data step in Rust, given the migration's own `&Connection` inside its transaction | none; `run_with_down(up, down)` is reversible |
| `on(Dialect, \|s\| …)` | the block's inverse; for the rare dialect-specific step |
| `reversible(\|dir\| { dir.up(\|s\| …); dir.down(\|s\| …) })` | the two blocks swapped; one operation (`RecordedOp::Reversible { up, down }`) |
| `up_only(\|s\| …)` | nothing (a data backfill that runs going up only) |
| `revert(\|s\| …)` | the block itself; nests |
| `revert_migration(&m)` | `m`'s `up`; records `m`'s `down`, one operation each when they all invert, else one `Reversible` of `m.down` and `m.up` |

Running `down` on a migration with a non-invertible operation fails **before any
statement** with `Error::Irreversible { version, operation, reason }`. `reason` says what would
give the operation an inverse, when something does. `operation` is the
operation's description (`drop_table tags`, `remove_column tags.label`); the same
descriptions are listed by `Schema::operations()` and `Migrations::operations(version,
direction)`, and `change_table` records each of its calls as its own operation.
A migration that defines only `up` has an irreversible `down`.

`Schema::recorded() -> Vec<RecordedOp>` and `Migrations::recorded(version,
direction) -> Result<Vec<RecordedOp>>` list the same operations with their arguments
(Rails `CommandRecorder#commands`). `RecordedOp` is `#[non_exhaustive]`, one
variant per row of the table above (`RenameTable { from, to }`,
`AddIndex(IndexSpec)`, `AddReference(ReferenceSpec)`, `ChangeNull { table, column,
null, backfill }`, …) plus `Irreversible(Box<RecordedOp>)` for an operation recorded
inside `revert` that has no inverse and `UpOnly` for a migration with only `up`;
`reversible` is `Reversible { up, down }` and `up_only` is `UpOnlyBlock(ops)`. A block
is one operation whose steps are its up block's: an operation with no inverse in the
up block fails it going up, one in the down block going down, and `on(..)` inside a
block is `Error::Configuration` (put the block inside `on`). The
arguments are plain data (`TableSpec`, `ColumnSpec` with a `ColumnType`, `IndexSpec`,
`ForeignKeySpec`, `CheckSpec`) and carry the builder options: `IndexSpec::if_exists`,
`ForeignKeySpec::{deferrable, initially_immediate, validate, if_exists}`;
`RecordedOp::verb()` is the description's first word.
It returns a `Vec`, not a slice, because builders are resolved when it is called.

`change_table` also takes `t.change(name, |c| …)` (with `.from`), `t.change_default(name,
from, to)` and `t.change_null(name, nullable)` (with `.backfill`), recorded as the
`change_column`, `change_column_default` and `change_column_null` rows; in `create_table`
they are `Error::Configuration`. A `change_column_null(.., true).backfill(v)` fills NULLs with
`v` when it is reverted (Rails `change_column_null(t, c, true, v)`). Rails' irreversible
`change_column_default(t, c, v)` is `change_column_default_to(t, c, v)` (`t.change_default_to(c, v)`).

### 10.3 Columns, indexes, constraints

Table builder `t`: `id()` (`bigint` identity primary key), `uuid_id()`,
`primary_key([cols])` (composite), `timestamps()` (a builder: `.null()`,
`.precision(n)`), `soft_delete()`, `lock_version()`, `references(name, table)`,
`morph(name)` (`<name>_type` + `<name>_id` + an index named
`index_<table>_on_<name>`; a builder: `.null()`, `.default(v)` for the type column,
`.key(|c| …)` / `.uuid()` for the id column's type, `.index(false)`, `.index_with(|i| …)`),
`index(cols)` (`.unique()` for a unique one), `unique(cols)` (a unique index), `check_constraint(name, sql)`,
`foreign_key(table)` (`.column(..)` / `.primary_key(..)`), and one method per logical type: `boolean`,
`small_integer`, `integer`, `bigint`, `float`, `double`, `decimal(name, p, s)`,
`decimal_unbounded(name)` (PostgreSQL `numeric`, SQLite `decimal`: no precision or
scale), `string`, `char(name, n)`, `text`, `binary`, `date`, `time`, `timestamp`,
`datetime` (zone-less), `uuid`, `json`, `jsonb`, `enum_text(name, values)`, `enum_int(name,
values)`, `enum_native(name, type_name)`, `array(name, element)`, and the PostgreSQL types (`int4range`, `hstore`,
`tsvector`, `serial`, ..). Inside
`change_table` the same builder also removes: `remove(name)`, `remove_index(cols)`,
`remove_foreign_key(table)` (`.column(..)`),
`remove_check_constraint(name, sql)`, `remove_morph(name)` (each given the definition it
removes, so the removal reverses). A column defined twice in one `create_table`,
the primary key included, is `Error::Configuration` before any SQL (Rails
`ArgumentError`).

Column modifiers: `null()` (columns are **NOT NULL by default**), `default(value)`,
`default_sql(expr)`, `limit(n)`, `precision(n)`, `unique()`, `index()`,
`primary_key()`, `collation(Collation)`, `check(sql)`, `comment(text)`,
`generated(sql)` (stored), `virtual_as(sql)`, `identity()`; and for `change_column` `not_null()` and `no_default()`,
because it keeps the nullability and default it is not given on PostgreSQL, as in Rails. Rails: columns are nullable unless `null: false`; Loco
inverts the default because the model's `Option<T>` is the exception, not the rule.

`precision(n)` is the fractional-second digits of a `timestamp`, `datetime` or
`time` column (on another type: `Error::Configuration`). The default is six, as in
Rails: PostgreSQL `timestamp(6)`, SQLite declared type `datetime(6)` (SQLite stores
what it is given; the declared type is what Rails declares), except a SQLite `time`, which is declared without digits. `precision(None)`
writes no precision (Rails `precision: nil`); `datetime(..).precision(None)` is
PostgreSQL's plain `timestamp without time zone`, Rails' `:timestamp`.

Index builder: `unique()`, `name(n)`, `where_(sql)` (partial index — both dialects),
`expression(sql)` (for example `lower(email)`), `nulls_not_distinct()` (PostgreSQL
15; SQLite `Unsupported`), `concurrently()` (PostgreSQL; forces a non-transactional
migration; ignored on SQLite), `using(method)`, `desc(col)` (that column `DESC`, both
dialects; Rails `order:`) and `length(col, n)` (Rails `length:`: recorded, never
rendered, because Rails applies it on MySQL only and ignores it on PostgreSQL and
SQLite). `desc`/`length` naming a column outside the index is
`Error::Configuration`.

Reference/foreign-key builder: `on_delete(OnDelete)`, `on_update(OnDelete)` with
`Restrict | Cascade | SetNull | NoAction | SetDefault`, `deferrable()` (`DEFERRABLE INITIALLY DEFERRED`),
`deferrable_immediate()` (`DEFERRABLE INITIALLY IMMEDIATE`), both on both dialects
(SQLite writes them in the table's foreign key clause), `name(n)`, `null()`,
`index(false)`, `index_with(|i| …)` (the index builder's options), `primary_key(column)`,
`foreign_key(true)` (references only: without it the column and its index, no
constraint, as Rails). Foreign keys only: `validate(false)` (PostgreSQL `NOT VALID`; SQLite
has no such state and ignores it, as Rails does), `if_not_exists()` (adding) and
`if_exists()` (removing).

`add_foreign_key(table, ref_table)` infers the columns as Rails does:
`<ref_table, singular>_id` referencing `id`. `.column(cols)` and
`.primary_key(cols)` replace either side; with only `primary_key([a, b])` each
referencing column is `<ref_table, singular>_<key column>` (a composite key). A
different number of columns on the two sides is `Error::Configuration`.
`remove_foreign_key(table, ref_table)` removes the key on the inferred columns,
and when the table has none on them, its first key to `ref_table`; every option it is given must
match the key it removes (`remove_index` and `remove_unique_constraint` compare the columns and the
name, `unique`, `include`, `nulls_not_distinct` and `deferrable` when given).

Existence is decided from the migrations: the catalog
built by replaying the earlier migrations says whether the table has the index,
foreign key or check. A table they did not make, or that `execute()` changed, is read from the
database. Removing one it does not have is `Error::Configuration`
(Rails `ArgumentError`) unless the operation says `if_exists()`
(`remove_check_constraint_if_exists` for a check), which then does nothing; `add_index(..)
.if_not_exists()` and `add_foreign_key(..).if_not_exists()` do nothing when it is
already there. The inverse of a conditional operation that did nothing does
nothing: going down does not create the index `remove_index(..).if_exists()` did
not find, nor remove the one `add_index(..).if_not_exists()` found. An operation on a table that is not there is
`Error::Database` on both dialects (Rails `StatementInvalid`).
`references` / `add_reference` add no foreign key unless `.foreign_key(true)`, as Rails
(`ReferenceDefinition` `foreign_key: false`, schema_definitions.rb:207).

`Collation`: `Binary` (PostgreSQL `"C"`, SQLite `BINARY`), `NoCase` (SQLite
`NOCASE`; PostgreSQL `Unsupported` — use an expression index on `lower(col)`),
`Named(String)` (passed through, quoted). Collation is per column; equality, ordering
and unique keys follow it. The writer emits the column form directly (`render/ddl.rs`).

Enums (cms §8): `enum_text` is `varchar` + `CHECK (col IN (…))` on both;
`enum_int` is `smallint` + `CHECK`; `enum_native` is a PostgreSQL `CREATE TYPE … AS
ENUM` (created with `create_enum`) and on SQLite the same `varchar` + `CHECK` as
`enum_text`, so one migration serves both.

Default names. An index, unique or not, is named as Rails names it:
`index_<table>_on_<a>_and_<b>` (an expression index: the expression's words), and
when that is over 62 bytes, `idx_on_<a>_<b>` cut to 51 bytes plus `_` and the first
ten hex digits of the SHA-256 of the long name. A polymorphic reference's index is
`index_<table>_on_<name>`. Foreign keys are
`fk_rails_` and ten hex digits of the SHA-256 of `<table>_<columns joined by _and_>_fk`, and keep that name
through renames; a check keeps the name it is given, and one with an empty name is `chk_rails_<hash>`. `rename_column` and `rename_table` rename the indexes whose name was
derived from the columns (`ALTER INDEX … RENAME TO`; SQLite recreates the index); a name given with
`name(n)` is kept.

Identifier limit: 63 bytes on PostgreSQL and 64 on SQLite (Rails'
`max_identifier_length` for each), `loco_orm::migrate::identifier_limit(dialect)`.
A table, column or explicit index name over it is `Error::Configuration` before
any SQL. A schema-qualified table name (`public.posts`) is quoted part by part.

### 10.4 The runner

```rust
pub struct Migrator<'a> { /* private */ }
impl<'a> Migrator<'a> {
    pub fn new(db: &'a Db, migrations: Migrations) -> Self;
    pub fn lock_timeout(self, d: Duration) -> Self;            // default 60 s → Error::MigrationLocked
    pub async fn up(&self) -> Result<Vec<Applied>>;            // every pending migration, ascending
    pub async fn up_to(&self, version: i64) -> Result<Vec<Applied>>;
    pub async fn down(&self, steps: u32) -> Result<Vec<Applied>>;
    pub async fn down_to(&self, version: i64) -> Result<Vec<Applied>>;
    pub async fn run(&self, version: i64, direction: Direction) -> Result<Option<Applied>>;  // one migration (Rails db:migrate:up/down VERSION=x)
    pub async fn check_pending(&self) -> Result<()>;           // Error::PendingMigrations { versions, names } (Rails check_pending!)
    pub async fn check_all_pending(migrators: &[Migrator<'_>]) -> Result<()>;   // the same for several databases, one error
    pub async fn forward(&self, steps: u32) -> Result<Vec<Applied>>;   // the next n pending (Rails db:forward STEP=n)
    pub async fn redo(&self, steps: u32) -> Result<Vec<Applied>>;      // down then up
    pub async fn reset(&self) -> Result<Vec<Applied>>;         // drop everything migrations can create in the current schema, then up
    pub async fn status(&self) -> Result<Vec<Status>>;
    pub async fn current_version(&self) -> Result<Option<i64>>;  // highest applied, non-dirty version (Missing counts); None before the first
    pub async fn repair(&self, version: i64, mark: Mark) -> Result<()>;    // clear a dirty row: Mark::Applied | Mark::Reverted
    pub fn plan(&self, direction: Direction, dialect: Dialect) -> Result<Vec<String>>;   // SQL without a database
    pub fn on_event<F>(self, f: F) -> Self where F: Fn(&Event) + Send + Sync + 'static;
}
#[non_exhaustive]
pub enum Event {
    MigrationStarted { version: i64, name: String, direction: Direction },
    MigrationFinished(Applied),
    MigrationFailed { version: i64, name: String, direction: Direction, stopped: bool },  // stopped: left half way (dirty)
    OperationStarted { version: i64, index: u32, description: String },
    OperationFinished { version: i64, index: u32, statements: u32, elapsed: Duration },  // statements the operation sent, bookkeeping excluded
    Message { version: i64, line: String },                    // `s.say(..)`
    MigrationUnknown { version: i64, name: String },           // recorded in the database, absent from the code
}
pub struct Status { pub version: i64, pub name: String, pub state: MigrationState, pub applied_at: Option<Timestamp> }
pub enum MigrationState { Pending, Applied, Dirty, Missing }   // Missing: recorded in the database, absent from the code
// `impl Display for Status`: one `db:migrate:status` line; `Migrator::status_table() -> Result<String>`: header, rule and one line per `Status`
pub struct Applied { pub version: i64, pub name: String, pub direction: Direction, pub elapsed: Duration }
```

- **Versions table** `schema_migrations` (another name: `ConnectOptions::ledger_table`, `DbConfig::ledger_table` or
  `Migrator::ledger_table`; locks, messages, dumps and tasks use the name in use): `(version bigint primary key, name varchar(255)
  not null, applied_at timestamp not null, dirty boolean not null default false,
  completed_operations integer not null default 0, conditional_operations text)`, created on first use. The last
  column is added to an older table by the first migration with a conditional operation.
- **Conditional operations** (`if_exists`, `if_not_exists`, `create_enum`, extensions). Going up, the
  database is asked when the operation's turn comes. Its answer goes to `conditional_operations` with the versions
  row, a line for each: `ran` or `skipped`, and the object (`column notes.body`). Going down, a `skipped` one is
  not undone. With no line, the replay of the earlier migrations decides; where it cannot, the object is left
  and `Event::ObjectLeft` says so. Nothing is dropped on a guess.
- **Lock.** One runner at a time per database: PostgreSQL session advisory lock on a
  dedicated connection, Rails' key (`advisory_lock_id`), so two migrators of one database wait for each other,
  polled every 100 ms. SQLite takes `BEGIN IMMEDIATE` **per migration** on a
  dedicated connection whose `busy_timeout` is `lock_timeout` for the run, and
  re-reads the version's row inside that transaction, skipping it when another runner
  applied it meanwhile; one write lock held for the whole run would stop a rebuild
  from turning foreign keys off. Waiting longer than `lock_timeout` is
  `Error::MigrationLocked`. A second runner that gets the lock later re-reads the
  table and finds nothing pending.
- **Transactions.** Each migration runs in its own transaction together with its
  versions row — both dialects have transactional DDL — so a failed migration leaves
  no trace. Migrations are applied one by one: a failure at the third leaves the
  first two applied.
- **Dirty state.** A migration with `transactional() == false` (required for
  `concurrently()`, optional otherwise) first inserts its row with `dirty = true`,
  updates `completed_operations` after each operation, and clears `dirty` at the
  end. If it fails, the row stays; every later `up`/`down` refuses with
  `Error::MigrationDirty { version, completed_operations }` until `repair`. This is the report of
  a partially applied migration.
- **Order.** Pending migrations run in version order even when an older version was
  merged late (as Rails). `MigrationState::Missing` does not block `up`. Versions need not be
  contiguous: `up_to(v)`/`down_to(v)` apply every version ≤ `v` and revert every
  version > `v` (Rails). `v` must be `0` (the empty schema) or a version in the
  code; any other is `Error::UnknownMigrationVersion { version }` before the lock is
  taken (Rails `invalid_target?`). `run(v, direction)` runs that one migration
  whatever else is pending, `Ok(None)` when it is already in that state; a version not
  in the code, `0` included, is `UnknownMigrationVersion` (Rails `Migrator#run`).
- **Pending check.** `check_pending()` is `Ok(())` when every migration in the code is
  applied and `Error::PendingMigrations { versions, names }` (ascending) otherwise; a dirty
  row is `MigrationDirty`. An app calls it at boot (Rails `check_all_pending!`, the
  `CheckPending` middleware).
- **Multiple databases.** A `Migrator` is bound to one `Db` and one `Migrations`
  list; an app with two databases has two directories and two migrators.
- **Callbacks.** `Migrator::on_event(|e: &Event| …)` reports start/finish of each
  migration and operation (for the CLI and for logs).
- **Validation first.** Every migration the call will run is recorded, checked for
  irreversible operations and invalid definitions (an untyped column, an empty or
  over-long identifier, a table without columns: `Error::Configuration`) and
  rendered before the first statement.
- **Plan.** `plan(direction, dialect)` covers the whole list: `Up` applies every
  migration from an empty schema, `Down` reverts every one from the full schema. Each
  migration starts with a `-- <version> <name>` line, suffixed
  ` (outside a transaction)` when it runs non-transactionally there.

### 10.5 What SQL is produced

DDL is written as text by `render/ddl.rs`: tables, indexes, foreign keys, views, check
changes, expression indexes and enum changes. Each statement is literal SQL with no binds.
Quirks kept: Q7 (SQLite drops `CONSTRAINT "name"` before an inline foreign key), Q8 (`CREATE TABLE`
ends with ` )`), Q9, Q10.

### 10.6 SQLite table rebuilds

SQLite cannot add or drop a constraint, change a column's type or nullability, or
add a foreign key in place (`render` never writes it). For these operations `migrate`
performs the documented rebuild inside the migration's transaction: create
`<table>__new` with the new definition, copy rows, drop the old table, rename, and
recreate indexes and every view and trigger whose SQL names the table. The copy carries
`rowid` and the `sqlite_sequence` counter over. Foreign keys are switched
off with `PRAGMA foreign_keys = OFF` **before** the transaction begins (SQLite ignores
the pragma inside one; `defer_foreign_keys` would still fire `ON DELETE` actions
while the old table is dropped), only for a migration that contains a rebuild, at any
depth of `change_table`, and
`PRAGMA foreign_key_check` runs before `COMMIT`: any violation is
`Error::ForeignKeyViolation` and the migration rolls back. The new definition
comes from **replaying the recorded operations of all earlier migrations**
(operations are data). A table that replay does not know (created by raw SQL outside
the migrations, or changed by `execute`) is **reflected live** when the migration runs
(as Rails does): `table_xinfo`, `index_list`, `foreign_key_list` and the table's
`sqlite_master` SQL for `CHECK`s. `Migrator::plan` has no database and stays offline,
so it still reports the unknown table. Reverting a migration
records only its `down` (Rails never runs `up` to go down): the state its `up` left
is the catalog before it plus the inverse of each `down` operation, applied in
reverse order. Only a hand-written `down` with an operation that has no inverse
(`execute`, `drop_table`) falls back to recording `up` for the catalog. PostgreSQL
needs no catalog, and neither does a migration without statements, so nothing else is
recorded there. A reflected column keeps its declared
type; an anonymous foreign key or check gets a generated name, and
a multi-column `UNIQUE` constraint becomes a unique index. A generated column keeps its
expression. An index mixing columns and expressions fails with `Error::Unsupported` before any
statement. Adding a value to an enum used by an `enum_native` column rebuilds those
tables, since the `CHECK` lists the values.

### 10.9 The schema dump

`Db::dump_schema(&DumpOptions) -> SchemaDump { dialect, extensions, enums: Vec<DbEnum>, tables: Vec<DbTable>, views, objects: Vec<DumpObject>, not_dumped: Vec<String>, versions, .. }`
reads the live database back through `db.schema().all_tables()` (the one catalog reader, §10.7):
the dump's tables are the `DbTable`s `db.schema().table(name)` returns. Tables in name
order, each with its columns in table order, its indexes, checks, unique and exclusion
constraints and foreign keys, plus PostgreSQL extensions and enum types. `SchemaDump::render()`
writes it as one `pub fn schema(s: &mut Schema)` of migration DSL (columns NOT NULL unless
`.null()`, `t.id()` for the `id` key, foreign keys last as `s.add_foreign_key(..)`), the same
text on both dialects for the same schema. `Db::dump_schema_versions()` is the
`INSERT INTO "schema_migrations" (version) VALUES ..` statement (the ledger's own name), newest first.
The function starts with `s.compat(Compat::V8_1)`, the release whose defaults it leaves out (Rails `Schema[8.1]`). The catalog SQL is
in `render/reflect.rs`, one statement per kind that takes an optional table filter as its first bind. `DumpOptions` has `ignore`, `ignore_where`, `only`, `without_foreign_keys`,
`table_name(prefix, suffix)` and `fk_ignore_where`. A column whose type the DSL cannot name (`interval(3)`, an array of `char` or enum) is
never left out: it is added after its table by `s.execute("ALTER TABLE .. ADD COLUMN ..")`, as
unique and exclusion constraints are.

**Order.** Tables and views are written so that each comes after what the catalog says it needs
(`pg_depend`; the names in the text on SQLite), by name where nothing decides.

**Objects with no DSL word** (`objects`) are written as `s.execute(..)` with the database's own
SQL: PostgreSQL sequences, functions, procedures, triggers, composite types, domains and range
types; SQLite triggers. What cannot be written is named in `not_dumped`, never left out in silence:
objects of another PostgreSQL schema, aggregates, base types, operators, casts, collations, foreign
tables and the like, and that a table is `UNLOGGED`. What an extension owns comes with the extension. `structure.sql`
is a separate task (`structure::dump`), for a schema that needs such objects.

**`DumpOptions::crate_path(path)`** sets the path the file imports the DSL from (`loco_orm` by
default, `loco_rs::orm` from the CLI). **`DumpOptions::versions()`** adds `s.versions([..])`, the
migrations recorded in the database.

**Loading.** `Migrator::load_schema(schema)` drops everything, runs `schema` and records the
versions it names; a migration it does not name stays pending. A schema with no `s.versions`
records every migration. `Migrator::prepare(schema, own_tables)` never drops: on an empty
database it loads the schema and runs the migrations the schema does not hold; on a database with
recorded migrations it runs the pending ones; tables with no recorded migration are
`Error::UnrecordedDatabase`, and a schema with no `s.versions` is `Error::Configuration`, both
before any change. A recorded migration the code does not have is reported as
`Event::MigrationUnknown { version, name }` by `up` and `prepare`, which go on.

Round trip: the dump of a table holding every column type, loaded into an empty database, dumps to the same text on SQLite and PostgreSQL (`tests/suite_h/rf_reflect_roundtrip.rs`); `xml`, `tsvector`, `oid`, `citext` dump as typed columns.

### 10.10 Database tasks

`DatabaseTasks::new(db_dir)` holds what Rails' `db:*` tasks do, with `ENV` as arguments and the
printed text as the return value: `target_version` / `check_target_version` (`"001_name.rb"` is
valid, `"1__1"` is `Error::Configuration`), `migrate(db, &migrations, &MigrateOptions { version,
scope, verbose })` (up or down to the target; a scope selects the `Migrations::add_scoped`
migrations of that scope, none selects the unscoped ones; a `VERSION` too large for a version
is `Error::Configuration`), `migrate_status`, `truncate_all` (SQLite with
foreign keys off and `sqlite_sequence` cleared, PostgreSQL one `TRUNCATE .. RESTART IDENTITY
CASCADE`); `schema_dump_path` / `dump_schema` / `dump_all` (one file written once), and `create` / `drop` /
`purge` / `create_all` / `drop_all` for a SQLite file or a PostgreSQL database. The `_all` forms leave a database
on a remote host alone with Rails' warning; the others act on it. `drop_current_checked`, `purge_current_checked`,
`truncate_current_checked`, `drop_all_checked`, `purge_all_checked` read the stored environment of every database first
and change none unless all pass. `Migrator::verbose(true)` collects the banner lines
(`messages`, `take_messages`).

---

### 10.7 Schema reflection

`db.schema()` (trait `Reflect`, implemented for every `Executor`) reads the live catalog as typed values: `tables`, `views`, `table_exists`, `view_exists`, `data_source_exists`, `columns` / `column` / `column_exists` (`DbColumn`: `ty`, `sql_type`, `null`, `default` as `Literal` or `Expression`, `limit`, `precision`, `scale`, `primary_key`, `auto_increment`, `comment`), `primary_key` (key order), `indexes` / `index_named` / `index_exists`, `foreign_keys` / `foreign_key_exists*`, `check_constraints` (`validated`) and `unique_constraints` (PostgreSQL; `deferrable`, `initially_deferred`, `nulls_not_distinct`). `foreign_key_name_exists` and `check_constraint_name_exists` answer a name question with a `bool`; `index_named` returns the `DbIndex`. `table_exists`, `column` and `index_exists` run one targeted catalog query each. The catalog SQL is `render::reflect`, the rows come back through the executor. It never defines a model; table and column names are strings.

One reader, one type family: `table(name) -> Option<DbTable>` and `all_tables() -> Vec<DbTable>` return `DbTable { name, comment, columns, indexes, foreign_keys, checks, uniques, exclusions }` (`primary_key()` in column order) and `enums()` / `extensions()` the PostgreSQL types; the schema dump (§10.9) is built from the same values. `DbColumn` also has `identity` (identity, `serial`, `AUTOINCREMENT`), `generated: Option<String>` (the expression; SQLite reports `Some("")`) and `default_sql` (the catalog's text of the default); `DbIndex` has `using`, `desc` and `nulls_not_distinct`; `DbExclusion` is an exclusion constraint. `all_tables()` sends one catalog statement per kind of object, not one per table, and a per-table read sends the same statements with the table name bound.

### 10.11 Conditional DDL, constraints, comments, bulk alters and table names

| Rails | loco-orm |
|---|---|
| `create_table(t, if_not_exists: true)` / `force: true` | `create_table_if_not_exists(t, \|t\| ..)` / `create_table_force(t, \|t\| ..)` |
| `drop_table(t, if_exists: true)`, `drop_table(a, b, if_exists: true)` | `drop_table_if_exists(t)`, `drop_tables_if_exists([a, b])`; reversible `drop_table_with_if_exists(t, \|t\| ..)` |
| `add_column(.., if_not_exists: true)` / `remove_column(.., if_exists: true)` | `add_column_if_not_exists(t, c, \|c\| ..)` / `remove_column_if_exists(t, c)` |
| `add_check_constraint(.., if_not_exists: true)` | `add_check_constraint_if_not_exists(t, name, sql)` |
| `add_reference(.., if_not_exists: true)`, `remove_reference(.., if_exists: true)`, `drop_join_table(.., if_exists: true)` | `.if_not_exists()` / `.if_exists()` on the reference and morph builders, `join_table(a, b).if_exists().drop(..)` |
| `t.remove :c, if_exists: true`, `t.string :c, if_not_exists: true` (`ArgumentError`) | do not compile |
| `add_unique_constraint` / `remove_unique_constraint` (PostgreSQL) | `add_unique_constraint(t, cols)` (`name`, `deferrable`, `deferrable_immediate`, `nulls_not_distinct`), `add_unique_constraint_using_index(t, index)`, `remove_unique_constraint(t, cols)`, `remove_unique_constraint_named(t, name)`; `deferrable: true` and columns with `using_index` do not compile |
| `add_exclusion_constraint` / `remove_exclusion_constraint` (PostgreSQL) | `add_exclusion_constraint(t, expr)` (`using`, `where_`, `name`, `deferrable`, `deferrable_immediate`), `remove_exclusion_constraint(t, expr)`, `remove_exclusion_constraint_named(t, name)`; `change_table` has the `t.` forms |
| `validate_foreign_key`, `validate_constraint` | `validate_foreign_key(t, ref)` (`column`, `name`), `validate_foreign_key_named(t, name)`, `validate_constraint(t, name)`; nothing on SQLite |
| `create_table(.., comment:)`, `add_index(.., comment:)`, `change_column(.., comment: nil)`, `change_table_comment`, `change_column_comment` | `t.comment(..)`, `.comment(..)` on an index, `c.no_comment()`, `change_table_comment(t, from, to)`, `change_column_comment(t, c, from, to)` (`Option<&str>`; the one-value forms do not compile) |
| `change_table(t, bulk: true)` | `change_table_bulk(t, \|t\| ..)`: one `ALTER TABLE` on PostgreSQL where the steps allow, one by one on SQLite; `add_timestamps` is one statement on PostgreSQL |
| `table_name_prefix` / `table_name_suffix`, `schema_migrations_table_name`, `ar_internal_metadata` | `Migrations::table_names(&TableNames)` / `Migrator::table_names`, `Migrator::ledger_table(..)`, `InternalMetadata` and `Migrator::environment(..)` |
| `ActiveRecord::SchemaMigration` (`create_table`, `create_version("foo")`, `delete_version`, `versions`) | `SchemaMigration` (text versions, executor-taking value like `InternalMetadata`) |

The inverse of a conditional call does only what the call did (a skipped `add_column_if_not_exists` is
not undone).

### 10.12 Index and enum renames, extensions, schemas, virtual tables and the rest of the DDL

| Rails | loco-orm |
|---|---|
| `rename_index(t, from, to)`, `t.rename_index` | `rename_index(t, from, to)`: `ALTER INDEX` on PostgreSQL, drop and create on SQLite, so the columns and `WHERE` stay; the inverse swaps the names; an index the table lacks is `Error::Configuration` |
| `rename_enum(a, to: b)`, `rename_enum_value(e, from:, to:)` (PostgreSQL) | `rename_enum(a, b)`, `rename_enum_value(e, from, to)` (both values required: Rails' two "without from / to" errors do not compile); invert by swapping |
| `enable_extension`, `disable_extension(.., force: :cascade)`, `create_schema`, `drop_schema` (PostgreSQL) | `enable_extension`, `disable_extension`, `disable_extension_cascade`, `create_schema`, `drop_schema`; `Unsupported` on SQLite; a `schema.table` name is quoted per part by every DDL op; the dump writes `s.enable_extension(..)` |
| `create_virtual_table(t, :fts5, [..])`, `drop_virtual_table` (SQLite) | `create_virtual_table(t, module, values)`; `drop_virtual_table_with(t, module, values)` is its inverse, a bare `drop_virtual_table(t)` has none |
| `t.check_constraint(.., validate: false)`, `t.validate_check_constraint`, `t.validate_constraint` | `t.check_constraint_not_valid(name, sql)`, `t.validate_check_constraint(name)`, `t.validate_constraint(name)` |
| `add_index(.., include: [..])` (PostgreSQL) | `.include(cols)` on the index builder; `DbIndex::include`; SQLite `Unsupported` |
| `add_reference(.., type: :string, limit: 2)` | `.key(\|c\| ..)` on the reference builder (as on `morph`) |
| `create_table(t, as: "SELECT ..")` / `as: relation` | `create_table_as(t, sql)` / `create_table_as_query(t, &query)` |
| `create_table(t, force: :cascade)` | `create_table_force_cascade(t, \|t\| ..)` (PostgreSQL `CASCADE`; SQLite drops the table alone) |
| `t.xml` (PostgreSQL) | `t.xml(name)`; SQLite `Unsupported` |
| `primary_key_prefix_type = :table_name` | `Schema::primary_key_prefix(PrimaryKeyPrefix::TableName)` names the key `t.id()` makes (`testingid`, `testing_id`); the ledger's key stays `version`; a model's key is its declared field (§12.32) |
| `InvalidMigrationTimestampError`, `timestamped_migrations`, `validate_migration_timestamps` | `Migrator` refuses a version at or past tomorrow's `YYYYMMDDHHMMSS` with `Error::InvalidMigrationTimestamp`; `timestamped_migrations(false)` and `validate_migration_timestamps(false)` turn it off |
| `migrator.up(&filter)`, `migrator.down(&filter)` | `Migrator::up_matching(\|version, name\| ..)`, `down_matching(..)` |

## 11. The verb table

Every public method of the types an application writes against; `scripts/orm/verb_table.py` compares
the table with the crate. A read or write below is awaited: it runs on the
executor in scope, or on the one `.on(&e)` names (§7.1). "AR" = ActiveRecord, "Lv" = Laravel
Eloquent (and the Rust framework modelled on it).

### 11.1 Reading

| AR / Lv | Loco | Status | Note |
|---|---|---|---|
| `find(id)` / `find`, `findOrFail` | `Post::find(id)` | shipped | `Err(NotFound)` |
| `find([ids])` / `findMany` | `Post::find_many(ids)` | shipped | input order; any missing ⇒ `NotFound` |
| `find([a, b])` on a composite primary key | `Slot::find((a, b))`, `find_many`, `Query::contains`, `ids` | shipped | `#[model(primary_key = (a, b))]`; key type `CompositeKey<(A, B)>` |
| `belongs_to :order, foreign_key: [:shop_id, :order_id]` (and `has_many` / `has_one` over a composite key, `primary_key: [..]`) | `#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]`, `#[has_many(items: Item, foreign_key = (shop_id, order_id))]`; `joins`, `includes`, `eager_load`, `exists`, `related`, `assoc(..)` writers | shipped | arity and component types are compile-time checked; a `through` writer works over a composite link too (row below) |
| `query_constraints :blog_id, :id`; a composite key with a NULL component | `#[model(query_constraints = (blog_id, id))]`; `key = (shop_id, id)` with `shop_id: Option<i32>` | shipped | a constraint or key column may be nullable (`IS NULL`); `find` and relations still read the key; Rails' derived foreign key (and its "more than 2 attributes" error) is spelled `foreign_key = (..)` and is a compile-time arity check |
| `has_many :tags, through: :blog_post_tags` over composite hops: `<<`, `create`, `replace`, `delete`, `clear` | `post.assoc(Post::tags).push(&tag)`, `.create`, `.replace`, `.delete`, `.clear` | shipped | a column both links name is set once; `dependent = nullify` nulls every non-shared column of the link to the target and a singular `set` updates the join row by all of them (querying.md §350) |
| `find_by(..)` / `firstWhere` | `Post::find_by(cond)` | shipped | `Option` |
| `find_by!` / `firstOrFail` | `Post::find_by(cond).await.required()`: `.required()` works on any `Result<Option<_>>`; `first!`, `last!`, `take!` are `first_or_fail`, `last_or_fail`, `take_or_fail` | shipped | `Error::NotFound` names the model |
| `find_by_title` (dynamic) | not provided | not provided — dynamic finders are strings in disguise | |
| `take`, `take(n)` / — | `.take()`, `.take_n(n)` | shipped | no order is added |
| `first`, `last` / `first`, `latest()->first` | `.first()`, `.last()` | shipped | key order when unordered |
| `first(n)`, `last(n)`, `limit(n)` / `take(n)->get` | `.first_n(n)`, `.last_n(n)`, `.limit(n).all` | shipped | SQL `LIMIT` |
| `sole`, `find_sole_by` / `sole` | `.sole()`, `.find_sole_by(cond)` (`.one()` on a `select` and under `lock()`) | shipped | `NotFound` / `MultipleRows` |
| `all` / `all`, `get` | `Post::all()`, `.all()` | shipped |  |
| `where(hash)`, `where("sql", ..)` / `where` | `.filter(cond)` | shipped | conditions are typed values |
| `where.not` / `whereNot` | `!cond`, `ne`, `is_not` | shipped |  |
| `or` / `orWhere` | `a \| b` | shipped |  |
| `where(a: [..])` / `whereIn` | `col.in_list(..)` | shipped | empty list is valid |
| `where(a: 1..5)` / `whereBetween` | `col.between(1, 5)` | shipped | inclusive; half-open is `ge & lt` |
| `where.missing`, `where.associated` / `doesntHave`, `has` | `rel.missing()`, `rel.exists()` | shipped |  |
| — / `whereHas` | `rel.any(cond)` | shipped |  |
| `where("x LIKE ?")` / `whereLike` | `like`, `starts_with`, `ends_with`, `contains` | shipped | escaped helpers |
| `order`, `in_order_of` / `orderBy` | `.order(..)`, `in_order_of(..)` | shipped |  |
| `reorder`, `reverse_order` / `reorder` | same names | shipped |  |
| `limit`, `offset` / `take`, `skip` | `.limit(n)`, `.offset(n)` | shipped |  |
| `select`, `pluck`, `pick` / `select`, `pluck`, `value` | `.select(..).all()` / `.first()`, `.pluck(..)`, `.pick(..)` | shipped | typed tuple or `#[projection]` |
| `ids` / `modelKeys` | `.ids()` | shipped |  |
| `distinct` / `distinct` | `.distinct()` | shipped |  |
| `group`, `having` / `groupBy`, `having` | `.group(..).having(..).select(..)` | shipped |  |
| `count`, `sum`, `average`, `minimum`, `maximum` | `.count()`, `.sum(col)`, `.average(col)`, `.minimum(col)`, `.maximum(col)`, or `.select(sum(col)).one()`; `sum_distinct`, `avg_distinct`; `avg_decimal(col)` is `AVG` as a `Decimal` (Q4); `.select(col).count_values()` counts the non-NULL values of a limited select (Q3) | shipped | a select of aggregates only is one row, so `first`/`one` send no `LIMIT` |
| `exists?`, `any?`, `none?`, `one?`, `many?` / `exists`, `doesntExist` | `.exists()`, `.has_none()`, `.is_empty()`, `.exactly_one()`, `.many()` | shipped |  |
| `joins`, `left_outer_joins` / `join`, `leftJoin` | `.joins(rel)`, `.left_joins(rel)` (`left_outer_joins`), `.join_on`, `.left_join_on` | shipped |  |
| `includes`, `preload` / `with` | `.includes(rel)`, `.preload(rel)` | shipped | a statement of its own per relation; an `includes` whose table the query names (a condition, an order, `references(rel)`) is read by a join, as in Rails |
| `eager_load(:rel)` (one JOINed statement) | `.eager_load(rel)` | shipped | `LEFT JOIN` the target, read it from the same rows; a parent the join repeats is one record; a `limit`/`offset` over a `has_many` windows the parents in a `GROUP BY` key subquery (order on a parent column only) |
| `ActiveRecord::Associations::Preloader` / `load` | `Post::query().includes(rel).preload_onto(rows)`, `Preloader` | shipped | `count_for_keyed` answers a count map |
| — / `withCount`, `loadCount` | `.with_count(rel)` | shipped | one extra statement; `<rel>_count() -> i64`; a `through`/scoped relation counts what `related` reads. `count_for(..)` answers an aligned `Vec<i64>` for rows in hand and `count_for_keyed(..)` a `HashMap` keyed by the parent's key (`CompositeKey` for a composite one); `with_count(rel.filter(..))` counts a subset and `includes(rel.with_count(..))` counts for a preload; `rel.related_count()` is the expression form |
| `none` | `Post::none()` | shipped |  |
| `readonly` | `.readonly()` | shipped | rows come back as `Readonly<M>`: `attribute(col)`, `Serialize`, `into_writable()`; no `change`, `delete`, `touch` or association writer, so a write does not compile (Rails raises `ReadOnlyRecord`). `.writable()` is `readonly(false)`; `readonly_value()` is `None` until asked. `#[has_many(.., readonly)]` marks the rows of a relation |
| `lock`, `lock("FOR UPDATE SKIP LOCKED")` / `lockForUpdate`, `sharedLock` | `.lock()`, `.for_share()`, `.for_no_key_update()`, `.for_key_share()`, then `.skip_locked()` or `.nowait()` | shipped | typed; SQLite has no row locks and writes no clause, as in Rails |
| `find([1, 2, 3])` / `find(1, 2, 3)` | `.find_many(keys)` | shipped | rows in the order of the keys without an order (`limit`/`offset` slice the keys), the query's order with one; a missing key is `NotFound`; no keys is no rows and no statement |
| `find_each`, `find_in_batches`, `in_batches` / `chunk`, `chunkById`, `lazy` | `.batch_size(n).find_each(..)`, `.batch_size(n).in_batches()` | shipped | keyset on the key; `in_batches` yields batch relations |
| `load_async`, `async_count`, `async_exists?` | `.load_async()`, `.count_async()`, `.exists_async()` -> `Loading`, read with `get().await` / `wait().await` | shipped | spawned on a pool that `supports_concurrent_connections()`, else run on first read |
| `supports_concurrent_connections?` | `db.supports_concurrent_connections()` | shipped | more than one connection, not in-memory SQLite (either spelling) |
| `async_query_executor = nil` | `.load_now().await` | shipped | loads at the call, `is_scheduled()` false |
| `touch_all` | `.batch_size(n).in_batches().touch_all(time)`, `Changes::touch_all` | shipped | one `UPDATE` of the managed `updated_at` columns |
| `in_batches` on a loaded relation | `loaded_batches(rows, of, start, finish, order)` | shipped | slices a `Vec` in memory, no statement |
| — / `cursor` | `.stream()` | shipped | one statement, rows read from a database cursor as they are asked for (`RowStream::next`) |
| `page`/`per` (kaminari) / `paginate` | `.paginate(page, per)` | shipped | `Page { page_size, total_items, .. }`; a page size of 0 is clamped |
| `cursorPaginate` | `.keyset(&ks)` | shipped | a page after or before a key |
| `relation.scoping { .. }`, `Model.unscoped { .. }`, `current_scope` | `q.scoping()` -> `Scoped`: `.all()`, `.unscoped()`, `.scoping(inner)` | shipped | a value you hold, no ambient scope; `unscoped()` also drops the default scope |
| `ActiveSupport::Notifications` `transaction.active_record` / `start_transaction.active_record` | `db.on_transaction(\|e\| ..)` -> `TransactionEvent::{Started, Finished}` | shipped | typed id, kind and outcome (commit, rollback, restart, incomplete); tracked only if a hook exists at `BEGIN` |
| `has_many .., deprecated: true`, `ActiveRecord.deprecated_associations_options` | `#[has_many(.., deprecated)]`, `db.on_deprecated_association(\|use, msg\| ..)`, `db.set_deprecated_associations(..)` | shipped | warn (log), raise `Error::DeprecatedAssociation`, or notify; per `Db` |
| `sql.active_record` explain subscriber, `collecting_queries_for_explain` | `db.collect_explainable(&registry)`, `ExplainRegistry::{set_collect, queries, reset}` | shipped | Rails' ignore rules for `SCHEMA`, `SHOW`, … |
| `scope`, `default_scope`, `unscoped` / scopes | functions; `.scope(f)`; `#[model(default_scope = f)]`, `unscoped()`, `unscope(..)` | shipped |  |
| `merge`, `rewhere`, `only`, `and`, `or`, `unscope` | `q.merge(other)`, `q.merge_joined(other_model_query)`, `q.rewhere(cond)`, `q.only([Clause::..])`, `q.and(other)`, `q.or(other)`, `unscope(..)` | shipped | a later equality on a column replaces earlier conditions on it, as Rails' `WhereClause#merge`; `and` / `or` take queries that differ only in their conditions, else `Error::Configuration` |
| `regroup`, `extending` | `grouped.regroup(keys)`; `q.extending::<Ext>()` records the extension (`extensions()`, `is_extended_by::<Ext>()`); its methods are a trait the application implements for `Query<M, S, L>` | shipped | the module is chosen at compile time; an extension cannot replace a method `Query` has (`destroy_all`) |
| `default_scope { includes(..) }`, `default_scope { joins(..).where(..) }` | `#[model(default_load = [rel, ..])]`; `default_scope = \|q\| q.joins(..).filter(..)`; `default_eager_load = [rel, ..]` loads from the same joined statement | shipped | a default `select` is `q.narrow_select(..)`: such a query is read with `select` or `reselect`, not as whole records; a typed filter on the eager table type-checks after `query()` (up to three eager relations, not after `unscoped()`) |
| `find_by_sql`, `select_all` / `DB::select` | `raw::query(..)` | shipped |  |
| `explain` | `.explain()` | shipped | `EXPLAIN for: <sql> [["$1", v], ..]` and the dialect's plan (SQLite `EXPLAIN QUERY PLAN`, PostgreSQL `EXPLAIN`); `exec_explain(dialect, queries, plan)` writes Rails' text for given statements and plans |
| `explain` over an aggregate, `first`, `last` or `pluck` (`Relation#explain.count`) | `explain_collected(&registry)` after running the read with `registry.set_collect(true)` | shipped | sends `EXPLAIN` for every statement the registry collected and writes `exec_explain`'s text; a collected `NULL` or array bind is `Unsupported` |
| `reflect_on_all_associations`, `reflection.validate?`, `options[:autosave]` | `Model::relation_infos()`, `RelationInfo::{validates, autosave}` | shipped | every relation declared on the model, in declaration order; `validates` is the declaration's `validate`, else on for `autosave` and for a collection |
| `belongs_to :x, required: true` (and `belongs_to_required_validates_foreign_key`) | `#[belongs_to(x: X, foreign_key = x_id, required)]`, `required = always` | shipped | a query rule of the validation phase: "X must exist" (`ErrorKind::Required`, under the relation's name). A `NULL` key (or one `NULL` component of a composite key) fails with no statement; a key that is new or changed is looked up by one `SELECT` of the parent (through the relation's `scope`); an unchanged key of a stored record is not, unless `always`. A parent attached in the same `Graph` is saved first, so it exists when the child is checked. `validate_with(db)` runs it; `skip_validation` does not. A polymorphic `#[polymorphic(A, B, required)]` (`required = always` likewise) checks the target in the table the type column names: it is looked up when the type or the key is new or changed, and a type that names no target is "must exist" with no statement. "Changed" is Rails `attribute_changed?`: a write that sets the value the record already holds is no change (so no `SELECT`); `required = false` is the same as leaving it off. A key set to an expression counts as missing. The lookup is `SELECT 1 .. LIMIT 1`, where Rails loads the row (`SELECT t.*`); the statement count is the same |
| `find_each` / `chunk`, `lazy` | `.batch_size(n).find_each(\|row\| ..)`, `.batch_size(n).find_in_batches(\|rows\| ..)` | shipped | keyset on the key, in key order; the block is async |
| `second`, `third`, `offset(n).first` | `.second()`, `.third()`, `.nth(n)` | shipped | `nth` is zero-based; in key order when unordered |
| `to_sql` | `.to_sql(dialect)` | shipped | the statement, not run; `to_sql_with_binds` gives the binds too, `to_sql_inline` writes them in place |
| `NamedFunction("abs", [col])`, `Arel::Nodes::NamedFunction` | `sql::abs(expr)` | shipped | type and nullability of the argument; `abs(Item::delta).eq(5)` is `ABS("items"."delta") = ?` |
| `unscope(:annotate)`, `Model.having(..)` over an ungrouped relation, `group(..).unscope(:group)` | `unscope(Clause::Annotate)`, `Query::having`, `Grouped::unscope_group` | shipped | the notes, the `HAVING` or the grouping come off; conditions, order and the rest stay; an ungrouped `HAVING` over a plain column runs on SQLite and is error 42803 on PostgreSQL |
| `groups.having(a).or(groups.having(b))`, `unscope` inside a merged relation, `skip_query_cache!` / `lock` across `merge` | `Grouped::or`, `q.merge(other.unscope(Clause::Where))` (the unscope applies to the receiver), `Query::skips_query_cache`, `Locked::merge` / `Locked::locked` | shipped | Rails `unscope_values`, `skip_query_cache_value` and `locked?` survive a merge |
| `has_many :named_categories, through: :categorizations` over `belongs_to :named_category, primary_key: :name`; `has_many :x, -> { where(col: [..]) }` over a `default_scope { where(col: v) }` | a through writer stores and finds the join row by the source hop's referenced column; `HopScope::merge_over` lets a relation scope replace the default scope's condition on the same column | shipped | Rails `scope.merge!`: same-column terms of the older scope are replaced, as `Query::rewhere` does |
| `has_one :current_membership, -> { where(type: 1) }` with `has_one :club, through: :current_membership`; `member.club = club`, `member.club = nil` | a through writer finds the join row through the link's own scope (`scope = \|q\| ..`): `set` retargets and `clear` removes only the rows the link reaches, and a new join row takes the scope's equality columns | shipped | Rails reads the through reflection with its scope; a row of another `type` is never touched |
| `has_many :items, inverse_of: :owner` + `accepts_nested_attributes_for`, `validates_presence_of :owner` on the child | the child's rules see the link's column as present while the owner is unwritten, only for a relation declared with `inverse_of`; `Id<M>` is `Blank`-checked as never blank | shipped | Rails builds the child through the inverse, so the owner object is there; without `inverse_of` it is not |
| `merge` of a query that may be absent | `q.merge_none(&other)` | shipped | the other query's conditions only |
| `reload` / `refresh`, `fresh` | `post.reload()` | shipped | returns a new value |
| `with` (CTE), `with_recursive` | `#[cte]`, `X::from`, `X::recursive`; `rel.ancestors`, `rel.descendants` | shipped |  |
| `annotate`, `optimizer_hints` | `.annotate("note")`, `.optimizer_hints("hint")` | shipped | `/* note */` after the conditions; `/*+ hint */` right after `SELECT` |
| `strict_loading`, `strict_loading!`, `strict_loading?` | `Query::strict_loading()`, `Record::strict_loading()`, `Record::is_strict_loading()`, `includes(rel.strict_loading())`, `Record::strict_loading_n_plus_one()` (Rails `strict_loading!(mode: :n_plus_one_only)`), the query mark propagating into nested includes, those added after the call and the `under` loads of a polymorphic reference; lazy `related*` on a strict row returns `Error::StrictLoading { model, association, target }` with no statement sent | shipped | the mark is a `StrictMark` in the load list; declaration-level `#[has_many(x: T, strict_loading)]` and `#[model(strict_loading_by_default)]`; `assoc(..)` of a strict row refuses what loads the association |

### 11.2 Writing

| AR / Lv | Loco | Status | Note |
|---|---|---|---|
| `new` + `save`, `create` / `create` | `Post::new()….create()` | shipped | a required column left unset is `Error::Validation`; with the struct, `Post::create(NewPost { .. })`, it does not compile |
| `save`, `update(attrs)` / `update`, `save` | `post.change()….update()`, `post.update(PostChanges { .. })` | shipped | changed columns only |
| `update_column(s)` | `.change().set(Col, v).update_columns()` | shipped | one `UPDATE` of the assigned columns: no validation, hooks, `updated_at` or lock bump, as Rails |
| `update_all` / query `update` | `.change()….update_all()` | shipped |  |
| `increment!`, `decrement!` / `increment` | `post.increment_now(Col, n)`, `decrement_now`, or `.change().set(Col, Post::col + n)` | shipped | atomic in SQL |
| `update_counters`, `increment_counter`, `decrement_counter`, `reset_counters` | `Model::counters(keys).add(col, n)` / `.reset(relation)` | shipped | one `COALESCE(col, 0) + n` update, no `updated_at` unless `touch` |
| `touch` / `touch` | `post.touch()` | shipped |  |
| `destroy`, `delete` / `delete` | `post.destroy()`, `post.delete()` | shipped | `destroy` runs hooks and dependents; `delete` is the one `DELETE`, without them |
| `delete_all`, `destroy_all`, `delete_by`, `destroy_by` / query `delete` | `.delete_all()`, `.destroy_all()`, `.delete_by(cond)`, `.destroy_by(cond)` | shipped | `delete_*` runs no hooks; `destroy_*` loads the rows and destroys each |
| `save` returning the changes / `saved_changes` | `.create_saved()`, `.update_saved()` | shipped | the record and the `Saved` changes it made (previous changes) |
| `create` without the read-back | `new.insert()` | shipped | one row, the number of rows inserted (1); rules and hooks run as for `create`, and a model with hooks reads the row back for them |
| `insert(attributes)` | `Post::insert_all([row]).insert().run()` | shipped | no callbacks; the rules that need no query do run |
| `insert_all returning: [:id]` | `Post::insert_all(rows).returning_keys()` | shipped | keys in row order |
| `create_with` / `scope.create_with(..)` | `q.create_with(..)`; on a `through` proxy `create_with(new, join)` | shipped | the scope's values seed the new row |
| `becomes`, `becomes!` | `record.becomes::<T>()`, `becomes_as`, `becomes_as_changes` | shipped | rows of one table read as a sibling model; `becomes_as_changes` keeps the discriminator change pending |
| `find_or_create_by` (relation) | `rel.first_or_create(new)`, `rel.find_or_create_by(by, new)` | shipped | `(row, created)` |
| `find_or_create_by` / `firstOrCreate` | `.find_or_create_by(by, new)`, `.first_or_create(new)`; `Post::find_or_create_by(new)` | shipped | on a query `(M, bool)`, §6.1; on the model the row |
| `create_or_find_by` / `createOrFirst` | `q.create_or_find_by(by, new)` | shipped |  |
| `find_or_initialize_by`, `first_or_initialize` / `firstOrNew` | the same names, answering `OrNew<M>` | shipped | `Found(row)` or `New(built)` |
| `insert_all` / `insert` | `Post::insert_all(rows).run()` | shipped | chunked under the bind limit |
| `upsert`, `upsert_all` / `upsert` | `Post::upsert(row)` / `Post::upsert_all(rows)`, then `.on_conflict(..).update(..).run()` | shipped |  |
| `insert_all` / `upsert_all` on a has-many-through association | not provided | not provided — a through proxy has no `insert_all` / `upsert_all`, so Rails' `ArgumentError` does not compile | |
| `insert_all` from a relation / `insertUsing` | `Post::insert_select(cols, select).run()` | shipped |  |
| `transaction` / `DB::transaction` | `db.transaction(async \|tx\| …)`, `loco_orm::transaction(..)` on the database in scope | shipped | statements in the block run on it |
| `transaction(requires_new: true)` / nested | `tx.transaction(async \|sp\| …)` | shipped |  |
| `transaction(isolation:)` | `db.transaction_with(TxOptions::new().isolation(..), …)` | shipped |  |
| `raise ActiveRecord::Rollback` | `tx.set_rollback_only()` or return `Err` | shipped |  |
| `with_lock`, `lock!` | `post.with_lock(async \|tx, post\| …)`, `db.with_lock(&post, options, …)`, `post.lock()` | shipped | |
| `validates …`, `valid?`, `errors` / — | `#[validate(..)]`, `new.validate()`, `Error::Validation` | shipped |  |
| `before_save` … `after_commit` / model events | `Callbacks`: `callbacks(chain)` registers any of Rails' callbacks, or one function per point (`before_create`, `after_write`, ..) | shipped |  |
| `enum` / casts | `#[db_enum]` | shipped | closed Rust enum |
| `enum :x, { a: 0, b: 2 }` (integer-backed) | `#[db_enum(int)]` (`Reading = 2`; `DbIntEnum`) | shipped | the discriminant is the stored integer; every variant names one; an unknown stored integer is `Error::Decode`; a valid STI discriminator; the migration's `t.enum_int(..)` writes the `CHECK` |
| `enum :x, { a: 0.0, b: 0.5 }` (float-backed) | `#[db_enum(float)]` (`#[stored(0.5)]` per variant; `DbFloatEnum`) | shipped | opt-in form; a double column; every variant names one float literal; an unknown stored float is `Error::Decode` |
| `discard`/paranoia gems / `SoftDeletes` | `#[soft_delete]`, `restore`, `force_destroy`, `with_deleted`, `only_deleted` | shipped | built in |
| `lock_version` / — | `#[lock_version]`, `Error::Stale` | shipped |  |
| `changed?`, `changes`, `previous_changes` / `isDirty` | `changes.has_changes_to_save()`, `changes.changed()`, `changes.changes()`, `changes.attribute_change(col)`; `Saved` for the previous ones | shipped | on the changeset, not the model |
| `attributes=`, `assign_attributes` | not provided | not provided — no mass assignment from untyped maps | |
| `accepts_nested_attributes_for`, `autosave` | `#[has_many(.., nested(..))]`, `Graph::nested`, `<Model>Params` (§5.2.4) | shipped | typed, serde-deserializable; no `attributes=` from untyped maps |
| `serialize`, `store`, `store_accessor` | `Json<T>` | shipped |  |
| `connection.execute` / `DB::statement` | `raw::execute(..)` | shipped |  |

### 11.3 Relations

| AR / Lv | Loco | Status | Note |
|---|---|---|---|
| `belongs_to` / `belongsTo` | `#[belongs_to(name: Model)]` | shipped | optional ⇔ `Option` key |
| `has_one` / `hasOne` | `#[has_one(..)]` | shipped |  |
| `has_many` / `hasMany` | `#[has_many(..)]` | shipped |  |
| `has_many :through`, `has_one :through` / `hasManyThrough`, `hasOneThrough` | `through = relation` | shipped |  |
| `has_and_belongs_to_many` / `belongsToMany` | `#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]`, `post.assoc(Post::tags)` (`HabtmOf`) | shipped | the join table has no model |
| `belongs_to polymorphic:` / `morphTo` | `#[polymorphic(A, B)]` field | shipped | closed enum |
| `has_many as:` / `morphMany`, `morphOne` | `as = field` | shipped |  |
| — / `morphToMany` | `through` + `source_type` | shipped |  |
| `post.comments` (lazy) | `post.related(Post::comments)` | shipped | a query; nothing loads implicitly |
| `post.comments.create` / `comments()->create` | `post.assoc(Post::comments).create(new)`, or `Comment::new().set(Comment::post_id, post.id)…` | shipped | |
| `post.tags << tag` / `attach`, `detach`, `sync` | `post.assoc(Post::tags).push(&tag)`, `.delete(..)`, `.replace(&tags)`, `.set_ids(ids)` | shipped | `replace` is Rails' `sync`: it answers the links it added |
| `counter_cache:` / — | `counter_cache = field` | shipped | sends several statements: a pool opens a transaction, a bare `Connection` does not compile |
| `touch: true` / `$touches` | `touch` | shipped |  |
| `dependent:` | `dependent = delete \| delete_all \| destroy_async \| nullify \| restrict_with_error \| restrict_with_exception` | shipped | `delete` is Rails' `:destroy`; or database `ON DELETE` |
| `inverse_of`, `class_name`, `foreign_key`, `primary_key` | `inverse_of = relation`, the type, `foreign_key`, `primary_key` | shipped | checked at compile time |
| STI | `#[model(.., sti(column = kind, kinds = [..]))]`, `#[sti_enum]`, `becomes`, `becomes_as` | shipped | a closed `#[db_enum]` names the kinds |
| `delegated_type :entryable, types: [..]` | `#[delegated_type(entryable(Message, Comment))]` over a `#[polymorphic]` field (§5.5) | shipped | the types are the morph field's closed enum; `entryable_class` is a typed `<Key>Class`, `messages` / `is_message` / `message_id` / `message(db)` are generated per type |
| association extensions, `scope` lambdas on associations | `scope = \|q\| ..`, `order_by =`; refinements at the call site (`rel.filter(..)`) | shipped |  |

### 11.5 What else the types offer

The methods of the types above that no row of §§11.1–11.3 spells out, grouped by the type that has them (`scripts/orm/verb_table.py` requires every public method of these types to appear in §11).

| AR / Lv | Loco | Status | Note |
|---|---|---|---|
| `BelongsToOf, Cached, HabtmOf, HasManyOf, HasOneOf, ThroughManyOf, ThroughOneOf` methods | BelongsToOf, Cached, HabtmOf, HasManyOf, HasOneOf, ThroughManyOf, ThroughOneOf: `clear` | shipped | |
| `BelongsToOf, HasManyOf, HasOneOf` methods | BelongsToOf, HasManyOf, HasOneOf: `build` | shipped | |
| `BelongsToOf, HasOneOf, ThroughOneOf, UpsertOn` methods | BelongsToOf, HasOneOf, ThroughOneOf, UpsertOn: `set` | shipped | |
| `ActiveRecord::QueryCache` | Cached: `cached`, `is_enabled`, `len`, `on_hit`, `stats`, `uncached`, `uncached_clean`, `with_capacity` | shipped | |
| `connection`, pool, `db:create`, `db:drop` | Db: `acquire`, `begin`, `check_schema`, `close`, `connect`, `connect_with`, `create_database`, `deprecated_associations`, `drop_database`, `now`, `on_statement`, `ping`, `pool_status`, `replica`, `reset_key_sequence` | shipped | |
| `HabtmOf` methods | HabtmOf: `delete_all_of`, `push_all` | shipped | |
| collection reads and writes of an association | HabtmOf, HasManyOf, ThroughManyOf: `collection`, `load` | shipped | |
| `InsertMany` methods | InsertMany: `on_conflict_ignore` | shipped | |
| `InsertMany, UpsertOn` methods | InsertMany, UpsertOn: `returning` | shipped | |
| `ActiveRecord::Migrator` | Migrator: `check_pending`, `current_version`, `down_matching`, `down_to`, `lock_timeout`, `messages`, `on_event`, `plan`, `repair`, `status_table`, `take_messages`, `timestamped_migrations`, `up_matching`, `up_to`, `validate_migration_timestamps`, `verbose` | shipped | |
| `Page` methods | Page: `map` | shipped | |
| `union`, `except`, `joins("AS")`, `with`, `maximum`, `average`, `reorder`, `reverse_order`, `lock` | Query: `all_rows`, `average`, `correlate`, `except`, `for_key_share`, `for_no_key_update`, `intersect`, `join_alias`, `join_alias_from`, `join_as`, `left_join_alias`, `left_join_alias_from`, `left_join_as`, `maximum`, `minimum`, `nth_last`, `recursive_cte`, `recursive_cte_distinct`, `reorder`, `reverse_order`, `scope_for_create`, `skip_query_cache`, `skips_query_cache`, `to_sql_with_binds`, `union`, `union_all`, `unscope_joins`, `unscope_loads`, `widen`, `with_cte`, `without_create_with` | shipped | |
| `Savepoint` methods | Savepoint: `release`, `rollback_to` | shipped | |
| `Savepoint, Transaction` methods | Savepoint, Transaction: `after_commit`, `after_rollback`, `begin_savepoint`, `commit`, `rollback`, `savepoint` | shipped | |
| `ThroughManyOf` methods | ThroughManyOf: `destroy`, `push_with` | shipped | |
| `UpsertOn` methods | UpsertOn: `ignore`, `target_where`, `update_all_columns` | shipped | |
| other `BelongsToOf` methods | BelongsToOf: `set_saved` | shipped | |
| other `BelongsToOf, HasOneOf` methods | BelongsToOf, HasOneOf: `build_on` | shipped | |
| other `Cached` methods | Cached: `truncate`, `truncate_tables`, `max_size`, `shares_cache_with` | shipped | |
| other `Connection` methods | Connection: `advisory_lock`, `advisory_lock_wait`, `begin_transaction`, `clean`, `commit_transaction`, `disconnect`, `is_active`, `is_verified`, `materialize_transactions`, `raw_transaction_open`, `reconnect`, `reconnect_restoring_transactions`, `release_advisory_lock`, `retire`, `rollback_transaction`, `seconds_since_last_activity`, `set_last_activity_ago`, `set_session_auth`, `transaction_open`, `verify` | shipped | |
| other `Db` methods | Db: `acquire_role`, `action_on_strict_loading_violation`, `add_all_to_schema_cache`, `advisory_locks_enabled`, `async_destroyer`, `begin_with`, `canceller`, `charset`, `clear_query_logs`, `clear_schema_cache`, `clear_statement_cache`, `collation`, `column_names`, `columns_hash`, `columns_hash_cached`, `connected_to`, `connection_pool`, `create_database_options`, `create_database_with`, `database_exists`, `default_isolation`, `default_timezone`, `drop_database_forced`, `dump_schema_cache`, `enable_lazy_transactions`, `finish_callbacks`, `flush_idle`, `is_pinned`, `lease_slot`, `load_schema_cache`, `log_statements`, `on_callback_error`, `on_instantiation`, `on_statement_fallible`, `on_statement_with_cached`, `on_strict_loading_violation`, `pinned`, `pinned_protected`, `pool_id`, `prepared_statements`, `prepared_statements_enabled`, `prepopulate`, `protection`, `protection_lost`, `query_cache`, `refresh_materialized_view`, `replica_pool_status`, `reset_callbacks`, `reset_column_information`, `routed_by`, `schema_cache_loaded`, `schema_cache_size`, `schema_cache_version`, `scope_with`, `set_action_on_strict_loading_violation`, `set_callback`, `set_error_on_ignored_order`, `set_message_verifiers`, `set_query_logs`, `set_run_after_transaction_callbacks_in_order_defined`, `set_run_commit_callbacks_on_first_saved_instances_in_transaction`, `shared_cache`, `skip_callback`, `supports_extensions`, `sync_scope`, `take_refusals`, `unpin`, `unprepared_statement`, `warnings`, `with_default_isolation`, `with_executor`, `with_query_context` | shipped | |
| other `Db, Transaction` methods | Db, Transaction: `raw_connection`, `with_raw_connection` | shipped | |
| other `HabtmOf, HasManyOf, ThroughManyOf` methods | HabtmOf, HasManyOf, ThroughManyOf: `build_added` | shipped | |
| other `HasManyOf` methods | HasManyOf: `delete_many`, `destroy_many`, `replace_with`, `proxy_association`, `scoped` | shipped | |
| other `HasManyOf, Query` methods | HasManyOf, Query: `create_all`, `size` | shipped | |
| other `HasOneOf` methods | HasOneOf: `clear_over`, `set_counted`, `set_new`, `set_over`, `set_tracked` | shipped | |
| other `InsertMany` methods | InsertMany: `returning_with` | shipped | |
| other `InsertMany, Upsert, UpsertOn` methods | InsertMany, Upsert, UpsertOn: `record_timestamps` | shipped | |
| other `Migrator` methods | Migrator: `advisory_lock_id`, `check_imported`, `environment`, `import`, `import_plan`, `internal_metadata`, `ledger_table`, `ledger_table_name`, `table_names`, `unconverted_columns`, `with_advisory_lock` | shipped | |
| other `Query` methods | Query: `ancestors_of`, `cte_materialized`, `cte_not_materialized`, `derived`, `descendants_of`, `inspect`, `pretty_print`, `authenticate_by`, `find_by_token_for`, `find_by_token_for_or_fail`, `select_partial`, `build_many`, `create_with_nested`, `where_values_hash`, `where_values_in`, `find_or_initialize_by`, `first_or_create_many`, `first_or_create_with`, `first_or_initialize`, `first_or_initialize_with`, `try_update`, `update_ids`, `scoping_all_queries`, `excluding`, `excluding_query`, `filter_keys`, `ids_async`, `find_signed`, `find_signed_or_fail`, `find_signed_or_fail_with`, `find_signed_with`, `all_with`, `average_async`, `bare_select`, `calculate`, `create_with_values`, `delete_all_dot`, `distinct_on`, `eager_load_as`, `eager_loading`, `explain_with`, `fifth`, `filter_link`, `first_in_order`, `fourth`, `from_alias`, `from_cte`, `from_query`, `from_raw`, `from_table`, `from_text`, `full_join_as`, `group_by_relation`, `calculate_by_relation`, `group_records`, `in_order_of_unfiltered`, `insert_dot`, `invert_where`, `is_empty_scope`, `join_derived`, `join_lateral`, `join_unscoped`, `joins_sql`, `joins_text`, `last_in_order`, `left_join_derived`, `left_join_lateral`, `left_join_unscoped`, `limit_per`, `limit_value`, `load_keyed`, `maximum_async`, `merge_joined_loading`, `merge_with`, `minimum_async`, `narrow_select`, `offset_value`, `order_values`, `readonly_value`, `reads_alias`, `references`, `references_values`, `reselect`, `right_join_as`, `scope_opt`, `second_to_last`, `select_as`, `source_text`, `strict_loading_off`, `sum_async`, `third_to_last`, `to_dot`, `to_sql_inline`, `unloaded`, `unscope_default_of`, `update_all_dot`, `window`, `with_count_as`, `with_owner`, `with_seeded`, `cache_key`, `cache_key_with`, `cache_key_with_version`, `cache_version`, `force_delete_all` | shipped | |
| other `Savepoint` methods | Savepoint: `savepoint_name` | shipped | |
| other `Savepoint, Transaction` methods | Savepoint, Transaction: `is_joinable` | shipped | |
| other `ThroughManyOf` methods | ThroughManyOf: `build_through`, `discard_built`, `replace_over`, `set_ids_by` | shipped | |
| other `Transaction` methods | Transaction: `handle`, `is_invalidated`, `materialize`, `state`, `uuid`, `uuid_if_computed` | shipped | |
| other `Upsert` methods | Upsert: `on_conflict_expr` | shipped | |
| other `UpsertOn` methods | UpsertOn: `target_where_sql` | shipped | |

### 11.4 Schema

| AR | Loco | Status |
|---|---|---|
| `create_table`, `drop_table`, `rename_table`, `create_join_table`, `drop_join_table`, `add_timestamps`, `remove_timestamps` | same names on `Schema` (`table_name:` / `column_options:` are `join_table(a, b).table_name(..).columns(..)`) | shipped |
| `add_column`, `remove_column`, `rename_column`, `change_column`, `change_column_null`, `change_column_default` | `add_column`, `remove_column`, `rename_column`, `change_column`, `change_column_null`, `change_column_default` (`change_column_default_to`) | shipped |
| `add_index`, `remove_index` | same | shipped |
| `add_reference`, `remove_reference`, `add_foreign_key`, `remove_foreign_key` | same; `polymorphic: true` is `add_morph` / `remove_morph` | shipped |
| `add_check_constraint` (`validate: false`), `remove_check_constraint`, `validate_check_constraint` | `add_check_constraint` (`add_check_constraint_not_valid`), `remove_check_constraint`, `validate_check_constraint` (PostgreSQL) | shipped |
| `columns`, `column_exists?`, `table_exists?`, `view_exists?`, `data_source_exists?`, `data_sources`, `primary_keys`, `indexes`, `index_exists?`, `index_name_exists?`, `foreign_keys`, `foreign_key_exists?`, `check_constraints`, `check_constraint_exists?`, `unique_constraints` | `db.schema()` (§10.7): `columns` / `column` / `column_exists`, `table_exists`, `view_exists`, `data_source_exists`, `data_sources`, `primary_key`, `indexes` / `index_named`, `index_exists`, `index_name_exists`, `foreign_keys`, `foreign_key_exists` / `foreign_key_exists_on` / `foreign_key_name_exists`, `check_constraints`, `check_constraint_name_exists`, `unique_constraints`; typed forms `columns_of::<M>()`, `column_of(M::col)` and friends | shipped |
| `create_enum`, `drop_enum`, `add_enum_value` (`before:`, `after:`, `if_not_exists:`) | same (`add_enum_value_with`) | shipped |
| `execute`, `reversible`, `up_only`, `revert`, `revert SomeMigration` | `execute`, `execute_with_down`, `reversible`, `up_only`, `revert`, `revert_migration(&SomeMigration)` | shipped |
| `db:migrate`, `db:rollback`, `db:migrate:status`, `db:migrate:redo`, `db:reset` | `Migrator::up`, `down`, `status`, `redo`, `reset` | shipped |
| `schema.rb`, `db:schema:dump` | `db.dump_schema(&DumpOptions)`, `dump_schema_versions`; `cargo loco db schema` writes `db/schema.rs` | shipped |
| `db:schema:load`, `db:prepare` | `Migrator::load_schema`, `Migrator::prepare` (§10.9) | shipped |

---

## 12. Where Loco differs from Rails, and why

Calls that look the same and answer or write something else are listed for app developers in `docs/guide/differences.md`.

| # | Rails | Loco | Why |
|---|---|---|---|
| 1 | attributes discovered from the database | the `#[model]` struct | Rust needs the fields at compile time; `cargo loco doctor` compares it with the table (§7.7) |
| 2 | conditions are hashes and strings | typed `Cond<S>` values | a wrong column, type or table is a compile error |
| 3 | `nil` in a hash means `IS NULL` | `is_null()` / `is(None)` | `T` and `Option<T>` are different types |
| 4 | associations load lazily | an explicit query (`post.related(Post::comments)`) or `includes` | every query shows an `.await` |
| 5 | (closed) | `includes` reads each relation with a statement of its own, and by a join when the query names the relation's table, as in Rails | none |
| 6 | loaded-ness is run-time state | the type of the row, `post::With<(..)>` | reading an unloaded relation does not compile |
| 7 | `Post.new(hash)`, errors from the database; an association assigned or built on an unsaved owner (`Member.new.club = club`), read back as an in-memory record | `Post::new()` and `NewPost { .. }` are create shapes, not records; a `Graph` holds an owner and its associated records before the save (§5.2.2), and an association writer is a call on a stored owner (§5.2.1) | a record is a stored row. A missing required column does not compile in `NewPost { .. }`, and is `Error::Validation` before the `INSERT` with `Post::new()` |
| 8 | the record tracks dirty state | `change()` returns a changeset | the model stays plain data, comparable and constructible |
| 9 | `save` vs `save!` | one method returning `Result` | `?` replaces the pair; finders that answer `Option` have an `_or_fail` twin, or `.required()` |
| 10 | a transaction around every save | only a multi-statement write (hooks, touch, dependents) opens one on the pool; a one-statement write sends no `BEGIN` | no extra round trips for plain writes |
| 11 | the connection is ambient, per thread or fiber | the executor in scope is ambient per task: `db.scope(..)`, a transaction block, or in a Loco app the request, job or task sets it; `.on(&e)` names one | a task started with `tokio::spawn` has no scope, and a statement there is `Error::Scope`, not a statement on a wrong connection |
| 12 | `connected_to(role: :reading)` switches roles for a block; a write in it raises `ReadOnlyError` | `db.replica()` and `db.connected_to(role)` are values, for `.on(..)` or a scope; a typed write on them does not compile | the refusal comes earlier |
| 13 | `default_scope` | typed `#[model(default_scope = f)]`; soft delete built in | default scopes leak; the one good use is a feature |
| 14 | polymorphic type is any class name | closed enum | exhaustive `match`, no run-time constant lookup |
| 15 | HABTM hides the join table | `#[has_and_belongs_to_many]` over a join table without a model, and `through` over a join model | the same two spellings; the writers are one proxy, `post.assoc(Post::tags)` |
| 16 | (closed) | `Callbacks::callbacks(chain)` registers Rails' callbacks (`before_validation` to `after_rollback`, `around_*`, `prepend`, conditions); none run on `update_all`, `insert_all` or `delete_all`, as in Rails | none |
| 17 | `update_all`/`insert_all` skip validations | bulk inserts validate; `update_all` does not | values are in hand for inserts; expressions are not values |
| 18 | `insert_all` writes its values into the text of one statement, whatever its size | values are bound; past the bind limit the rows go out in several statements, in one transaction | a statement stays small and its text the same |
| 19 | `where(id: [])` sends `WHERE 1=0` | nothing is sent when the whole filter is false, unless the select list holds an aggregate | the same result, one round trip less |
| 20 | every datetime attribute is read in `Time.zone` | a plain `Timestamp` field is UTC; a zone-aware column has the type `Attr<ZonedAttr>` / `Attr<ZonedTimeAttr>` and reads in `loco_orm::zone::current()`, set by `with_zone` | a column opts in by its type, not by a global switch |
| 21 | a `decimal` on SQLite is a float, and a value it cannot hold is stored changed | the same column; a value that would not read back equal is `Error::UnstorableValue` (§9.2) | an error instead of another number |
| 22 | `char(n)` read as the driver returns it | the same for a plain `String`; `#[column(char = n)]` pads on writes and lookups and trims on reads (§9.3) | opt-in, for legacy blank-padded keys |
| 23 | columns nullable by default in migrations | NOT NULL by default | matches `T` vs `Option<T>` |
| 24 | `schema.rb`, evaluated at run time | `db/schema.rs`, written by `cargo loco db schema`: the migration DSL, compiled into the app and loaded by `cargo loco db prepare` | a dump that does not compile is noticed |
| 25 | migrations run as they are read | recorded operations, checked and rendered before the first statement | irreversible steps and bad names fail before anything runs; a plan needs no database |
| 26 | (closed) | SQLite busy is `StatementTimeout`, as in Rails | none |
| 27 | STI discriminator is any class name | a closed `#[db_enum]` of kinds, `sti(column = .., kinds = [..])` per model, `#[sti_enum]` for the family | exhaustive `match`; an unknown discriminator is `Error::Decode` |
| 28 | operator names `where("votes >= ?")` | `ge`, `le` | Rust's `PartialOrd` names |
| 29 | `format: { with: /regex/ }` | `#[validate(format(with = "regex"))]`, or `format = f` for a function; the pattern is in the syntax of Rust's `regex` | no look-around or back-references, so a match takes linear time |
| 30 | `find_each` on a query with an order warns and ignores the order (`error_on_ignored_order` raises) | the same, with `Db::set_error_on_ignored_order`; a model without a key does not compile | typed precondition |
| 31 | `Model.suppress { .. }`: `save` returns `true` and persists nothing | `db.suppress::<M>()` is an executor; a `create` or `update` through it answers `Err(Error::Suppressed { model })` | a typed write returns the row it persisted, and cannot claim a row it never wrote; the caller (or a hook) that wants Rails' silent no-op matches the error |
| 32 | Ruby class inheritance and class attributes: `Class.new(User)`, `class_attribute :signed_id_verifier`, `assert_same` on the object a subclass inherits | none. A model is one struct; a setting that is per model is a value on the pool (`MessageVerifiers::for_model::<M>`), a token definition belongs to the model it is declared for, and an STI subtype takes its base's callbacks by asking (`chain.inherit::<Base>()`) | a subclass that inherits and overrides a class-level setting is run-time dispatch over class objects; Loco has no class objects, so it has neither the inheritance nor the object identity to assert |
| 33 | `signed_id` / `generates_token_for` write Rails' Marshal/JSON message, base64 inside base64, `--` and a SHA1 or SHA256 hex digest, readable by any Rails app with the secret | a Loco envelope: base64url of `{"_rails":{"message","exp","pur"}}`, `--`, hex HMAC-SHA256, constant-time compare | a token is read only by Loco, with the same secret; behaviour (round trip, refusal by reason, expiry, purpose, rotation) is what is shared, the bytes are not |
| 34 | `primary_key_prefix_type` names every model's key from its table (`topicid`, `topic_id`), read through a global | a model declares its key field; `Schema::primary_key_prefix` names only the column a migration's `t.id()` makes | the key is part of the type, and no global is read |
| 62 | `enum :rating, { low: 0.0, medium: 0.5 }` and `attribute :status, default: 2` are macro calls keyed by names | `#[db_enum(float)]` with `#[stored(0.5)]` per variant, and `#[column(initial = f)]` for the default | the stored value is declared where the variant is, and a default is a function |
| 36 | (closed) | the record `create` answers holds the assigned `decimal`: a value SQLite would change is refused (row 21) | none |
| 90 | `record.id = 2; save!` rewrites a primary key, `UPDATE … WHERE id = <id_in_database>` | `record.change().rekey(Id::new(2)).update()` sends the same statement; `set(Post::id, ..)` on a changeset does not compile | a key change is spelled as one |
| 91 | a failed `save` leaves the unsaved record with its `changed` list (`pirate.save` → false; `pirate.changed == ["parrot_id"]`) | `create` and `update` consume the shape or changeset and return `Err`; the errors of a refused create give a draft of its values back (`errors.record::<Post>()`), and a stored record is untouched | there is no half-saved object |
| 92 | a model's schema is read from the database at first use and cached (`schema_cache`, `load_schema!`, `assert_no_queries(include_schema: true)`); a scope may name a table that does not exist yet | the schema is the `#[model]` struct, so a query loads nothing. Column defaults, `columns_hash` and `column_names` read the table once and keep it, or take it from a dump (`ConnectOptions::schema_cache_path`, `Db::load_schema_cache`) of the database's own schema version; a scope is a function evaluated at call time | follows row 1: the compile-time struct replaces run-time discovery |
| 45 | `touch_later` queues every parent touch for the end of the transaction, whatever callbacks the parent has | a parent with no callbacks queues its touch (`Executor::__later`); a parent with `before_save`/`after_*` hooks or its own `touch` parents is touched at once, inside the write's statements | the touch must run the parent's callbacks and touch its own parents; routing that behind the write's other statements would reorder every verified touch row |
| 75 | `insert_all` / `upsert_all` look the `unique_by` index up by name or columns | the conflict target is typed columns, `.on_conflict((Cart::shop_id, Cart::id))`; one that no unique index covers is `Error::Configuration("No unique index found for ..")`, as in Rails | the target is chosen as columns of the model |
| 76 | `where(id: relation)` with no `select` on a composite-key model raises "Cannot map composite primary key to a single column" (`type-guaranteed:in-query-single-column`) | `in_query` takes a one-column select; a whole `Query<M>` does not compile (probe `ck_subquery_no_select`) | a sub-select is one typed column |
| 60 | `store_accessor` generates `color`, `color_changed?`, `color_was`, `color_change`, `saved_change_to_color`, `color_before_last_save` by string key; `filter_attributes` is mutable class state on `Base` and on each model | a typed `Key` const per accessor and six methods taking it; `filter_attributes` is a macro argument per model plus one process-wide default set through a guard | a key is a field of the typed document, a column is a constant; per-model state is static, so a Rails test that assigns and resets a model's filters uses a second model over the table |
| 61 | `customer.address = nil` on an aggregate without `allow_nil` and `customer.fullname = "x"` with no `converter:` raise `NoMethodError` at run time; `title?` is a method generated per attribute | `compose_none::<V>()` needs `ComposedNil`, `compose_from` needs `Convert<M, In>`: both are compile errors; `row.predicate(Topic::title)` takes the typed column | the value object's contract is a trait, and a column is a marker, never a name |
| 35 | `quote(true)` is `TRUE` on both databases | `raw::quoting::quote` answers the same; a boolean written in place by `to_sql_inline` is `1` / `0` on SQLite, as a bound one is, and `TRUE` / `FALSE` on PostgreSQL | the text shows what the database compares. Test: `loco-orm/tests/suite_i/grp_aw_correlate/bm_features.rs::inline_literals_per_dialect` |

---

## 13. Dialect capability table

| Feature | PostgreSQL | SQLite | On the dialect without it |
|---|---|---|---|
| `lock`, `for_no_key_update`, `for_share`, `for_key_share`, `skip_locked`, `nowait` | yes | no row locks | no clause is written, as in Rails; a write transaction locks the database (`BEGIN IMMEDIATE`) |
| `union`, `union_all`, `intersect`, `except` | yes; a right arm in parentheses | yes; an ordered or limited arm becomes `SELECT * FROM (…)` | — |
| `INTERSECT` after `UNION`/`EXCEPT` | binds tighter | left to right | the left part is wrapped in `SELECT * FROM (…)`, so both read left to right |
| `in_query`, `exists`, correlated subqueries, CTEs | yes | yes | — |
| `distinct_on` | yes | no | `Unsupported` |
| array columns, `contains`, `overlaps`, `any` | yes | no | `Unsupported` |
| `insert_all`, `insert` without `RETURNING` | multi-row `VALUES`, `ON CONFLICT DO NOTHING` | same | — |
| `update_all` / `delete_all` with `limit`, `offset` or joins | `key IN (SELECT key … LIMIT n)` | same | — |
| `case`, `concat`, window functions, aggregate `FILTER`, `as_` | yes | yes | — |
| bitwise `&`, `\|`, `~`, `<<`, `>>`; XOR | `#` | `(a \| b) - (a & b)` | emulated, same number |
| `ilike` / `not_ilike` | `ILIKE` / `NOT ILIKE` | `lower(x) [NOT] LIKE lower(p)` (ASCII folding only; bare `LIKE` is ASCII-ci on SQLite too, as in Rails) | emulated; difference documented |
| `is_distinct_from` / `is_not_distinct_from` | `IS [NOT] DISTINCT FROM` | `IS NOT` / `IS` | same |
| `LikePattern::escape` | `ESCAPE $n` | `ESCAPE ?` | same |
| `enum_native` | `CREATE TYPE` | `varchar` + `CHECK` | emulated |
| `nulls_not_distinct`, index `include` | yes | no | `Unsupported` |
| `Collation::NoCase` | no | yes | `Unsupported` |
| deferrable foreign keys | yes | yes | — |
| isolation levels | all | serializable; `ReadUncommitted` with `shared_cache(true)` | `Error::TransactionIsolation` |
| `statement_timeout` | yes | no | `Unsupported` |
| `schema_search_path` | yes | no | `Unsupported` |
| `concurrently` | yes | no | ignored (no concurrent writers during DDL) |
| in-place constraint/type changes | yes | no | table rebuild (§10.6) |
| `RETURNING` | yes | yes (3.35+) | — |
| recursive CTE, window functions, partial and expression indexes, upsert, row values | yes | yes | — |

Bind limits: PostgreSQL 65,535, SQLite 32,766 per statement. Bulk
inserts are split into statements that stay under it.
**Long lists.** When an `in_list` would push a statement over the limit, the values of its lists are
written as literals instead of placeholders (§4.9.1).

A feature a dialect lacks is never silently approximated except where this table
says so; `Unsupported` is returned by `render` before any statement is sent.
The writer has no third-party panic sites (there is no third-party SQL builder);
the V2 lints cover ours.
Adding a dialect adds a column here and nothing to the API (§1.3 rule 8).

---

## 14. The guide model set

The guide chapters (`docs/guide/*.md`) are compiled as doctests against
`loco_orm::guide::bookstore`, a `#[doc(hidden)]` module behind the `guide` feature that contains the models printed in
`docs/guide/basics.md` §"The bookstore models": `Supplier`, `Account`, `Author`,
`Book`, `Customer`, `Order`, `LineItem`, `Review`, `Picture`, `Employee`, `Tag`,
`Tagging`, with enums `OrderStatus`, `ReviewState` (and `Shop` and `Item`, for the composite keys). Most examples open with hidden
lines importing that module and wrapping the body in
`async fn run(db: &Db) -> loco_orm::Result<()>`, so they prove that they compile; an example with a `main` also runs,
against SQLite in memory.

---

## 15. Diagnostics contract (probes p1–p7)

Each probe must fail to compile with an error whose **first line** names the column
(or relation) and the type, using
`#[diagnostic::on_unimplemented]` on the sealed traits. A marker prints as
`post::__names::votes`. The probes are `tests/ui/p1_*.rs` to `p7_*.rs`, each beside its recorded message
(`.stderr`). The lines below name std and chrono types without their paths, which rustc prints or not by version.

| Probe | Code | Trait that fails | Required first line |
|---|---|---|---|
| p1 | `Post::votes.gt("ten")` | `&str: Operand<post::votes, i32>` | ``column `post::__names::votes` is `i32`; it cannot be compared with `&str` `` |
| p2 | `Post::vots` | — | rustc's own: ``no associated function or constant named `vots` found for struct `Post` in the current scope`` |
| p3 | `Post::filter(User::name.eq("x"))` | `User: Within<Post, _>` | `` `User` is not part of this query (scope `Post`); join it or use a relation condition `` |
| p4 | `NewPost { user_id: id, body: None, votes: None, published_at: None }` | — (E0063 on the struct literal) | `` missing field `title` in initializer of `NewPost` `` |
| p5 | `post.comments()` on a row loaded without it | `L: Has<post::comments, _>` | `` relation `post::comments` is not loaded; add `.includes(Post::comments)` to the query `` |
| p6 | `Post::new().set(Post::title, None)` | `Option<_>: Value<post::title, String>` | ``column `post::__names::title` is `String` and NOT NULL; it cannot take `Option<_>` `` |
| p7 | `Post::created_at.gt(5)` | `{integer}: Operand<post::created_at, DateTime<Utc>>` | ``column `post::__names::created_at` is `DateTime<Utc>`; it cannot be compared with `{integer}` `` |

p3 names the model and the scope rather than the column: the failing obligation is
table membership. p4 is rustc's own message for a struct literal: `NewPost` has a public field per column a
caller may set. `post.comments()` on a plain `Post`, which has no such method, is E0599.

---

## 16. Unverified

What this document says is built and tested, except:

1. **Compile time of a wide model** (§6.1): not measured for a table of 120 columns.
2. **The index behaviour of the JSON path readers** (§9.4): their results are tested on both databases
   (`tests/suite_f/grp_d1838_dy/d643_json_path.rs`), the plans they get are not.
3. **A server that is starting up** (`57P03`, §8): `ConnectReason::NotReady` is mapped by reading the
   PostgreSQL documentation, and no test raises it.
4. **Corpus expressibility** (`docs/corpus-expressibility.md`): classified by
   reading each step's text against this document.

A transaction block's future is `Send` for a concrete `Db`, `Transaction` or `Savepoint`. Through a generic
`E: Transact` it is not known to be `Send`; generic code that must be `Send` takes
`&(impl InTransaction + Primary)` (§7.2).

`#[belongs_to(.., dependent = delete | delete_all)]` (guide §74) deletes the target after the owner's own `DELETE` (`delete`: through the target's delete and callbacks; `delete_all`: one statement). A preload binds at most 10 000 keys per statement and runs one statement per chunk.

`primary_key = field` on a relation: the link compares another column than the key (a target column of a `belongs_to`, an own field of a `has_one`/`has_many`; the relation's `Key` is that column's type). `Relation::is(&target)` is Rails' `where(rel: record)`. `.includes(Rel.optional())` on a `#[polymorphic]` preload reads a gone target as `None`. `has_one`/`has_many(.., touch)` touches the owned rows when the owner is updated, deleted or touched; `Model::touch` also touches `belongs_to(.., touch)` parents.

`Query::count` and `Query::ids` over a query that eager-loads a `has_many` (`eager_load`) count and list each parent once, and a distinct `count` without a window or grouping is `COUNT(DISTINCT key)` (guide §85).
A delete that runs dependents (`dependent` on a `has_one`/`has_many`/`belongs_to`) inside an open transaction runs in a savepoint (guide §86): a dependent that halts or fails takes the owner's own `DELETE` back, as Rails' `destroy` returns false and leaves every row as it was. On a pool the delete opens its own transaction, as before.

A `through` chain that visits one table twice (the source table, a link visited again, or the target's table as a link) reads the earlier visits under the alias `<table>_<n>` in `related`, `includes`, `joins`, `left_joins` and `exists`; the target keeps its own name (guide §92). A scope on a link read under an alias names the alias; a condition that cannot be rewritten (a cast, a `CASE`, SQL text, a subquery) is `Unsupported`. An `exists` over a chain that ends in the outer row's own table reads that table under `<table>_1`.

A create draft (`NewX`) has `attribute(column)`, the value it holds for the column (`None` when unset or NULL; Rails' reader on an unsaved record, guide §103). `Changes::update_in_hook(&db)` (the model's `change()…update_in_hook`) is `update` for the executor a `Callbacks::after_write` receives: it needs only `Executor + Sync`, because the hook runs inside the write's own transaction and a generic hook cannot prove `Suits<M::Write>`; the write is boxed so a hook may update its own model.

A raw row that is a model followed by extra columns is `raw::query::<WithValues<M, (A, ..)>>(text)`: the model's columns by name, and the last one to eight columns as a tuple, or a `#[derive(Row)]` struct by name (`.model`, `.values`; Rails' virtual attributes from `find_by_sql`, guide §100).
`Query::build` / `build_many` start an unsaved `Built<M>` over the query's scope (Rails `relation.new`); `Built::get` reads a value and `Built::validate` is `valid?`. `first_or_initialize` and `find_or_initialize_by` answer `OrNew<M>` (`Found` or `New`); `find_or_create_by` is Rails' `find_by || create_or_find_by` (`relation.rb`), and `find_by` is `take` (no implicit `ORDER BY`), so a row committed between its read and its insert is read back. `Grouped::records()` reads a grouped query as whole records (guide §101).

A relation scope joined under an alias (`join_alias`, `left_join_alias`, a scoped link of a `through` chain read twice) names the alias in its `ON`; a relation joined again with the same table, alias and condition is one join; `joins` / `left_joins` read a target an earlier join already reads under Rails' alias, `<relation plural name>_<table>` (`welcome_posts_authors`); a `has_one` / `belongs_to` preload keeps the first row per owner before its nested loads (guide §97).

A habtm (or `through`) join from a table read under `from_alias` reads its join table as Rails does, `<join_table>_<parent>_join` (`categories_posts_posts_join` under `from_alias::<CategoriesPosts>()`), since the alias takes the join table's own name.
`#[polymorphic(A, B, counter_cache = col)]` (guide §99) keeps the count column `col` that every target carries: a create adds 1 to the target the reference names, a delete subtracts 1, a move subtracts from the old and adds to the new, and the parent's `#[lock_version]` moves with it; `has_many(.., as = x, counter_cache = col)` names the column for `reset`. `Query::merge` takes the merged query's `from_query` when the receiver has none; a merged join to a table the query already reads is read under the alias `<table>_<source table>` (a condition on the aliased table refuses the query: `Error::Unsupported`); an aggregate-only select over an empty set is sent (`COUNT(*)` is `0`), while `Query::sum` / `count` / `minimum` / `maximum` / `average` send nothing over one.
Deleting the join rows of a `has_many … through` (`post.tags.delete(tag)`, `clear`, `replace`) moves the counter a join model with `counter_cache` keeps on its owner (guide §102). `#[validate(numericality)]` fails a NULL number column of a number type (`i16`, `i32`, `i64`, `f32`, `f64`, `Decimal`) and a text that is no number with `ErrorKind::NotANumber { value }` (`not_a_number`, "is not a number"; `value` is `None` for NULL).

A relation scope's `unscope(column)` / `unscope(Clause::Where)` acts on the target's default scope (guide §104): `has_many :all_bulbs, scope = |q| q.unscope(Bulb::name)` reads past `Bulb`'s default `name` condition in `related`, `includes`, `eager_load` and `joins`; `Clause::Where` drops every default condition but keeps the owner key (the link's `ON`); `rewhere` replaces it.
`Query::excluding(records)` / `excluding_query(query)` (Rails `excluding`, `without`), `Query::in_order_of(column, values)` / `in_order_of_unfiltered` (Rails `in_order_of`, `filter: false`: `WHERE c IN (..)` and `ORDER BY CASE WHEN c = v THEN n .. END`, `None` is NULL; the free `in_order_of` of §4.3 is not built: the method also filters) and `delete_all` over a composite key (`(a, b) IN (SELECT a, b ..)`) or a grouped query (guide §98).

A `has_many … through` that names `counter_cache = col` keeps that count of the owner for a `dependent` unlink (guide §105): a `delete` / `destroy` with `dependent = delete` (Rails `dependent: :destroy`) or `dependent = nullify` takes the join rows off `col`; any other unlink (`delete`, `clear`, `replace`) takes the join model's own `belongs_to` / `#[polymorphic]` counters down, as Rails' `delete_all` plus `update_counter` does. A through over a polymorphic source (`source_type`) writes the target's type next to its key in the join row (`create`, `push`, `replace`, `delete` find only the join rows of that type); a relation scope that unscopes a column (`-> { unscope(where: :skimmer) }`) takes the target's default-scope conditions on it off the link, and one that unscopes `:order` drops the order of the links before it; `distinct.sum(col)` / `distinct.average(col)` are `SUM(DISTINCT col)` / `AVG(DISTINCT col)`.
A relation scope that calls `reorder` replaces the order the link already has (the target's default scope) in `related`, `includes` and every other reader of the link; `order` in a scope still adds a term after it (guide §106).

An `eager_load` whose tree reads a table the statement already reads (the root included) joins it under Rails' `alias_tracker` name, `<relation plural name>_<parent table>` and then `_2`, `_3` (guide §136): each include reads its columns and match marker from its own alias; typed columns keep naming the first visit; `Person.eager_load(primary_contact: :primary_contact)` reads `primary_contacts_people` and `primary_contacts_people_2`; `eager_load_as` names a first-level self-join by a typed alias instead.

`Query::eager_load_as::<A, R, _>(rel)` (guide §114) is `eager_load` of a single-link relation whose target table the query already reads: the target is `LEFT JOIN`ed under the alias type `A` (`A: TableAlias<Model = R::Target>`), its columns and match marker are read from the alias, and `A::col(..)` names it in filters. A relation scope that joins is read by `includes`, `related`, `exists`, `joins` and `eager_load`: preload and `exists` keep the scope's conditions in `WHERE`; `joins` / `eager_load` keep the conditions on the link's table in its `ON` and write the rest in the `ON` of the scope's last join (Rails `JoinAssociation`); a scope join over a table the statement already reads is `Unsupported`; `dependent` / write paths refuse scope joins.

What Rails refuses, loco-orm refuses (guide §120): `first`, `last`, `first_n`, `last_n`, `nth`, `nth_last` and `Model::first` / `last` need `M: Ordered` (a key or an `implicit_order`), so `Edge.all.first` on a `key = none` model does not compile and `first_in_order(order)` / `last_in_order` name the order; the writers of a `through` (`push`, `create`, `replace`, `delete`, `clear`, `set`, ..) need `R::Via: ThroughSource` (a `belongs_to` source, a polymorphic `source_type` or a nested through, which answers `Error::Unsupported`), so a `has_many` / `has_one` source has none; an upsert is `Copying` (`update(cols)`, `update_only:`) or `Setting` (`set`, `on_duplicate:`), never both; a `has_one` / `has_many` `foreign_key` (and the default `<owner>_id`) is the target's typed column constant, so a column the target lacks does not compile; a relation named like a model verb (`becomes`, `unscoped`, `touch`, `assoc`, ..) is refused by the macro. an upsert's `on_conflict` target must be the primary key or a unique index or constraint (read once per pool): otherwise `Error::Configuration("No unique index found for ..")` before any statement.

`Graph::targets(relation)` (guide §145) reads the records attached under a relation of a graph being built, oldest first, before the save: each is an `Attached` draft (`new_record`, `marked_for_destruction`, typed `get(column)`), never a model value. Nothing is read from the database.

### 10.12 Migration files on disk

`Migrations::from_dir(dir)` / `from_dirs(&[dir, ..])` list `<version>_<name>[.<scope>].rb|rs` files (subdirectories too, merged by version; a repeated version or name is `Error::Configuration`). The migrations they make do nothing when run. `copy_migrations(dest, &[(scope, dir)], CopyOptions)` is `ActiveRecord::Migration.copy`: numbered after the destination's last version (`.at(now)`, `.sequential()`), `<version>_<name>.<scope>.<ext>`, a provenance comment after magic comments, names already present left out (`on_skip`, `on_copy`).

### 10.13 Prepared-statement registry

`Db::prepared_statements() -> Vec<String>` (LRU order, bounded by `statement_cache_capacity`) and `Db::clear_statement_cache()` (registry and driver cache of each idle connection). Recorded where the query-log comment is written, so the key is the SQL as sent.

### 4.12.1 The result object (follows §4.12)

`raw::select_all(sql).bind(v).run()` returns a `ResultSet`: `columns()`, `rows()` (`Vec<Vec<Cast>>`, `Cast` = `Null | Int | Float | Text`, read by the value's storage class on SQLite (NULL, integer, real, text), else as integer, then float, then text), `len()`. `ResultSet::new(columns, rows, types)` builds one by hand. `CastType` (`Integer`, `Float`, `Identity`) casts a column: `cast_values()`, `cast_values_with(&[(column, type)])`, `cast_column()` (the flat form of a one-column result, `None` for another width), `column_type(name)` (`Identity` for a column without a type). A statement that returns no row has no column names.
`ResultSet` also reads as Rails' `ActiveRecord::Result`: `includes_column(name)`, `to_a()` / `first()` / `first_n(n)` / `last()` / `last_n(n)` / `iter()` (an `ExactSizeIterator`) over `ResultRow`s (column name to `Cast`, in column order; a repeated column name keeps its first place and its last value), `column_indexes()` (a repeated name keeps its last position), `column_types()` (only columns given a type), and `with_affected_rows(n)` / `affected_rows()`. `Clone` is `dup`.

### 10.14 The schema cache file

`DatabaseTasks::cache_dump_filename(config, arg)` picks the path: the argument, else `DbConfig::schema_cache_path` (an empty string is a path, as in Ruby's `||`), else `<db_dir>/schema_cache.yml` (`<db_dir>/<name>_schema_cache.yml` off the primary). `dump_schema_cache(db, path)` writes loco-orm's own YAML (not Rails' Marshal-shaped file): `version:` (the schema version of the database), then `tables:` keyed by quoted table name, each with `primary_key`, `columns` (`name`, `type`, `null`) and `indexes`. `clear_schema_cache(path)` removes the file; a missing file is fine. File errors are `Error::Io { path, kind, message }` (code `io`).

### 10.15 `remove_column` and indexes

On PostgreSQL `remove_column` drops every index that contains the column. On SQLite, where the table is rebuilt, an index over several columns stays on the ones that are left, under its old name, as Rails' SQLite adapter does; one on that column alone, on an expression, or whose `WHERE` reads the column goes.

### 10.16 Compatibility levels

`Change::compat()` (default `Compat::Current`) and `Schema::compat` select a Rails `Migration[x]` level, `V4_2` to `V8_1` (the current one); each level also applies the older levels' overrides (`migration/compatibility.rb`): 4.2 timestamps null and `references`/`morph` unindexed, 5.0 integer `id`/`references`/`morph`, 6.0 a polymorphic reference's index named after its columns, 5.2 timestamps without precision, 6.1 no default datetime precision, 7.0 unchecked long names, unshortened index names and immediate foreign keys, 8.0 `remove_foreign_key(to_table)` skips the column match.

### 10.17 Adapter tasks

`DatabaseTasks::register_task(pattern, Arc<dyn AdapterTask>)` is Rails' `register_task(/pattern/, klass)`: the task whose pattern the URL scheme contains handles `create_with`, `drop_with`, `purge_with`, `charset_with`, `collation_with`, `structure_dump` and `structure_load`. A later registration wins over earlier ones and over the built-in SQLite and PostgreSQL tasks; an adapter with none is `Error::Configuration`. `DatabaseTasks::migrate` clears the schema cache afterward (`schema_cache.clear!`); `version_check(fn)` replaces the target-version check (Rails stubs `check_target_version`).

### 10.18 Migration lock and versions

The migrator holds PostgreSQL advisory lock `crc32(current_database) * 2053462845` (`advisory_lock_id`, `Migrator::advisory_lock_id`), Rails' `generate_migrator_advisory_lock_id`: two migrators of one database exclude each other whatever their schema. `Migrator::with_advisory_lock(|lock| ..)` runs a block under it; a lock that is not there to release is `Error::ConcurrentMigration` (`ConcurrentMigrationError`, label `migration_locked`, as `MigrationLocked`). `Compat::version()` is the Rails release a level is (`Migration.current_version` is `Compat::Current.version()`); `Schema::compat_level()` reads the level back; `TableBuilder::table_name()` is Rails' `t.name`. `Schema::datetime_type` and `DumpOptions::datetime_type` set `datetime_type` for one migration or one dump; the dump writes `t.datetime` for a zoned column and `t.timestamp_naive` for a naive one while it is `Timestamptz`. `DumpOptions::force_cascade()` writes `create_table_force_cascade`.

### 4.9.1 Statements past the driver's variable limit

A statement that would bind more than `SqlDialect::BIND_LIMIT` variables (the driver's limit: SQLite 32766, PostgreSQL 65535; Rails' `bind_params_length` is 999 on SQLite) is rendered again with the values of its `IN` lists written as literals, and when it is still past the limit with every value as a literal.

### 4.9.2 Trimmed JSON

`Serializable::new(&model).only(..).except(..).include(rel, Spec)` renders a model's serde output with Rails' `serializable_hash` options, columns and relations named by typed constants. `Serialized<T>` writes the empty document as NULL.

### 4.9.3 App-defined column coders

`Coded<C>` is a `text` column read and written by the app's own `Codec` (`dump(&Value) -> Option<String>`, `load(Option<&str>) -> Result<Value, String>`): Rails' `serialize :x, coder: C` and a custom attribute type over a text column. A `None` dump writes SQL NULL; a `load` error is a decode error that names the column. The model field is `Option<Coded<C>>`, the value is `.0`; the column compares and binds as text. Dumping runs when the statement is built, so an assignment alone never calls the coder.
### 4.9.2 Drafts from a record and table-name settings

`Model::new_from(&record)` is a create shape holding every column but the key and the record timestamps (Rails `dup`); the create shape is `Clone`. A column whose value equals its `#[column(initial = f)]` is not a change of a new record (`will_save_change_to`). `#[model(table_prefix = "..", table_suffix = "..", singular)]` shape the derived table name (`<prefix><name><suffix>`, `singular` keeps the singular); an explicit `table = ".."` is used as written. `Callbacks::before_save_in(draft, op, db)` is a `before_create`/`before_update` that receives a `Primary` executor and may write other rows; an `Err` stops the write, and a hooked update inside a transaction runs in a savepoint so the hook's rows go back with it. `Callbacks::before_commit_in(&self, op, tx)` writes inside the committing transaction (before the COMMIT, once per row) and `Callbacks::after_commit_in(&self, op, db)` writes on the pool after it; they take concrete `&Transaction`/`&Db`, and a write made by `after_commit_in` runs its own hook, so a model guards by `op`.

Built rows: `Built::read(col)` reads an unsaved built row as a record: the value the shape sets, else the zero of a `NOT NULL` column with a database default (`#[column(default)]`), else `None`; `get` answers only the set values (guide §159). `Build::unsaved(&db)` reads the table's literal defaults for the columns the shape leaves out, of every column type a model can have; a time without an offset is a wall time in the pool's `default_timezone`, and a default the database computes (`now()`) is `None`, as in Rails.

Scoped nested create: `Query::create_with_nested(Parent::children, params)` is Rails `create_with(children_attributes: [..])`; `.create(new)` merges the relation's pinned values under `new` and saves the parent with its children, `.find_or_create_by(cond, new)` creates only on a miss (guide §158).

Date parts: `sql::extract(DatePart::Year, col)` is Arel `Extract`; it renders `EXTRACT(<PART> FROM x)` on PostgreSQL, as Arel's ToSql does, and `CAST(strftime(..) AS INTEGER)` on SQLite, which has no `EXTRACT`. The calendar date is `date(x)`. Typed `i64` nullable and sent as written, so PostgreSQL's `numeric` needs `cast::<i64, _>(..)` to read (guide §166).

Lateral joins: `Query::join_lateral::<N>(select, cond)` / `left_join_lateral` render `JOIN LATERAL (select) AS "<N::TABLE>" ON cond` on every dialect, as Arel's ToSql does. PostgreSQL runs it; SQLite rejects it at run time, as in Rails (guide §170).
`Query::narrow_select` / `Query::reselect` / `Select::merge_select` (guide §169): a scope may narrow the select list; `select` appends to it, `reselect` replaces it, `count` counts its single column, whole-record reads of a narrowed query are `Error::Configuration`; `merge_select` appends the merged projection and reads `(T, T2)`.
`Select::eager_load` / `Select::includes`: a projected select may join a relation (`eager_load`); `includes` is a documented no-op on a projection.
- Polymorphic change tracking (guide §162): `change.morph_changed(Model::field)` and `saved.morph_previously_changed(Model::field)` answer Rails' `author_changed?` / `author_previously_changed?` over a `#[polymorphic]` field's key and kind columns.
- Values a column type refuses (guide §162): `AttributeType::try_serialize` (default `Ok(serialize(..))`) may return `Err`; the value is then held as the model's value (`Bind::Held`), so it can be reassigned and read back by `Changes::attribute`, and only the write (or a rendered query) fails with `Error::Configuration`.
`Query::reads_alias::<A>()` (guide §161) declares that the statement reads an auto-aliased second visit of an eager-loaded table as the `alias!` handle `A`, so `A::col(..)` may filter and order on it; it adds no join and fails the query when no eager join of that table carries the alias.
`Query::group_by_relation(relation)` (guide §162) groups by the foreign key of a `belongs_to` (every column of a composite key) and answers `Vec<(Option<Target>, i64)>`: the grouped `COUNT(*)`, then the target records the keys name, `None` for a NULL key or one that names no record (Rails `Model.group(:association).count`); a `through` relation is `Unsupported`. `Query::calculate_by_relation(relation, aggregate)` answers `Vec<(Option<Target>, P::Output)>` by the same rules (Rails `group(:association).sum(..)`). `Grouped::size()` is `COUNT(*)` per group whatever the select list holds (Rails `group(..).count(:all)`).

### 4.6.2 An extra projection beside eager-loaded records

`Query::all_with(projection)` on an `eager_load` query reads `projection` first, then the records and their loaded targets, in one statement, and answers `(record, value)`: the value is that of the parent's first joined row. A `limit`/`offset` window cuts parents (the usual distinct-key pre-read).

### 4.6.1 `CUBE`, `ROLLUP` and `GROUPING SETS`

`group(cube((a, b)))`, `rollup(..)` and `grouping_sets(..)` (in `loco_orm::sql`) group by several dimensions at once; `together((a, b))` is one parenthesised dimension (`CUBE ((a, b), c)`). PostgreSQL only: SQLite fails with `Error::Unsupported` naming the clause.
Self-joined eager links under a limit (guide §161): `eager_load` of a `has_many` plus one `eager_load_as::<A, _, _>` per self-joined `belongs_to`, filtered on the alias's columns, takes the two-statement limited-ids shape; no new API (eager_test L1019).
Refusing writes (guide §172): `db.preventing_writes()` wraps an executor in `PreventWrites`; any statement whose first keyword is not a read word (`SELECT`/`WITH`/`EXPLAIN`/`SHOW`/`PRAGMA`/transaction words/`SET`, after comments and parens) is `Error::ReadOnly`; `is_preventing_writes()`, `is_read_statement(sql)`.
PostgreSQL value types (guide section "PostgreSQL value types"): `loco_orm::pg` holds `PgRange<T>`, `Hstore`, the geometric types, `Money`, `Inet`/`Cidr`/`MacAddr` and `Infinitable<T>` as column types, with typed operators (`RangeOps`, `HstoreOps`, `GeometricOps`, `NetOps`) and `t.int4range(..)`-style migration columns; every one is `Error::Unsupported` on SQLite.
Connection URLs as values (guide §173): `DatabaseUrl::parse` (adapter enum, percent-decoding, sqlite path forms, `user`/`password`/`dbname` query keys), `.over(base)` merge, `DatabaseConfigs::resolve(env, url)` with the URL passed as a value.
Pool keys as values (guide §174): `PoolSettings::from_pairs` (Rails defaults; nil/false/0/-1 meanings; `pool` alias; Ambiguous-configuration errors), `max_threads()`, `max_queue()`, `apply(ConnectOptions)`.
hstore arrays, citext and bit strings (guide §182): `HstoreArray` (`hstore[]`), `Citext` and `BitString` (`bit(n)` / `bit varying(n)`, bound as `varbit`) are `loco_orm::pg` column types with `t.hstore_array`, `t.citext`, `t.bit(name, n)`, `t.bit_varying(name, n)` migration columns; `Unsupported` on SQLite.
Pool counters and keepalive (guide §183): `PoolStatus::waiting` counts callers blocked in `acquire`/transaction `BEGIN`; `ConnectOptions::keepalive_interval` runs a timer pinging idle connections and closing dead ones (`PoolSettings` `keepalive` sets it); flush and prepopulate are `Db::flush_idle` and `Db::prepopulate`.
SQLite config and structure dump (guide §202, §203): `structure::{dump,load,purge}` with ignore tables/schemas, `charset()`/`collation()`; `ConnectOptions::read_only`, parent-directory creation, `Db::database_exists`.
Database tasks (guide §213): create/drop return acted-or-not, Postgres create options, `database_exists`, `charset()`/`collation()` verified on both dialects.
PostgreSQL intervals (guide section "PostgreSQL intervals"): `loco_orm::pg::PgInterval` (months, days, microseconds) is an `interval` column type with `t.interval(..)`; PostgreSQL only, `Error::Unsupported` on SQLite.
Schema-qualified enum types (guide section "Schema-qualified enum types"): enum DDL and `enum_native` columns accept `"schema.type"` names; PostgreSQL only, nothing on SQLite.
Range functions and set operators (guide section "Range functions and set operators"): `RangeOps` adds `is_empty`, `lower_bound`, `upper_bound`, `union`, `intersection`, `difference` and `merge` over any `PgRange<T>` expression; PostgreSQL only, `Unsupported` on SQLite.
Infinity and BC dates (guide section "Infinity and BC dates"): `Infinitable<Date | NaiveDateTime | Timestamp>`, and `InfinitableZoned` for a zone-aware column, write years before 1 as `... BC` (chrono year 0 is 1 BC); float infinities and NaN round-trip; `between`, `eq` and `update_all` take `Infinitable` values. PostgreSQL only.

Money sums and defaults (guide section "Money sums and defaults"): `sum(col)` over a `Money` column returns `Option<Money>`; `t.money(..).default(Money(..))` renders a typed default. PostgreSQL only.

Serial and identity columns (guide section "Serial and identity columns"): `t.integer(..).identity()` declares a non-key identity column (PostgreSQL; `Unsupported` on SQLite); schema reflection sets `DbColumn.serial` for `serial`/`bigserial` columns and leaves it false for `IDENTITY`.

Citext unique index: a case-insensitive duplicate on a `citext` unique column is refused (test over the `Citext` type).
hstore keys and edits: `has_all_keys`, `has_any_key`, `merge`, `without_key` on hstore columns, `Hstore` helpers; update_all edits keys in place (PG only, SQLite `Unsupported`).
SQLite connection settings: shared cache, read uncommitted and strict strings are supported; `tests/suite_f/grp_d1838_dy/d970_sqlite_config.rs` checks them with encoding and `lock_timeout`.
PostgreSQL type reflection: `DbColumn::pg_kind() -> Option<PgKind>` names each PG-only type (point .. daterange, bit, citext, hstore); `array` flags arrays.
tsvector, domains and advisory locks (guide §515, §228): `Tsvector` (`t.tsvector`, text form, positions/weights kept), `create_domain`/`drop_domain` migration ops (PG only), tests for the existing `Connection::advisory_lock`/`release_advisory_lock`; loco-orm-level tests `d1151_tsvector`, `d1152_pg_domain`, `d1153_advisory_lock`.
PostgreSQL type reflection: `DbColumn::pg_kind() -> Option<PgKind>` names each PG-only type (point .. daterange, bit, citext, hstore); `array` flags arrays. An array column keeps the length and the precision of its element (`varchar(10)[]`, `timestamp(3)[]`) in migrations and in the schema dump (D4552).
tsvector, domains and advisory locks (guide §183): `Tsvector` (`t.tsvector`, text form, positions/weights kept), `create_domain`/`drop_domain` migration ops (PG only), tests for the existing `Connection::advisory_lock`/`release_advisory_lock`; loco-orm-level tests `d1151_tsvector`, `d1152_pg_domain`, `d1153_advisory_lock`.
Encrypted ignore_case: `IgnoreCase<Folded, Original>::{pair, query, queries, read}` ties the downcased queryable column to its `original_*` sibling.
Encryption row tests: `tests/suite_e/grp_correlated_d176/crypto_messages.rs` (16) and `tests/suite_f/grp_d1838_dy/d973_unencrypted.rs` (2) cover message, properties, serializer and `support_unencrypted_data` rows.
Protected mode: `protecting_encrypted_data` refuses writes that set an encrypted column (Validation) and `encrypt`/`decrypt` (Configuration).
Encrypted unique: unique validation on a deterministic encrypted column matches current, previous-scheme and clear-text stored forms (`IN` over `EncryptedColumn::stored_forms`).
Custom codecs: `TextCodec` (`Scheme::codec`, `previous_codecs`, `FIXED`) and `ContentCodec` replace the content encryptor; `Encrypted::previous_scheme_count`.
Encryption row ports: `enc_rows_*.rs` in `tests/suite_b`, `suite_c` and `suite_h` name one test per Rails test; impossible-by-type cases are in `tests/enc_rows_*.impossible.txt`.
Encryption compile-fail tests: seven impossible-by-type cases are `tests/ui/encryption__*.rs` probes with recorded diagnostics.
Encrypted string attribute names: `Model::column_named(name)` returns a `DynColumn` whose `eq`/`eq_text` apply deterministic encryption.
Encryption declaration listeners: `on_encrypted_attribute_declared` fires once per encrypted column when first registered.
Encrypted dump/load: `Encrypted<S>` serializes its ciphertext and deserializes by decrypting.
PG array fix: `Vec<Box2D>` binds with the `;` element delimiter (`box[]`). A reassigned NaN is not dirty.
Structure dump: `StructureDump::{search_path,all_schemas,driver_flags}`, `StructureLoad::driver_flags` (flag maps keyed by `Dialect`).

Distinct order columns: on PostgreSQL a `distinct()` select appends every order expression missing from its select list as `alias_N` (Rails `columns_for_distinct`).
Truncate: `DatabaseTasks::{truncate, truncate_tables, truncate_model::<M>}` empty and restart identity for chosen tables.
- array mutation is copy, edit, set: `row.change().set(Post::tags, edited_copy).update()` is dirty-checked against the record and persisted; `<<` on an attribute is not tracked.
Encrypted clean-text candidate: on a `DOWNCASE` scheme `Encrypted::candidates` downcases the plaintext candidate like Rails' clean-text previous type.
Vault corpus app: `loco-orm-corpus/apps/vault` runs encrypted-attribute steps against ActiveRecord on SQLite and PostgreSQL.
PG array rows: `Vec<Vec<T>>` and `Vec<Option<T>>` carry the Rails multi_dimensional and contains_nils cases; no new API.
PG partial rows: reset on a text key, cursors under preventing_writes, Option<Cidr> dirtiness, reflected tsvector/ltree and Infinitable float/datetime update_all are pinned in cw_pg_partials; no new API.
- a plain `Timestamp` attribute is a UTC instant and an offset time converts with `with_timezone(&Utc)` before it is set; a zone-aware attribute is `Attr<ZonedAttr>` (guide §525).
- DECLARE, MOVE, FETCH and CLOSE are reads under `preventing_writes()`; an INSERT in the same guarded transaction is `Error::ReadOnly`.
- `Fixtures::encrypted::<S>(column)` and `join_table`/`join_table_in`/`join_source_ref`/`join_target_ref` take typed columns/relations (no raw table/column strings).
- `render/ddl.rs` and `render/sql.rs` are pinned by a lib-level golden DDL transcript (`render/testdata/st_ddl_golden.txt`) and sink/normalise unit tests, so `cargo mutants --lib` kills their branch mutants.
- `sti(column = kind, kinds = [..], base = Base)` on a subtype lets `has_many(.., as = field)` / `has_one(.., as = ..)` read the polymorphic rows of its base (Rails `polymorphic_name` is the base class name); `tests/suite_f/grp_xc_xe/xe_sti_morph_has_many.rs`, guide §550.
- `chain.autosave(relation)` also positions the `accepts_nested_attributes_for` entries among the `after_create` / `after_update` callbacks (they were written after `after_save`); `chain.dependents()` positions the `dependent` cascade among the `before_destroy` callbacks (Rails: where the association is declared); a destroy queues its commit / rollback callbacks before its dependents' (Rails adds the record to the transaction when the destroy starts); `tests/suite_f/grp_xc_xe/xe_callback_order.rs`, guide §546.
- a soft `delete` keeps `has_and_belongs_to_many` join rows (it is an UPDATE; `restore` returns the labels); `force_destroy` removes them; bulk `delete_all` on a soft model moves no counter cache (Rails `delete_all`). Test `tests/suite_k/grp_xf_z1/xj_trial.rs`; guide §115.
- `Schema::create_materialized_view` / `drop_materialized_view` (PostgreSQL only; skipped on SQLite), `Db::refresh_materialized_view::<M>(concurrently)` (`Unsupported` on SQLite), `SchemaDump::views` (`DbView`) written after the tables, PG `views()`/`view_exists` include materialized views (Rails relkind v, m). Test `tests/suite_k/grp_xf_z1/xj_views.rs`; guide migrations §3.9.
- `#[column(normalize = f, apply_to_nil)]` on an `Option` column: `f: fn(Option<T>) -> Option<T>` also runs for an explicit NULL write and for `Model::normalize_<field>(None)`; finders normalize through it as `Some`. Test `tests/suite_k/grp_xf_z1/xj_trial.rs`; guide §537.
- `#[model(alias_attribute(a = "col"))]` generates the const `Model::a` (the column's type, so conditions, order, group, select and dirty tracking take it) and the setter `a(..)` on the create shape and the changeset; no reader method (it would clash with the const). Test `tests/suite_k/grp_xf_z1/xj_trial.rs`; guide §68, §165.
- `Error::Stale { model, key, action }` (`update`, `destroy`, `touch`: Rails `attempted_action`); `Connection::advisory_lock_wait(key)` (`pg_advisory_lock`, PostgreSQL only, `Unsupported` on SQLite). Tests `tests/suite_k/grp_xf_z1/xj_trial.rs`, `tests/suite_d/grp_st_w4/w2c_locking.rs`; guide §12.1, §228.
- `has_many x, strict_loading` guards the association (Rails): a lazy `related(..)` fails with `Error::StrictLoading`, an `includes(..)` preload reads and its rows are not marked (`Relation::STRICT_LAZY`); `strict_loading_by_default` models are strict as plain records (`Model::STRICT_BY_DEFAULT`: `None` follows `set_strict_loading_by_default`, `Some` wins over it); `Db::set_action_on_strict_loading_violation(StrictLoadingAction::{Raise,Log})` and `Db::on_strict_loading_violation`. The query-level `strict_loading_n_plus_one()` is removed; `Record::strict_loading_n_plus_one()` is Rails' `strict_loading!(mode: :n_plus_one_only)` (lazy reads allowed, a has_many's rows strict however they are read, a belongs_to's or has_one's row in the same mode; `NPlusOneRecord`). Tests `tests/suite_b/grp_a1_au/ar_strict_declared.rs`, `tests/suite_k/grp_xf_z1/xj_trial.rs`; guide §353.
- a row read lazily through a relation declared `inverse_of = other` (`record.related(rel)`) carries the record it was read through in the inverse slot, as a preload does, so `child.parent()` sends no statement (`Inverse::lazy(owner, ..)`, `Cardinality::lazy_seed`); `with_owner` is no longer needed. Automatic inverse detection and a filled polymorphic inverse need cross-model knowledge a macro lacks: explicit `inverse_of` stays the form. Test `tests/suite_g/grp_in_m/inverse_related_find.rs`; corpus app `inverses`.
- the polymorphic inverse is filled: rows read through an `as =` relation carry their `#[polymorphic]` reference (`MorphSeed`, `SeededMorph`, `PolymorphicSeeded`), so `note.subject()` after loading notes through the owner sends no statement.
- `belongs_to(x: X, required)` with no `foreign_key` checks `x_id` . `Query::unloaded()` drops a load list; `first_or_create` works over any load list. Corpus app `hasone`; test `tests/suite_k/grp_xf_z1/xj_required.rs`.
- `t.serial` / `t.bigserial` / `t.smallserial` / `t.ltree` (guide §531): PostgreSQL columns; `dump_schema` writes a column drawing from its own `<table>_<column>_seq` as the serial shorthand and keeps a foreign `nextval(..)` default; `remove_index` takes a schema-qualified index name (Rails `schema_statements.rb:570`), a schema that differs from the table's is `Error::Configuration`.
- `Routed::transaction` and `DatabaseSelector` (guide §532): a transaction on a role's pool whose writes are `Error::ReadOnly` for a reading role or a `preventing_writes` scope; `DatabaseSelector::{new, after_write, reads_from_primary, role, scope}` is Rails' resolver delay and last-write timestamp as a caller-held value.
- `Chain::prepend` and one list per event for before/around/after (guide §533): `before_save` and `around_save` run in the order written (not before-then-around), `prepend: true` is `chain.prepend(|c| ..)`, every `after_*` runs from the front of the list as Rails does; a halt in `before_validation` is `Error::Validation`, a halted write displays as "Failed to save the record", `Validation failed: ` has a capital V.
- `Key::text_json` and a NULL `Serialized` `attribute_was` (guide §534): per-key dirty tracking for `store` over a text column; a NULL serialized column is the empty value for `attribute_was` too.
- `create_join_table` column names use Rails `singularize`: `people_tags` has `person_id`.
- `Chain::dependents()` and the dependents-first destroy order (guide §546); a `belongs_to` dependent is not `destroyed_by_association`.
- `Encrypted::from_utf8_lossy` (forced UTF-8 with replacement, Rails `encryptor.rb:179-180`); `ConnectOptions::pragma` refuses a `journal_mode`, `synchronous`, `journal_size_limit`, `mmap_size` or `cache_size` value Rails rejects (guide §522).
- `EnumLabels` on `#[db_enum]` (`label`, `from_label`, `LABELS`) and `validate::enum_label` (Rails `validate: true`); guide §522.
- `expr::avg_distinct_decimal`; a SQLite `REAL` read as `Decimal` keeps 16 significant digits (Ruby `Float#to_d`); guide §522.
- `ExplainOptions`, `Query::explain_with`, `explain_collected_with` (Rails `explain(:analyze, ..)`, PostgreSQL; SQLite ignores); guide §522.
- a `#[column(generated)]` field is not refreshed by `update` (kept as loaded) and reads NULL after an insert on SQLite, as Rails; guide §522.
- SQLite stores and reads a `Time` column as Rails does (`2000-01-01 HH:MM:SS[.ffffff]`, bare time still read); guide §522.
- a required column of a `new_from` copy takes a new value; a `#[lock_version]` model starts at 0 in `new()`/`column_defaults()`; `becomes_as_changes` from a NULL discriminator; guide §522.
- `sum`/`minimum`/`maximum`/`average` over a relation with `limit(0)` or an offset above 0 find no row (Rails keeps both on the statement, where they bound the one aggregate row); a limit above 0 still aggregates every row; guide §522.

Association corpus findings: `exists` / `missing` / `any` over a relation whose target is the owner's own table read the target under `<table>_1` (Rails `where.missing(:apprentices)`); `HasOneOf::set_new(new)` is `owner.badge = Badge.new(..)` (old target leaves as `dependent` says, then the insert); a has_many collection `destroy` / `destroy_all` / `replace_with` is not `destroyed_by_association`; `Query::find_each` / `find_in_batches` hand over the loaded value of the query's `includes` / `eager_load`; `#[has_many(.., strict_loading)]` refuses the lazy `related(..)` of that relation and marks no row.

Callback order and reads: `dependent: :destroy` children are destroyed before the owner's own `before_destroy` callbacks (`Chain::destroy_hooks_before_dependents()` restores hooks-first); `Draft::current(col)` is the value after the write (set, else stored); `Query::first_or_initialize_with(|| shape)` builds the shape only when no row matched.
- `Spec::method` puts a computed key on an included level; `Json<T>` is `serde::Serialize`/`Deserialize` (the document itself); `serializable::{timestamp, timestamp_opt, decimal, decimal_opt}` write a time/decimal as Rails `as_json` does; `Serializable` omits an included relation that is nil (activemodel serialization.rb:194).
- the SQL log shows binds as Rails' `type_casted_binds` (quoted dates/times, decimal `1.5`, bool `1`/`0` on SQLite, array `{a,"b c"}`); `StatementEvent::type_casted_binds()`; `Model::find` keeps its statement label.
- `Error::ReadOnly { sql }` reads `Write query attempted while in readonly mode: <sql>`; `Error::StrictLoading` has Rails' message (names the target model); `Readonly<T>` has `related`/`related_unscoped` (reads are allowed on a readonly row).
- `#[has_many(.., as = field)]` on an STI subtype (`within = [Base, ..]`) reads the polymorphic reference by the base class name, as Rails' `polymorphic_name`.
- `NotFound` / `MultipleRows` read as Rails (`Couldn't find Book with [WHERE ..]`, `Wanted only one Book`); `Query::{first_or_fail, last_or_fail, take_or_fail}` are `first!`/`last!`/`take!`; `Model::find_many` returns a repeated key once.
- `Query::sole` / `Query::find_sole_by` (Rails names); a `Select` and a locked query have `one`.
- `ValidationErrors::details_valued()` / `with_last_value`: `#[validate(uniqueness)]` records the refused value (Rails `errors.details[:email]` `value:`).
- `Error::Validation` displays as `RecordInvalid#message`: "Validation failed: " plus the full messages joined with ", " .

Saved changes and inherited callbacks (guide §542): `Chain::after_create_changes` / `after_update_changes` / `after_save_changes` give `SavedChanges` (`changed`, `change`, `before`, `columns`, `any`, `created`); `Chain::name(Point, name)`, `Chain::inherit::<Base>()` (an STI subtype takes the base's callbacks, in order, before its own) and `Chain::skip_callback(Point, name)`.
- the driver owns `BEGIN` / `COMMIT` / `ROLLBACK` (no `sqlx::Transaction`), so a transaction's `COMMIT` and `ROLLBACK` carry the query-log comment like every other statement of it; a transaction dropped before it ended rolls back on its own task.
- `#[validate(.., when = f | unless = f)]` and `numericality(in_range = a..=b)`; numericality checks run in Rails' order.
- Foreign keys are `fk_rails_<hash>` and keep their name through renames; named checks keep the given name (guide §538).
- a blank string (empty or whitespace) for a `#[column(secure_token)]` column is replaced by a generated token on create, as Rails `has_secure_token` does; guide §530.
- a block nested in a transaction or savepoint boxes its future, so nesting depth does not grow the stack frame of the outer blocks (debug builds, 2 MB threads).
- `references` columns are bigint (PG) / integer (SQLite); `change_column` keeps nullability and default unless given, `not_null()` (guide §541).
- habtm `set_ids` keeps a repeated id (Rails `collection_singular_ids=`).
- `counters(..).reset(rel)` accepts a `has_many through` whose through association has `counter_cache` (Rails `reset_counters(id, :tags)`).
- `#[polymorphic(.., dependent = delete)]` (guide §539).
- `#[column(default_function)]` (a database function or sequence default): assigning nil on a create shape leaves the column out of the `INSERT`, so the default fills it, as Rails' partial inserts do; guide §540.
- a `#[transient]` attribute set on a changeset is validated by `validate()` and an update's checks, and its errors are filed under its own name.
- Message catalogs (guide §551): `Messages::{format, model_format, attribute_format, customize_full_message, global_attribute_message, model_name_forms, human_model_name_count, human_attribute}`; `%{value}` and `%{model}` in every message, a rule's own `message` interpolated, `lookup_ancestors` for message scopes, `%{errors}` in `record_invalid`; `inclusion = ["a", "b"]` on a `String`.
- after-rollback callbacks run once per row per transaction (savepoint, error, rollback) with the row's whole-transaction action, in first-seen order, as Rails `unique_records`; guide §544.
- a write of a record that an `all_queries` scope hides is `NotFound`: Rails writes nothing and answers true; here the write returns the record.
- `#[column(secure_password(.., reset_token(expires_in = secs)))]` gives a column the Rails 8 password reset token: `ResetsPassword::{reset_token, find_by_reset_token, find_by_reset_token_or_fail}` and `ResetToken<C>`; `reset_token = false` has none; guide §545.
- `after_commit` / `after_rollback` callbacks of one event run in the order written by default (`run_after_transaction_callbacks_in_order_defined`, true in a new Rails 8.1 app); `ConnectOptions` / `Db` setting and `Chain::commit_in_reverse_order()` give the reverse; guide §553.
- in migration DDL a boolean default and a `change_null` backfill are `TRUE` / `FALSE` on SQLite (Rails `quoted_true`), and `change_column_comment` / `change_table_comment` raise there (Rails `NotImplementedError`); a `create_table` or column `comment:` is ignored on SQLite.
- `Chain::around_{save,create,update,destroy}_or_skip` return `Yield::{Run, Skip}`; a `Skip` leaves the rest of the chain and the statement out, is not a halt: an update or destroy runs the after halves and `after_*` on the stored row, writes nothing (`around_update` skip is a success, `around_save` skip and a destroy fail); a create has no record yet, so it runs the after halves and ends as a halt. A `belongs_to .. touch` runs after the model's own `after_create|update|destroy|touch` callbacks and not for a parent being destroyed.
- `#[label("red")]` on a text enum variant (guide §554): the Rails key (`label()`, `from_label`, `LABELS`) differs from the stored text (`#[stored("r")]`).
- `Loading::then(f)` (Rails `Promise#then`): the mapped handle of a background query; `f` runs at the read and not at all when the query failed; guide §555.
- `reload` of a strict-loading loaded record answers a strict record with nothing preloaded (Rails keeps `strict_loading?` across `reload`); guide §556.
- the strict-row `reload` is emitted only for a model with a key.
- a typed `store` over text is `AsText<Serialized<T>>` (the empty store is NULL, as Rails); `Key::text_serialized` is its per-key dirty-tracking key; guide §558.
- `clear_changes()` on a changeset (guide §557): Rails `clear_changes_information`.
- a `belongs_to` with `counter_cache` and `touch` touches the parent in the counter's own `UPDATE` and runs no commit callbacks on it; its `after_touch` runs and its own `touch` parents are touched when the parent is in memory (a write through a collection whose relation has an inverse, a `Graph`), as in Rails, and not when it is known by its key alone; a parent touched through a child's `touch` runs `after_touch` before its commit callbacks.

- strict loading has an off switch: `LooseMark` heads a load set and wins over any strict mark (`Record::strict_loading_off()`, loaded `strict_loading_off()`, `Query::strict_loading_off()`); `#[model(strict_loading_by_default, strict_loading_mode = "n_plus_one_only")]` makes a row lazy-load with strict `has_many` rows (inherent `related`); guide §560.
- `Query::with_seeded` is a no-op (the implicit polymorphic inverse seeds).

- `#[column(stored(k, ..))]` + `Model::stored_attributes()` (Rails `stored_attributes`) and the `Stored` trait (`stored("key")`, `stored_keys()`) for key-name reads of a store; guide §561.

- `after_rollback` that raises stops the rollback callbacks of the records after it (Rails `rollback_records`); SQLite isolation errors carry Rails' messages; guide §562.

- `Grouped::offset`; guide §563.

- `Coded<C>` binds NULL for a value equal to what the coder loads from NULL (Rails `default_value?`); guide §566.
- `DecimalAttr<P, S>`, `BooleanAttr`, `DateAttr`, `JsonAttr` attribute types; `cast::date` reads `DD/MM/YYYY` and `YYYYMMDD`; an `initial` that the database does not supply is a change of a new record (guide §564).

- `Key::derive_from_with(digest)` derives a key with a chosen digest.
- corpus `nestedattrsx2` (has_one replace, allow_destroy on has_one, `_destroy` with `reject_if`, several `index_errors`, `limit` counting attributes, nested saves in a failing transaction)
- a `has_one` with `dependent: :delete` / `:nullify` writes only when a row exists (Rails loads it first); a `has_many` sends its statement regardless.
- `Numeric for Decimal` (`numericality(greater_than = Decimal::ZERO)`); a `#[column(decimal(p, s))]` column casts to its scale in `select(col)` / `group` tuples (guide §568).
- `#[validate(.., allow_nil, allow_blank, strict)]` on a field; `Error::StrictValidation` and `ValidationErrors::strict_failure` (guide §570).
- `strict = MyError` (Rails `strict: MyError`) fails a write with `Error::StrictCustom { error, errors }`, label `strict_custom`; `ValidationErrors::into_error` is what Rails `validate!` raises (guide §570).
- `Validator::presence`, `absence`, `length` and `validates_each` run a built-in rule inside a `validate = f` function (guide §121).
- `numericality` and `comparison` read the value of an `Attr<T>` column.

- `ErrorKind::Encoding` (Rails `Errors::Encoding`: invalid JSON / base64 in `MessageSerializer#load`, turned into Decryption by the encryptor).

- `key_id` is Rails `Key#id` (first 4 hex digits of the SHA-1 of the secret).

- `StatementEvent::allow_retry` is false for a read that carries a raw SQL fragment or a non-aggregate SQL function (Rails `payload[:allow_retry]`); `raw::condition(..).retryable()` is `Arel.sql(.., retryable: true)`.

- `Db::with_raw_connection(retry, f)` retries a lost connection within `Retry`; `ConnectOptions::advisory_locks(false)` / `Db::advisory_locks_enabled()`; a PostgreSQL `Transaction` is invalidated by a deadlock or serialization failure inside `Transaction::with_raw_connection`.
- `loco_orm::multiparameter` assigns `name(1i)`.. pairs to a date, datetime, time or composed attribute (zone-aware with `Zone::Aware`); `Error::MultiparameterAssignment`; `migrate::type_to_sql`.
- `order(sql::raw_expr(text))` is a bare text order: `reverse_order` swaps each comma part's `ASC`/`DESC` (or appends `DESC`), and a multi-argument function or `NULLS FIRST|LAST` is `Error::IrreversibleOrderText`.
- `raw::condition(text).bind(..).expr::<T>()` is a raw expression with values for `order` / `select` (Rails `Arel.sql(text, binds)`).
- `Query::joins_sql(text)` writes a join as SQL text after the typed joins; `Query::from_text(text)` is `from_raw` for program-built text; `last` of an irreversible text order is `Error::IrreversibleOrderText`.
- a limited `eager_load` writes raw order text without direction in its distinct select list; `Select::count`/`size` under an eager-loaded `has_many` count distinct keys.
- `Query::references` records, `references_values()` / `eager_loading()` answer; `includes(..)` become joins when the query names an unjoined table (typed condition, order or `having` on it, a raw order text `table.col`, `references(rel)`).
- `joins_sql` dedupes identical text; `update_all` over a text join is `UPDATE .. FROM`; `Query::order_values(dialect)`.
- `Select::with_related(relation, key)` preloads a `belongs_to` under a projection; `Keyed::find_present` reads the rows that exist.

- `Encryptor::compressor_id()` / `compress()` (Rails `encryptor.compressor` / `compress?`).

- `EncryptedDocument<T, S>` (an encrypted `json` column: the message is stored as a JSON value) and `Fixtures::encrypted_document`.

- `Encryptor::try_with_compressor` (a custom compressor with `compress: false` is `Errors::Configuration`; `with_compressor` panics on it), the folded scheme of `IgnoreCase` must also be deterministic; scheme_test validates_config_options is `compile-fail` (three probes).
- `eager_load` of a `strict_loading` association marks the joined rows; `strict_loading = false` on an association; `is_strict_loading_all()` / `is_strict_loading_n_plus_one_only()`; `StrictLoadingEvent::message()`, `Db::action_on_strict_loading_violation()`; `MethodKind::NestedAttributes` (nested writes report deprecated associations).
- `ConnectOptions::run_commit_callbacks_on_first_saved_instances_in_transaction(true)` / `Db::set_..` (Rails' deprecated `ActiveRecord.run_commit_callbacks_on_first_saved_instances_in_transaction`): a row saved from several instances in one transaction runs its commit callbacks for the first instance, with the operation that instance had; default `false` keeps the last. A `counter_cache` + `touch` `belongs_to` with the parent given as a record (`Graph::belongs_to` with a stored parent, `Record::destroy_with`) runs the parent's touch callbacks.

- `raw::quoting::QualifiedName` (Rails `PostgreSQL::Name` and `extract_schema_qualified_name`).

- `ConnectOptions` and `DatabaseUrl` show no password in `Debug`.

- `Adapters` treats `custom_protocol` and `custom-protocol` as one scheme.
- `migrate::DbConfig::from_url(name, url)` reads `schema_dump`, `query_cache`, `replica`, `database_tasks`, `seeds`, `use_metadata_table` from the URL query; `migrate::QueryCacheSetting {Off, Size, Named}`.
- `Fixtures::table_as::<M>(yaml)`: the model the caller names wins over `_fixture: model_class:`; an all-zero unquoted scalar is the integer 0 in an integer fixture column.
- `schema().copy_table(from, to, &CopyTable)` (SQLite; `temporary`, `force`, `rename`); per-table reflection (`columns`, `indexes`, `primary_key`, `foreign_keys`) sees a temporary table.
- `EncryptionContext::frozen_encryption(bool)`: encrypted attributes may not be modified (invalid record); `Mode::Protected` implies it.
- Readonly writes, builder-only methods, typed limit/order/select/join arguments, i64 keys and secure_token length are guaranteed by types; compile-fail tests cover them.
- `Model::sti_name()`, `base_class_name()`, `base_class()`, `descends_from_base()` (Rails `sti_name`, `base_class`, `base_class?`, `descends_from_active_record?`).
- untyped-hash assignment is not an API (forbidden-attributes rows are compile-fail); a value is normalized once, on write.
- `Graph::through_one` (a `has_one … through` target on an unsaved owner, saved with its join row); `#[model(primary_key = none, join_hooks)]` + `JoinHooks::after_destroy` for a keyless join model's removed rows.
- `Db::unprepared_statement(future)`: statements sent inside are not prepared (values inlined); nests.
- a held `Connection` reports `on_transaction` events (Started on BEGIN, Finished Commit/Rollback/Incomplete, Restart on reconnect-restore).
- a held `Connection` trusts what is verified or recently used and verifies the rest before a statement; a dropped statement distrusts it (`clean`, `is_verified`, `seconds_since_last_activity`).
- a text column that holds an integer key (`belongs_to` over `Option<String>`) is cast to the key (`KeyField`); two statements of one shape merge only when their scopes preload the same relations (`Plan::add_tagged`); a through relation whose last link is `distinct` is still read hop by hop in a `Preloader` (the last statement is `SELECT DISTINCT`, an owner's rows are unique); hop-mode includes tell the plan which stages they will ask for, so a sibling branch that reads the same stage waits and the two are one statement (Rails' `Preloader::Batch` `future_tables`). A relation scope may preload (`scope = |q| q.includes(Tag::tagging)`): the nested loads are planned once the link's rows are in; a relation that declares `inverse_of = that_relation` already holds it, so nothing is planned.
- `delete_all` on a query with a CTE is `Error::Unsupported` (Rails: "delete_all doesn't support with"), as for DISTINCT.
- a row-locking read (`lock`, `for_share`) through `preventing_writes()` is `Error::ReadOnly` on every dialect; `PreventWrites<E>` is `Lockable` when `E` is.
- `Transaction::uuid_if_computed()` reads the UUID only if `uuid()` already made it (Rails `@uuid` is nil until asked); a `COMMIT` that fails is followed by the driver's `ROLLBACK`, which the statement and transaction hooks see (Rails' `rollback_db_transaction` after a raising commit; SQLite keeps the transaction open after a deferred-constraint failure).
- `Db::connect("sqlite:")` (no database named) is `Error::Configuration`, as Rails' SQLite3Adapter refuses a configuration without one.
- `Graph::load_target(relation, db)` merges the stored rows with the records a graph holds (built records and `Destroy`-marked ones are kept; an unsaved owner or a loaded `belongs_to` reads nothing); `Graph::assigned_link(relation)` reads the owner's foreign-key columns a `belongs_to` attachment sets before save.

# D255-features: cache keys, `to_param`, secure passwords (unit BM, guide section 142)

Rails files: `cache_key_test`, `collection_cache_key_test`, `integration_test`, `secure_password_test`.
Everything below is typed: columns are `Model::column` constants, a model's settings are consts the
macro writes (Rails class attributes are compile-time per model, D205 `spec:12.32`), there is no
ambient connection and no string column name in the public API.

## 1. Cache keys (Rails `ActiveRecord::Integration`, `CollectionCacheKey`)

### Declaring (on `#[model(..)]`)

| option | Rails | default |
|---|---|---|
| `cache_versioning` | `cache_versioning = true` | off |
| `collection_cache_versioning` | `collection_cache_versioning = true` | off |
| `cache_timestamp_format = usec \| number \| nsec \| db` | `cache_timestamp_format = :number` | `usec` (`%Y%m%d%H%M%S%6N`) |
| `cache_key = "active_record/cache_key_test/cache_mes"` | `model_name.cache_key` | the struct's name, snake-cased and pluralised (`CachedDeveloper` -> `cached_developers`) |

The timestamp columns are the fields marked `#[timestamp(updated)]` (or the implicit `updated_at`),
which is what Rails' `timestamp_attributes_for_update_in_model` returns. A record's timestamp is the
largest non-NULL of them (`updated_at`, `updated_on`); a collection's is the first of them (Rails
reads `:updated_at`).

### Record API (`CacheKey`, blanket over `Keyed`, in the prelude)

```rust
fn cache_key(&self) -> String;                 // "<name>/<id>" (versioning on) | "<name>/<id>-<ts>" | "<name>/<id>" when no timestamp
fn cache_version(&self) -> Option<String>;     // Some(ts) only with `cache_versioning` and a timestamp
fn cache_key_with_version(&self) -> String;    // key + "-" + version, whatever the setting
```

`Built<M>` (an unsaved record) has `to_param` only; a stored record is always persisted, so the
`/new` key has no counterpart.

### Collection API (on `Query<M, S, L>`)

```rust
async fn cache_key(&self, db) -> Result<String>;                      // "<name>/query-<md5 of to_sql>-<size>-<ts>"
async fn cache_key_with<C: Column<Model = M>>(&self, ts: C, db) -> Result<String>;   // typed timestamp column
async fn cache_version(&self, db) -> Result<Option<String>>;           // "<size>-<ts>" when `collection_cache_versioning`
async fn cache_key_with_version(&self, db) -> Result<String>;          // key and version, whatever the setting
async fn load_keyed(self, db) -> Result<KeyedRows<M>>;                 // Rails `.load`: `.cache_key()` sends nothing
```

Statement (one, as Rails): `SELECT COUNT(*) AS size, MAX(t.updated_at) AS timestamp FROM ..`; with a
limit, offset or distinct the select is a derived table `subquery_for_cache_key` (limit and offset count
rows of the window). With `collection_cache_versioning` the key is `"<name>/query-<md5>"` and sends
nothing. Empty set: `"<name>/query-<md5>-0"`. A column of another model does not compile
(`ui/misc_collection_cache_key__test_cache_key_with_unknown_timestamp_column.rs`, Rails
`StatementInvalid`). The digest is the MD5 of `to_sql_inline(dialect)`.

Dialect behaviour: the timestamp is read as the column's logical type (`Timestamp`, `NaiveDateTime`,
`Date`, as UTC); SQLite stores text, Postgres `timestamp(6)`, both give microseconds.

## 2. `to_param` (Rails `ActiveRecord::Integration#to_param`)

`#[model(to_param = name)]` is `to_param :name`: `"<id>-<parameterized name, <= 20 chars>"`, the id alone
when the text is blank. `#[model(param_delimiter = ",")]` joins a composite key (default `_`).

```rust
trait ToParam: Keyed { fn to_param(&self) -> String; }      // prelude
impl<M: Model> Built<M> { fn to_param(&self) -> Option<String>; }   // None while the key is unset
pub fn loco_orm::param::parameterize(&str) -> String;      // squish, transliterate Latin-1, `[^a-z0-9_-]+` -> "-"
pub fn loco_orm::param::truncate_words(&str, 20) -> String // Rails truncate(20, separator: /-/, omission: "")
```
`Model.to_param` (the class) is `Model::NAME`.

## 3. Secure password (Rails `has_secure_password`, `authenticate_by`)

`#[column(secure_password)]` / `#[column(secure_password(cost = n))]` on the `String`/`Option<String>`
digest column (`password_digest`). The macro implements `SecurePassword` for the column type (as it does
`SecureToken`).

```rust
trait SecurePassword: Column { const COST: u32;
    fn digest(self, plain: &str) -> String;                           // User::password_digest.digest("abc123")
    fn verify(self, stored: &str, plain: &str) -> bool; }
trait Record { fn authenticate<C: SecurePassword<Model = Self>>(&self, c: C, plain: &str) -> Option<&Self>; }
User::authenticate_by(conditions: impl IntoCond<User>, passwords: impl Passwords<User>, db) -> Result<Option<User>>
```
`passwords` is `(col, secret)` or a tuple of up to three, `secret` is `&str`, `String` or `Option`s of
them. Every password must match (Rails). A `None` or empty secret returns `None` without a query. A row
not found still hashes (a fixed dummy digest) so the time does not tell. Zero passwords or zero
conditions do not compile (Rails `ArgumentError`).

Hash: bcrypt (crate `bcrypt` 0.19, `$2b$<cost>$..`), as Rails. Default cost 12; `secure_password(cost = n)`
takes 4 to 31 (a test model passes 4, Rails `min_cost`). `digest` returns `Result<String, ValidationErrors>`: a
password over 72 BYTES is `TooLong { count: 72 }` on the column, never truncated (Rails `validates_length_of
:password, maximum: 72`). `verify` refuses (no match, nothing computed) a stored digest that is not bcrypt or
whose cost exceeds `MAX_VERIFY_COST` = 16 (bcrypt allows 31, minutes per attempt, so a tampered row cannot stall
a login), and a secret over 72 bytes. `authenticate_by` checks every given password with no short-circuit
(`fold`, not `all`), and hashes each when no record is found.

## Differences from Rails in the collection key SQL

Rails sends `SELECT COUNT(*) AS "size", MAX(t.updated_at) AS timestamp FROM ..`; ours is
`SELECT COUNT(*), MAX(t.updated_at) FROM ..` (columns are read by position, no aliases). With a limit, offset,
`DISTINCT`, `GROUP BY` or a set operation the select is wrapped in a derived table `subquery_for_cache_key`; Rails
does that for limit/offset/distinct only and keeps the select list (ours keeps only the timestamp column, or the
model columns under `DISTINCT`) with `AS collection_cache_key_timestamp`. The digest hashes `to_sql_inline` and
matches Rails' where the SQL text is equal (a model with `#[model(ignored_columns)]` lists its columns).

## Rows

* cache_key_test: 12 rows (5 `na(R09)` spy-on-`updated_at` rows stay na; "calls updated_at" has no Rust counterpart).
* collection_cache_key_test: 33. `insert_all`/`upsert_all` rows are portable, `update_all with includes` needs a join update (known gap if absent).
* integration_test: 33 (18 `to_param`, 15 cache key). `with_timezone_config zone: EST` is `na(R17)`-like: loco-orm is always UTC; the key is compared to itself and stays a port.
* secure_password_test: 10; timing and `to_h` rows: see report.

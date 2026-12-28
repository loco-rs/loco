# Loco ORM fixtures

Maps to the Rails guide *Testing Rails Applications*, section "Fixtures" (and
`ActiveRecord::FixtureSet`). Everything is in `loco_orm::fixtures`.

## 1. A file per table

A fixture file is YAML: a map of *label* to a map of column to value. Add each file
for its model. The files are written in the order they are added. Inside a transaction a file may come
before the rows it refers to (on PostgreSQL that needs a superuser, as in Rails, or deferrable keys); outside one
each statement is checked by itself, so add the referenced table first:

```rust
# use loco_orm::{prelude::*, guide::bookstore::worlds::{create_table, memory_db}};
# use loco_orm::fixtures::Fixtures;
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String, pub active: bool }
# #[model(table_name = "posts")]
# #[belongs_to(author: Author)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = memory_db().await;
# create_table::<Author>(&db).await?;
# create_table::<Post>(&db).await?;
let fx = Fixtures::new()
    .table::<Author>("david:\n  name: David\n  active: true\n")?   // include_str!("fixtures/authors.yml"), or .table_in::<Author>("tests/fixtures")?
    .table::<Post>("welcome:\n  title: Welcome\n  author: david\n")?
    .refer(Post::author);
assert_eq!(fx.load().on(&db).await?, 2);
let david = Author::fixture(&fx, "david").on(&db).await?;
assert_eq!(Post::fixture(&fx, "welcome").on(&db).await?.author_id, david.id);
# Ok(()) }
```

```yaml
# authors.yml
DEFAULTS: &DEFAULTS  # ignored as a row; rows merge it with `<<: *DEFAULTS` (Rails)
  active: true
david:
  <<: *DEFAULTS
  name: David
mary:
  <<: *DEFAULTS
  name: Mary
  active: false
```

Values are read as their column's type (booleans, numbers, dates, timestamps, UUIDs,
JSON maps and lists, PostgreSQL arrays), so a wrong one is an `Error::Configuration`
naming the table, label and column before anything is written. So is a key that is
not a column, and `NULL` for a `NOT NULL` column.

## 2. Ids and label references

A row with no `id` gets `identify(label)`, Rails' `crc32(label) % (2^30 - 1)`, so
files can refer to each other without numbers. `refer(Post::author)` makes the key
`author` a label reference: `author: david` writes `author_id` as `identify("david")`.

Where the key is a uuid, a label is `identify_uuid(label)` instead, and where it is a text, the digits of
`identify(label)`: in the row's own `id`, in a reference, in an inline list and in a join table's file.

```yaml
# posts.yml
welcome:
  title: $LABEL from $LABEL     # `$LABEL` is the row's label
  author: david
```

`habtm(Post::tags)` makes the key `tags` a list of labels of the target: `tags: [rust, orm]`
writes one join row per label.

`refer_morph("commentable", Comment::commentable)` makes the key a polymorphic reference
written `label (Type)`: `commentable: welcome (Post)` writes `commentable_id` as
`identify("welcome")` and `commentable_type` as `Post`, the text as written. A value
without the parenthesised type is an error.

```rust
# use loco_orm::{prelude::*, guide::bookstore::worlds::{create_table, memory_db}};
# use loco_orm::fixtures::Fixtures;
# #[model] pub struct Post { pub id: Id<Post>, pub title: String }
# #[model] pub struct Author { pub id: Id<Author>, pub name: String }
# #[model]
# pub struct Comment {
#     pub id: Id<Comment>,
#     pub body: String,
#     #[polymorphic(Post, Author)]
#     pub commentable: Commentable,
# }
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = memory_db().await;
# create_table::<Post>(&db).await?;
# create_table::<Author>(&db).await?;
# create_table::<Comment>(&db).await?;
let fx = Fixtures::new()
    .table::<Post>("welcome:\n  title: Hello\n")?
    .table::<Author>("david:\n  name: David\n")?
    .table::<Comment>("first:\n  body: Nice\n  commentable: welcome (Post)\nsecond:\n  body: Hi\n  commentable: david (Author)\n")?
    .refer_morph("commentable", Comment::commentable);
fx.load().on(&db).await?;
let first = Comment::fixture(&fx, "first").on(&db).await?;
let welcome = Post::fixture(&fx, "welcome").on(&db).await?;
assert_eq!(first.commentable, Commentable::Post(welcome.id));
# Ok(()) }
```

Integer enums: `enum_names(Ticket::status, &[("draft", Status::Draft), ("live",
Status::Live)])` lets a row say `status: live`; an unknown name lists the valid ones. A
string enum needs nothing, since its stored text is the YAML value. That holds for a native
PostgreSQL enum too: with `#[db_enum(native = "..")]` in the model, and with nothing at all in a
`FixtureFolder`, the folder of files `boot_test` loads without models. A folder writes a text into a
column of any PostgreSQL type (`inet`, a range, an `interval`, `money`, a domain, an array of an
enum), in the form PostgreSQL reads.

A folder takes the type of a key from the schema: a `uuid` column, which a migration makes `char(36)` on
SQLite, gets `identify_uuid(label)`, a text the digits of `identify(label)`. `author: ann` follows the foreign key of
`author_id`; a text column without one takes the type of the table `authors`, or of the table of the type in
`ann (User)`. A list of labels (`tags: [rust, orm]`) goes into the one table that has a foreign key to this
table and one to `tags`. What the schema does not decide is an error that says which column to write: a
`varchar(36)` key on SQLite, a key of another type, two such join tables.

A `_fixture:` block is read like Rails': `ignore: [template]` drops those labels, and
`model_class:` must name the model passed to `table` (the type, not the file, picks the
model). `table_file::<Ticket>("fixtures/blog/tickets.yml")` reads a file from any
subdirectory. `table_dir::<Tag>("fixtures/tags")` reads every `*.yml` under a directory, at
any depth and under any file name, as one table (a label in two files keeps its first
position and its last row; no file is an error). A malformed file is named by path, as in
Rails (`fixture is not a hash: <path>`, `fixture key is not a hash: <path>, keys: ["two"]`),
and a file with keys that are no column fails the load with one error naming all of them
(`table "parrots" has no columns named "arrr", "foobar".`) before anything is written.

ERB is replaced by `Fixtures::with_template(hook)`: every `<%= expression %>` tag of a file
added afterwards is replaced by what the Rust closure returns for the expression text, and
the result is read as YAML (so a tag can expand to one value or to whole rows). There is no
scripting: a `<% .. %>` tag without `=` is an error rather than text, and so is any tag when no hook was given.

A join table with no model has a file too (Rails' `categories_posts.yml`), named by the
`has_and_belongs_to_many` relation that uses it: `join_table(Post::cats, yaml)` (or
`join_table_in(Post::cats, dir)`) reads label -> columns, and every value is written as the type
its column has in the database, a native enum included. `join_source_ref(Post::cats, "post")` makes the key `post` a label for the column that points at
the relation's own model (`post_id`), and `join_target_ref(Post::cats, "cat")` does the same for the
column that points at the target (`cat_id`); each writes `identify(label)` (`identify_uuid(label)` when the model's key is a uuid), so `post: welcome` points at
the `welcome` fixture of the posts table. Both are called after `join_table`, as `refer`, `refer_morph`, `habtm`
and `enum_names` are called after the model's `table`: before it they panic. The table's own `created_at` / `updated_at` /
`created_on` / `updated_on` columns are filled with the load time unless the row gives them. Join
rows are written after every model table and removed by `clear` before them. A value its
column cannot take is an error at load.

`created_at` and `updated_at` (every managed timestamp column) default to the
connection's clock; `Fixtures::at(ts)` fixes the time.

## 3. Loading and reading back

`load().on(&db)` writes the rows through the connection `.on` names (the ambient one without it), in multi-row `INSERT`s
as Rails' bulk insert does, and returns how many rows it wrote (join rows included). A label
that names no row fails the load with Rails' message, `Error::Configuration` ("Foreign key
violations found in your fixture data. ..."), naming the table. `Model::fixture(&fx, label)` (Rails' `authors(:david)`)
reads a row back by label (`Model::find` of the `id` the row gives, else of `identify(label)`; a default scope does not hide it); `fx.get::<Model>(label)` is the same read with the model
named on the call. `labels::<Model>()` lists a table's labels. Strict loading is off for the record, as in Rails: a
model declared `strict_loading_by_default` comes back in its loaded form, the type `strict_loading_off()` answers, and
its associations can be read lazily. `Model::fixture` gives that form by itself; `get`, `get_all`, `get_composite` and
`all` take its type, `<Model as loco_orm::Model>::OfFixture`. A model that is strict only through `load::set_strict_loading_by_default(true)`
comes back as the plain, strict record: call `strict_loading_off()` on it.

```rust
# use loco_orm::{prelude::*, guide::bookstore::worlds::{create_table, memory_db}};
# use loco_orm::fixtures::Fixtures;
# #[model(table_name = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = memory_db().await;
# create_table::<Author>(&db).await?;
# let fx = Fixtures::new().table::<Author>("david:\n  name: David\n")?;
let tx = db.begin().await?;     // dropped without commit = rolled back
fx.load().on(&tx).await?;
let david = Author::fixture(&fx, "david").on(&tx).await?;
assert_eq!(fx.get::<Author>("david").on(&tx).await?.name, david.name);
drop(tx);
assert_eq!(Author::count().on(&db).await?, 0);
# Ok(()) }
```

## 4. Rollback per test

Load inside a transaction and drop it: the fixtures disappear with it, so every test
starts from the same rows without truncating tables. `commit` keeps them (a seed).

## 5. Not covered

ERB scripting (section 2) is not. These are: `!omap` ordering and `!binary`
(base64) values, with a file's bytes arriving through `with_template`; and resetting sequences
after loading explicit ids (on PostgreSQL each serial sequence moves to the largest id in the table,
Rails `reset_pk_sequence!`).

A model with a composite primary key gets its ids from `composite_identify(label, width)` (a `Vec<i64>`):
the i-th key column is `(identify(label) << i) % MAX_ID`, as in Rails.

```rust
use loco_orm::fixtures::{composite_identify, identify, identify_uuid};
let ids = composite_identify("david", 2);
assert_eq!(ids[0], identify("david"));
assert_eq!(ids.len(), 2);
// With the key columns named, as Rails' hash has them.
let named = loco_orm::fixtures::composite_identify_columns("david", &["shop_id", "id"]);
assert_eq!(named, [("shop_id", ids[0]), ("id", ids[1])]);
// Stable across runs, as Rails' `ActiveRecord::FixtureSet.identify(:david, :uuid)`.
assert_eq!(identify_uuid("david"), identify_uuid("david"));
assert_ne!(identify_uuid("david"), identify_uuid("mary"));
```

## Loading in one transaction, chunking, caching, several databases

`load()`, `clear()`, `insert_fixtures_set(..)`, a `FixtureFolder` and a `FixtureCache` each write in one
transaction, as Rails does: a failed load leaves the tables as they were. In an open transaction (`.on(&tx)`)
it is a savepoint, so the transaction goes on. `load_atomic()` also runs the hooks given to `Fixtures::after_commit(|| ..)`, once;
with an open transaction it joins it, and the hooks run when it commits. `load_each(&[("main", &db_a), ("shard", &db_b)])` loads one set into
several handles, atomic per database, and returns `(name, rows)` per handle. `FixtureSets`
holds one `Fixtures` per named database: `FixtureSets::new().on("primary", fixtures)`.

Consecutive rows of one table that fill the same columns share a multi-row `INSERT` (Rails'
`insert_fixtures_set`), at most 32766 binds each. `chunk_rows(n)` and `chunk_bytes(n)` set a
`Chunking` (`max_rows`, `max_bytes`) that stops a statement growing at the first limit reached.

Rails' other fixture entry points: `table_named::<M>(root, "categories")` reads a set the way
`fixtures :categories` does (`categories/**/*.yml`, then `categories.yml`); `table_rows::<M>(now)`
shows the rows a set writes, as `FixtureSet#table_rows`; `insert_fixtures_set(db, &[("aircraft",
rows)], &["aircraft"])` writes rows as given, with no labels or generated keys;
`fixtures::binary(path)` is the ERB helper for a binary column. `habtm(rel)` takes a
`has_many :through` one join model as well as a `has_and_belongs_to_many`, with a composite owner
key too. A list or map in a plain text column is written as its YAML (Rails' `with_yaml_fallback`).

```rust
# use loco_orm::{prelude::*, raw, guide::bookstore::worlds::{create_table, memory_db}};
# use loco_orm::fixtures::Fixtures;
# #[model(table_name = "cats")]
# #[has_and_belongs_to_many(posts: Post)]
# pub struct Cat { pub id: Id<Cat>, pub name: String }
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# #[tokio::main]
# async fn main() -> Result<()> {
# let (db_a, db_b) = (&memory_db().await, &memory_db().await);
# for db in [db_a, db_b] {
#     create_table::<Cat>(db).await?;
#     create_table::<Post>(db).await?;
#     raw::execute("CREATE TABLE cats_posts (cat_id INTEGER NOT NULL, post_id INTEGER NOT NULL)").run().on(db).await?;
# }
# let build = || -> Result<Fixtures> {
Ok(Fixtures::new()
    // `<%= expression %>` tags go through this hook (Rails' ERB).
    .with_template(|expr| Ok(expr.trim().to_uppercase()))
    .table::<Cat>("tom:\n  name: <%= tom %>\n")?
    .table::<Post>("one:\n  title: First\n")?
    // A habtm join table (`cats_posts`); `cat:` and `post:` name fixture labels.
    .join_table(Cat::posts, "tom_one:\n  cat: tom\n  post: one\n")?
    .join_source_ref(Cat::posts, "cat")
    .join_target_ref(Cat::posts, "post")
    .chunk_rows(500)
    .chunk_bytes(64 * 1024))
# };
let fx = build()?;
// Every table in one transaction; the after_commit hooks fire once.
assert_eq!(fx.load_atomic().on(db_a).await?, 3);
assert_eq!(Cat::fixture(&fx, "tom").on(db_a).await?.name, "TOM");
fx.clear().on(db_a).await?;
// Inside your own transaction (hooks run when it commits).
let tx = db_a.begin().await?;
fx.load_atomic().on(&tx).await?;
tx.commit().await?;
fx.clear().on(db_a).await?;
// One set into several databases, atomic per database.
let per_db: Vec<(&str, usize)> = fx.load_each(&[("main", db_a), ("shard", db_b)]).await?;
assert_eq!(per_db, [("main", 3), ("shard", 3)]);
# Ok(()) }
```

`fingerprint()` hashes everything a load writes. A `FixtureCache` uses it to skip a set that is
already loaded and unchanged; loading a set forgets the earlier ones that share a table with it, and
`invalidate()` forgets all. `names()` lists the sets, sorted, and `name::<Model>()` is the name of one: that of
its file (`collections` for a `Course` read from `collections.yml`), or the table's for YAML given as text.
`get_all::<Model>(&["david", "steve"])`
returns several labelled rows in the order given, and `identify_uuid(label)` is Rails' uuid for a
fixture label on a uuid primary key.

## 571. Asserting on the statements a block sends: `assert_queries_count`

Rails' `assert_queries_count`, `assert_no_queries`, `assert_queries_match` and `assert_no_queries_match` are in
`loco_orm::query_assertions`. Each takes the block as a future (`.on(&db)` picks the pool, the ambient one without it), runs the block and panics, with Rails'
message, when the statements do not fit: `1 instead of 2 queries were executed.` Query-cache answers and introspection
(`SCHEMA`) statements are not counted. A `&str` pattern matches as a substring; a closure `|sql: &str| bool` matches
anything. The `check_*` forms return the failure as a `String` instead of panicking, for a test of the assertion itself.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*, query_assertions::*};
# #[tokio::main] async fn main() -> Result<()> {
# let db = loco_orm::guide::bookstore::worlds::memory_db().await;
# loco_orm::guide::bookstore::worlds::create_table::<Book>(&db).await?;
// A read sends one statement.
assert_queries_count(1, async { let _ = Book::query().first().on(&db).await; }).on(&db).await;
// Rails `assert_no_queries { .. }`: nothing was sent.
assert_no_queries(async {}).on(&db).await;
// Only the matching statements count.
assert_queries_match("SELECT", Some(1), async { let _ = Book::query().first().on(&db).await; }).on(&db).await;
assert_no_queries_match("ORDER BY title", async { let _ = Book::query().first().on(&db).await; }).on(&db).await;
# Ok(()) }
```

## 583. The model a fixture file is loaded as: `table_as`

`Fixtures::table::<M>(yaml)` rejects a file whose `_fixture: model_class:` names another model. `Fixtures::table_as::<M>(yaml)` loads the file as `M` whatever it names, the way Rails' `set_fixture_class bad_posts: Post` prevails over the file's own `model_class`. An unquoted all-zero scalar (`000`, which Psych reads as the octal integer 0) is the integer 0 in an integer column.

```rust
# use loco_orm::prelude::*;
# use loco_orm::fixtures::Fixtures;
# #[model(table_name = "posts")]
# pub struct Post { pub id: Id<Post>, pub title: String }
# fn main() -> loco_orm::Result<()> {
let fx = Fixtures::new().table_as::<Post>("_fixture:\n  model_class: BadPostModel\n\nwelcome:\n  title: Welcome\n")?;
assert_eq!(fx.config_model_class::<Post>(), Some("BadPostModel"));
assert!(Fixtures::new().table::<Post>("_fixture:\n  model_class: BadPostModel\n").is_err());
# Ok(()) }
```

## 596. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Fixture helpers**

| Name | What it is |
|---|---|
| `FixtureRow` | One row of `Fixtures::table_rows`: `(column, value)` in Rails' key order. |
| `all_table_names` | The fixture set names `fixtures :all` loads (Rails `test_fixtures.rb`): every `*.yml` under each of `paths`, at any depth, named by its path below that directory. |
| `composite_key` | The key tuple of the composite-key row labelled `label`: each key column's value as the row gives it, else Rails' `composite_identify` for that column. |
| `config_model_class` | The `_fixture: model_class:` that `M`'s file named (Rails `FixtureSet::File#model_class`). |
| `encrypted_document` | `encrypted` for a `json` column: the YAML mapping is encrypted as a JSON document and stored as the column's JSON value (`EncryptedDocument`). |
| `enum_names_bool` | `enum_names` for a boolean enum (Rails' `enum :boolean_status, { enabled: true, disabled: false }`). |
| `enum_names_nullable` | `enum_names` for an enum with a name for NULL (Rails' `enum :last_read, { unread: 0, forgotten: nil }`): `None` stands for NULL. |
| `get_composite` | The row of a composite-key model labelled `label` (Rails `cpk_orders(:label)`). |
| `raw_value` | The raw value of `column` in the row labelled `label` of `M`'s table, as read from the file (Rails `FixtureSet::File#each` yields each row's hash): `None` when the row or the key is absent. |

# Loco ORM fixtures

Maps to the Rails guide *Testing Rails Applications*, section "Fixtures" (and
`ActiveRecord::FixtureSet`). Everything is in `loco_orm::fixtures`. The behaviour
below is run on SQLite and PostgreSQL by `loco-orm/tests/fixtures_features.rs`; the
Rust blocks are compiled, over small models declared in each block, with the YAML given as
strings where a real suite uses `include_str!` on a file.

## 1. A file per table

A fixture file is YAML: a map of *label* to a map of column to value. Add each file
for its model, in the order the rows must be written:

```rust
# use loco_orm::prelude::*;
# use loco_orm::fixtures::Fixtures;
# fn main() {}
# #[model(table = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String, pub active: bool }
# #[model(table = "posts")]
# #[belongs_to(author: Author)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub title: String }
# fn build() -> Result<Fixtures> {
let fx = Fixtures::new()
    .table::<Author>("david:\n  name: David\n  active: true\n")?   // include_str!("fixtures/authors.yml"), or .table_in::<Author>("tests/fixtures")?
    .table::<Post>("welcome:\n  title: Welcome\n  author: david\n")?
    .refer(Post::author);
# Ok(fx) }
```

```yaml
# authors.yml
DEFAULTS:            # merged under every row of the file
  active: true
david:
  name: David
mary:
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

Integer enums: `enum_names(Ticket::status, &[("draft", Status::Draft), ("live",
Status::Live)])` lets a row say `status: live`; an unknown name lists the valid ones. A
string enum needs nothing, since its stored text is the YAML value.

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
scripting: a `<% .. %>` tag without `=` is an error rather than text.

A join table with no model has a file too (Rails' `categories_posts.yml`):
`join_table("cats_posts", yaml)` (or `join_table_in("cats_posts", dir)`) reads label ->
columns, and every scalar is written as its YAML type. `join_ref("cats_posts", "post",
"post_id")` makes the key `post` a label, written as `identify(label)`, so `post: welcome` points at
the `welcome` fixture of the posts table. The table's own `created_at` / `updated_at` /
`created_on` / `updated_on` columns are filled with the load time unless the row gives them. Join
rows are written after every model table and removed by `clear` before them. The columns are not
typed against a model, so a non-scalar value is an error at load.

`created_at` and `updated_at` (every managed timestamp column) default to the
connection's clock; `Fixtures::at(ts)` fixes the time.

## 3. Loading and reading back

`load` writes plain `INSERT`s through the connection it is given and returns the row
count. `get::<Model>(label, db)` reads a row back by label (`Model::find(identify(label))`),
and `labels::<Model>()` lists a table's labels.

```rust
# use loco_orm::prelude::*;
# use loco_orm::fixtures::Fixtures;
# fn main() {}
# #[model(table = "authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# async fn run(db: &Db, fx: Fixtures) -> Result<()> {
let tx = db.begin().await?;     // dropped without commit = rolled back
fx.load(&tx).await?;
let david: Author = fx.get("david", &tx).await?;
# let _ = david;
# Ok(()) }
```

## 4. Rollback per test

Load inside a transaction and drop it: the fixtures disappear with it, so every test
starts from the same rows without truncating tables. `commit` keeps them (a seed).

## 5. Not covered

A fixture file for a join table with no model of its own is built (D1552): see below. A join
table with columns of its own is a model and a file.

Built, although an earlier version of this page listed them: `!omap` ordering and `!binary`
(base64) values, with a file's bytes arriving through `with_template`; and resetting sequences
after loading explicit ids (on PostgreSQL each serial sequence moves to the largest loaded id,
Rails `reset_pk_sequence!`).

A model with a composite primary key gets its ids from `composite_identify(label, width)` (a `Vec<i64>`):
the i-th key column is `(identify(label) << i) % MAX_ID`, as in Rails.

## Loading in one transaction, chunking, caching, several databases

`load_atomic(&db)` loads every table inside one transaction and fires the `after_commit` hooks once;
a failed load rolls back everything. `load_in(&tx)` does the same inside your transaction, and the
hooks run when it commits. `load_each(&[("main", &db_a), ("shard", &db_b)])` loads one set into
several handles, atomic per database, and returns `(name, statements)` per handle. `FixtureSets`
holds one `Fixtures` per named database: `FixtureSets::new().on("primary", fixtures)`.

By default each row is its own `INSERT`. `chunk_rows(n)` and `chunk_bytes(n)` set a `Chunking`
(`max_rows`, `max_bytes`): consecutive rows of one table that fill the same columns share a
multi-row `INSERT` that stops growing at the first limit reached.

`fingerprint()` hashes everything a load writes. A `FixtureCache` uses it to skip a set that is
already loaded and unchanged; `invalidate()` makes the next load write again. `get_all::<Model, _>(&["david", "steve"], &db)`
returns several labelled rows in the order given, and `identify_uuid(label)` is Rails' uuid for a
fixture label on a uuid primary key.

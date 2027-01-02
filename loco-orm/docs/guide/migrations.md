# Loco ORM migrations

Maps to the Rails guide *Active Record Migrations*.
Conventions as in `basics.md`: lines starting with `#` are hidden when rendered, and
every Rust block is compiled except the one marked as not compiled, with its reason.

Everything here is in `loco_orm::migrate`; a migration file imports
`loco_orm::migrate::prelude::*`, which brings `Change`, `Schema`, `Migrations`, `Migrator`,
`MigrationState`, `Direction`, `DefaultValue`, `OnDelete`, `Collation`, `Columns`, `Compat` and `Dialect`.

## 1. Migration overview

A migration is a struct that implements `Change`. Its `change` method describes
the schema change through a `Schema`; nothing runs while it is described. The
runner, `Migrator`, applies the recorded operations and keeps the applied versions
in the `schema_migrations` table.

```rust
use loco_orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("products", |t| {
            t.id();
            t.string("name");
            t.text("description").null();
            t.timestamps();
        });
    }
}
```

Running it creates the table; reverting it drops the table. Columns are `NOT NULL`
unless `.null()` is written — the opposite of Rails, matching `T` versus
`Option<T>` in the model. Table and column names are strings on purpose: a
migration is a frozen record of a past schema and must keep compiling after the
model has moved on.

Only PostgreSQL and SQLite are supported. Where SQLite cannot alter a table in
place, the runner rebuilds it ([section 8.3](#83-sqlite-table-rebuilds)).

## 2. Generating migration files

A migration lives in `src/migrations/`, one file per migration, named
`m<YYYYMMDD>_<HHMMSS>_<name>.rs`; the number is the version. `cargo loco generate
migration <name>` writes the file and adds it to the list. The list is one macro:

```text
// src/migrations/mod.rs — not compiled here: the macro declares file modules.
loco_orm::migrations![
    m20261202_101500_create_authors,
    m20261202_101600_create_books,
];
```

`migrations!` declares `pub mod` for each file and a `pub fn all() -> Migrations`
with every entry, its version and its name (`create_books`). Two files with the
same version are a compile error naming both.

The same list can be built by hand, which is what tests do:

```rust
use loco_orm::migrate::prelude::*;

struct CreateAuthors;
impl Change for CreateAuthors {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name");
        });
    }
}

let all = Migrations::new().add(20261202101500, "create_authors", CreateAuthors);
assert_eq!(all.len(), 1);
assert!(!all.is_empty());
```

### 2.1 Passing modifiers

Every column method returns a `ColumnBuilder`; modifiers chain on it:
`t.string("title").limit(200).unique()`. See [section 3.5](#35-column-modifiers).

## 3. Writing a migration

### 3.1 Creating a table

`s.create_table(name, |t| …)` gives a `TableBuilder`. Column methods take the column
name and return a `ColumnBuilder`:

| Method | PostgreSQL | SQLite |
|---|---|---|
| `boolean` | `boolean` | `boolean` |
| `small_integer`, `integer`, `bigint` | `smallint`, `integer`, `bigint` | same |
| `float`, `double` | `double precision`; as an array element `real` (`Vec<f32>`), `double precision` (`Vec<f64>`) | `float`, `double` |
| `decimal(name, precision, scale)` | `numeric(p, s)` | `decimal(p,s)` |
| `decimal_unbounded(name)` | `numeric` | `decimal` |
| `string` (`.limit(n)` for `varchar(n)`) | `varchar` | `varchar`, `varchar(n)` when limited |
| `char(name, n)` | `char(n)` | `char(n)` |
| `text` | `text` | `text` |
| `binary` | `bytea` | `blob` |
| `date`, `time` | `date`, `time(6)` | `date`, `time` |
| `timestamp` | `timestamp(6) with time zone` | `datetime(6)` |
| `datetime` (no time zone) | `timestamp(6)` | `datetime(6)` |
| `uuid` | `uuid` | `char(36)` |
| `json` | `json` | `json` |
| `jsonb` | `jsonb` | `json` |
| `enum_text(name, values)` | `varchar` + `CHECK (… IN …)` | same |
| `enum_int(name, values)` | `smallint` + `CHECK` | same |
| `enum_native(name, type_name)` | the `create_enum` type | `varchar` + `CHECK` with its values |
| `array(name, element)` | `element[]` | `Error::Unsupported` |

SQLite does not enforce the length or the integer range of a column, and the DSL adds no
`CHECK` for it, as in Rails. `#[validate(length(maximum = n))]` checks a length on both
databases. PostgreSQL refuses a value that does not fit with `Error::ValueTooLong` or
`Error::ValueOutOfRange`. An expression such as `Book::copies + 1` whose result does not fit an
`i16` or `i32` field is `Error::ValueOutOfRange` on SQLite too, and the row is unchanged. Two cases
are not checked on SQLite: raw SQL, and an `i32` counter (`counters`, `increment_now`) moved by
less than 65536, which keeps Rails' SQL: it would have to be that close to two billion already.

Shorthands: `t.id()` (a `bigserial` primary key, `integer PRIMARY KEY AUTOINCREMENT` on SQLite;
`t.id().identity()` is `GENERATED BY DEFAULT AS IDENTITY`), `t.uuid_id()` (a `uuid`
primary key without a default; Rails' is `.default_sql("gen_random_uuid()")`, on PostgreSQL), `t.timestamps()` (`created_at` and `updated_at`; `.null()`, `.default(..)` and
`.precision(n)` change both), `t.soft_delete()` (a nullable `deleted_at`) and
`t.lock_version()` (an `integer` defaulting to 0).

Defining a column twice in one `create_table`, the primary key included, is a
configuration error before any SQL runs, as it is an `ArgumentError` in Rails.

Names are limited to what the database takes: 63 bytes on PostgreSQL and 64 on
SQLite (`loco_orm::migrate::identifier_limit(dialect)`). A longer table, column or
index name is a configuration error. `app.books` is the table `books` of the schema `app`
(PostgreSQL), and each part has the limit to itself; a name with a dot in it is quoted: `"\"app.books\""`.

### 3.2 Primary keys and composite primary keys

`t.id()` is the convention. A table keyed by other columns names them:
`t.primary_key(["book_id", "tag_id"])`. A single column can also be marked with
`.primary_key()`.

### 3.3 Associations and references

`t.references("author_id", "authors")` adds the key column (`bigint`, `integer` on SQLite, `uuid`
with `.uuid()`, or what `.key(|c| ..)` says) and an index, as Rails' `t.references` does, and returns a `ReferenceBuilder`:
`.null()`, `.foreign_key(true)` to add the constraint to `authors(id)` (Rails `foreign_key: true`),
`.on_delete(OnDelete::Cascade)`, `.on_update(..)`, `.deferrable()`,
`.deferrable_immediate()`, `.name(..)` for the constraint, `.primary_key("code")` to reference another
column than `id`, and `.index(false)` to skip the index. `.index_with(|i| { i.name("by_author").unique(); })`
gives the index options (Rails `index: { name: .., unique: true }`), the ones of `t.index`.
`OnDelete` is `Restrict`, `Cascade`, `SetNull`, `NoAction` or `SetDefault`. The constraint
options need `.foreign_key(true)`.

As in Rails, `t.references` and `add_reference` add no foreign key unless given
`foreign_key: true` (`ReferenceDefinition`'s `foreign_key: false`). Earlier loco-orm versions
added one by default; write `.foreign_key(true)` to keep that schema.

`t.morph("imageable")` adds `imageable_type` and `imageable_id` and an index on
both, named `index_<table>_on_imageable` as in Rails. It returns a `MorphBuilder`:
`.null()` for both columns, `.default("Photo")` for the type column, `.key(|c| …)`
or `.uuid()` for the id column's type (Rails `type:`), `.index(false)` and `.index_with(..)`. In
`change_table`, `t.remove_morph("imageable")` with the same options removes the
three, and reverses.
On an existing table: `s.add_reference(table, name, ref_table)` and
`s.remove_reference(table, name, ref_table)`, which takes every index on the column along, whatever its
name, as in Rails, and whose way back makes the index it is given; for a polymorphic reference (Rails
`add_reference .., polymorphic: true`), `s.add_morph(table, name, |m| ..)` and
`s.remove_morph(..)`, each one operation that inverts to the other. Its builder takes
`m.null()`, `m.uuid()`, `m.string()` or `m.key(|c| ..)` for the key type (default `bigint`, `integer` on SQLite),
`m.type_default(v)`, `m.index(false)` and `m.index_with(..)`. `s.add_timestamps(table)` and
`s.remove_timestamps(table)` add or remove `created_at` and `updated_at` as one
operation; `add_timestamps_with(table, |c| ..)` applies a modifier to both. The columns are
those of `t.timestamps()`. [Section 3.4](#34-creating-a-join-table) has
an example of both.

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
// NOT NULL timestamps, as `add_timestamps` writes them…
s.add_timestamps("audits");
// …or nullable ones, for a table that already has rows.
s.add_timestamps_with("reviews", |c| {
    c.null();
});
# }
```

### 3.4 Creating a join table

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.create_join_table("books", "tags", |t| {
    t.index(["tag_id", "book_id"]);
});
# }
```

creates `books_tags` with two `bigint NOT NULL` columns (`integer` on SQLite), `book_id` and
`tag_id`, as Rails does: no key, no foreign keys, and only the indexes the closure adds. The
name is the two table names sorted and joined by `_`, with a shared prefix written
once (`audio_artists` and `audio_musics` give `audio_artists_musics`).
`s.drop_join_table("books", "tags", |t| ..)` is its inverse: in `change` it drops the
table, and reverted it creates it again from the same arguments.

Rails' `table_name:` and `column_options:` are methods on `s.join_table(a, b)`,
which ends in `.create(..)` or `.drop(..)`. `.columns(|c| ..)` runs on both key
columns: `c.null()`, `c.default(..)`, or a key type such as `c.uuid()`. With
the timestamps and polymorphic reference of [section 3.3](#33-associations-and-references):

```rust
# use loco_orm::migrate::prelude::*;
struct GuideJoinTables;
impl Change for GuideJoinTables {
    fn change(&self, s: &mut Schema) {
        s.create_join_table("books", "authors", |_| {});
        s.join_table("books", "tags")
            .table_name("taggings")
            .columns(|c| {
                c.null();
            })
            .create(|t| {
                t.index(["book_id", "tag_id"]).unique();
            });
        s.add_timestamps("books");
        s.add_morph("books", "owner", |m| {
            m.null();
        });
    }
}
```

Each of the four calls is recorded as one operation (`create_join_table`,
`create_join_table`, `add_timestamps`, `add_morph`; [section 4.4](#44-inspecting-recorded-operations)), so the migration rolls
back without a `down`. A join table with a model of its own (`through`,
`associations.md`) is an ordinary `create_table` with two `references` and a
`primary_key`.

### 3.5 Column modifiers

On a `ColumnBuilder`: `null`, `default(value)`, `default_sql("now()")`, `limit(n)`,
`precision(n)`, `unique`, `index`, `primary_key`, `collation(Collation::NoCase)` (also
`Collation::Binary` and `Collation::Named(..)`), `check("price >= 0")`, `comment(..)`
(PostgreSQL) and `generated("price * quantity")` for a stored generated column. The
type methods of [section 3.1](#31-creating-a-table) also exist on the builder for `add_column` and
`change_column`: `s.add_column("books", "pages", |c| { c.integer().default(0); })`.

`precision(n)` is the number of fractional-second digits (0 to 6) of a `timestamp`,
`datetime`, `time` or `interval` column. The default of `timestamp` and `datetime` is six, as in
Rails; `time` is `time(6)` on PostgreSQL and `time` on SQLite. `precision(None)`
writes none: on PostgreSQL `t.datetime("at").precision(None)` is the plain
`timestamp without time zone` that Rails calls `:timestamp`.

A default is a `DefaultValue`: any `SqlType` value or a string converts into one,
`DefaultValue::sql("now()")` is an expression and `DefaultValue::none()` is no
default.

### 3.6 Indexes, checks and foreign keys

`t.index(columns)` and `t.unique(columns)` (or `s.add_index(table, columns)`) return
an `IndexBuilder`: `.unique()`, `.name(..)`, `.where_("deleted_at IS NULL")` for a
partial index, `.expression("lower(email)")`, `.nulls_not_distinct()`, `.using("gin")`
and `.concurrently()` ([section 6.3](#63-concurrent-indexes)). `.using` takes a method name; the condition and the expression
are raw SQL, the index name is quoted. The expression replaces the columns: for a name that is unique in each
account, write `.expression("account_id, lower(name)")`. `columns` is anything that implements `Columns`: one
name, an array, a slice or a vector of names. Rails reads `"lower(email)"` there as an
expression; Loco takes it as a name and refuses it unless there is such a column. On SQLite a misspelled plain
name (`pubished_on`) is not refused: SQLite reads it as a string and indexes that. Set
[`strict_strings`](connections-and-schema.md#216-strict_strings-sqlite-without-double-quoted-string-literals) to
get an error.

`.desc(column)` sorts that column descending (Rails `order: { column: :desc }`), on
both databases; the other columns stay ascending. `.length(column, n)` is Rails'
`length: { column: n }` prefix length. Rails uses it on MySQL only and ignores it on
PostgreSQL and SQLite, and Loco does the same: the length is recorded (`Schema::recorded`,
[section 4.4](#44-inspecting-recorded-operations)) but not part of the SQL. Naming a column that is not in the index is a
configuration error.

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.add_index("books", ["author", "published_on"])
    .desc("published_on")
    .length("author", 10)
    .where_("published_on IS NOT NULL");
# }
```

creates `index_books_on_author_and_published_on` on `("author", "published_on" DESC)`, only for
rows with a `published_on`.

Indexes are named as Rails names them: `index_<table>_on_<a>_and_<b>`, unique or
not, and when that is longer than 62 bytes, `idx_on_<a>_<b>` cut short with a hash
(`idx_on_foo_bar_first_name_last_name_administrator_5939248142`).
`loco_orm::migrate::index_name(table, columns, expression)` returns the name.
`rename_column` and `rename_table` rename the indexes that were named this way, so
the name keeps describing the columns; a name given with `.name(..)` is kept.

`.if_not_exists()` on `add_index` and `.if_exists()` on `remove_index` skip the
operation when the index is already there, or is not. Rolling back undoes only what was done: an
`add_index(..).if_not_exists()` that found the index leaves it in place;
[section 4.5](#45-conditional-operations) says how both are decided. Without them, removing an index, foreign key
or check the table does not have is a configuration error, as it is an
`ArgumentError` in Rails; an operation on a table that was never created is a
database error.

`t.check_constraint(name, sql)` and `s.add_check_constraint(table, name, sql)` add a named `CHECK`;
`s.remove_check_constraint(table, name, sql)` takes the expression so it can be put back.
`s.remove_check_constraint_if_exists(..)` skips a check that is not there.
`s.remove_constraint(table, name)` drops a constraint of any kind and is irreversible.
`t.foreign_key(ref_table).column(columns).primary_key(ref_columns)` and `s.add_foreign_key(..)` return a
`ForeignKeyBuilder` with `on_delete`, `on_update`, `name`, `deferrable()`
(`DEFERRABLE INITIALLY DEFERRED`: checked at commit), `deferrable_immediate()`
(checked per statement until the transaction defers it), `validate(false)`
(PostgreSQL `NOT VALID`: existing rows are not checked; SQLite ignores it, as Rails
does), `if_not_exists()` and `if_exists()`. Deferrable keys work on both databases.
`s.remove_foreign_key(..)` takes the same arguments.

`s.add_foreign_key("books", "authors")` infers the columns the way Rails'
`add_foreign_key :books, :authors` does: `books.author_id` references `authors.id`.
`.column(..)` and `.primary_key(..)` name either side; for a composite key,
`.primary_key(["tenant_id", "id"])` alone infers `author_tenant_id` and `author_id`.
A single `.primary_key("code")` does not change the column, which is still `author_id`.
`s.remove_foreign_key("books", "authors")` removes it; if the key to `authors` is
on other columns, it is still the one removed. The key is looked up by its columns in
the database, so it is found when its name there is not the one it was created with.

**A removal takes only what has every option it was given.** `s.remove_foreign_key("books",
"authors").name("by_editor")` removes that key and no other on the column, and with
`.on_delete(OnDelete::Cascade)` a key that does not cascade stays: the migration fails with
`Error::Configuration`, as with Rails' `ArgumentError`. `validate_foreign_key` picks its key the
same way. `s.remove_index("books", "title")` removes the index on the column whatever its name, and
fails when there are several; `.name(..)`, `.unique()`, `.include(..)` and `.nulls_not_distinct()`
tell them apart. `remove_unique_constraint` compares the columns, the name and `deferrable`. A check
is found by its name alone, and so is an exclusion constraint that is given one. A table the
migrations did not make, or that `execute()` changed, is read from the database first.

With a name alone: `s.remove_foreign_key_named(table, name)`, `s.remove_index_named(table, name)` and, for a constraint of
any kind, `s.remove_constraint(table, name)`. With its columns alone: `s.remove_foreign_key_on(table, columns)` and
`s.validate_foreign_key_on(table, columns)`. The removals have no inverse, as in Rails.

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.create_table("events", |t| {
    t.id();
    t.datetime("starts_at").precision(0);
    t.decimal_unbounded("ratio");
    t.morph("subject").null().default("Book").key(|c| {
        c.string();
    });
    t.timestamps().null().precision(3).default_sql("CURRENT_TIMESTAMP");
});
s.add_foreign_key("books", "authors")
    .deferrable_immediate()
    .validate(false)
    .if_not_exists();
s.change_table("books", |t| {
    t.remove_check_constraint("pages_positive", "pages > 0");
    t.remove_foreign_key("publishers");
    t.remove_index("isbn");
});
# }
```

### 3.7 Changing tables

`s.change_table("books", |t| …)` gives the same `TableBuilder`, plus `t.remove(name)`,
`t.rename(from, to)`, `t.remove_index(columns)`, `t.remove_check_constraint(name, sql)`,
`t.remove_foreign_key(ref_table).column(columns).primary_key(ref_columns)`,
`t.remove_foreign_key(ref_table)`, `t.remove_foreign_key_named(name)`, `t.remove_foreign_key_on(columns)`, `t.remove_index_named(name)`, `t.remove_columns(columns)`,
`t.remove_columns_with(columns, |c| ..)` (reversible), `t.remove_morph(name)`, `t.remove_reference(name,
table)` (Rails `t.remove_references` / `t.remove_belongs_to`: the foreign key with `.foreign_key(true)`, and the column with every index on it),
`t.remove_timestamps()` (`updated_at`, then `created_at`; give the options they were added
with so the inverse can put them back) and the three column changes of [section 3.8](#38-changing-columns):
`t.change(column, |c| …)` (with `.from(|c| …)` to make it reversible),
`t.change_default(column, from, to)` and `t.change_null(column, nullable)` (with
`.backfill(value)`). Rails refuses `if_exists` / `if_not_exists` inside a `change_table` block
(`Table#remove`, `#column`, `#index`, `#references`, `#foreign_key` raise "Option if_not_exists will be
ignored"), and so does loco-orm: a column builder has no such method, and the option on an index, reference
or foreign key made in a block is an error when the migration runs. Write Rails' conditional clause instead:
`if t.column_exists("slug") { t.remove("slug"); }`. The `Schema` forms keep the options
(`add_column_if_not_exists`, `remove_column_if_exists`, `add_index(..).if_not_exists()`). Removing a column that does not exist is an error on PostgreSQL (the database's own "no such column"); SQLite rebuilds the table and drops nothing, as Rails does. Each call is recorded as its own operation, in order
(`s.operations()` lists them):

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.change_table("books", |t| {
    t.change("isbn", |c| {
        c.string().limit(20);
    })
    .from(|c| {
        c.string().limit(13);
    });
    t.change_default("pages", 0, 1);
    t.change_null("title", false).backfill("untitled".to_owned());
    t.remove_reference("editor_id", "editors");
    t.remove_timestamps().null();
    t.references("shelf_id", "shelves").null();
    t.index(["author", "published_on"])
        .desc("published_on")
        .where_("published_on IS NOT NULL");
});
# }
```

Using `change`, `change_default` or `change_null` in `create_table` is a configuration
error. On SQLite the three go through the table rebuild of [section 8.3](#83-sqlite-table-rebuilds). Outside a block:
`s.rename_table`, `s.add_column`, `s.remove_column`, `s.remove_column_with` (which
takes the column's definition so it can be put back; without a type in it, it cannot), `s.remove_columns(table, ["a", "b"])`
(one `ALTER TABLE` on PostgreSQL; `s.remove_columns_with(table, columns, |c| ..)` gives them
one definition and is reversible), `s.rename_column`,
`s.drop_table` and `s.drop_table_with` (which takes the table's definition).

**Asking the live schema.** `t.column_exists("c")`, `t.index_exists(["a", "b"])`,
`t.foreign_key_exists("owners")` / `t.foreign_key_name_exists("by_owner")` / `t.foreign_key_exists_on("owner_id")` and
`t.check_constraint_exists("price_ok")` (and
`s.column_exists(table, c)` / `s.index_exists(table, cols)` outside a block) answer from the
database being migrated, so a migration can be re-run safely. Inside a block they also
see the block's own earlier `column`, `remove`, `rename`, `index`, `remove_index`, `timestamps`, `references`, `morph`, `foreign_key` and `check` (and their removals);
`t.index_exists_with("email", |i| i.unique)`, and the same on `s`, asks for an index with options (see
[Reading the schema back](#reading-the-schema-back)).
Every probe also sees what the migration did earlier (tables made, dropped or renamed;
columns and indexes added, removed or renamed), as in Rails where each operation runs at
once. Where there is no database (`Migrator::plan`, `recorded`, catalog replay) that is all they
see, and a table the migration did not make answers `false`. Operations restricted with `s.on(..)` are
not counted outside that block. The body is recorded twice (once to learn which tables it
asks about), so keep it free of side effects.

What a migration was told is kept with its row in `schema_migrations`. Rolling back gives `change` the same
answers, so it removes what the migration made and leaves what was there before. A `down` you write yourself is
told what the database has now. When nothing was kept (the migration ran before Loco kept this, or came with a
schema file), rolling back goes by what the database has now too, and a warning names each question.

```rust
# use loco_orm::prelude::*;
# use loco_orm::migrate::Schema;
# fn m(s: &mut Schema) {
s.change_table("posts", |t| {
    if !t.column_exists("slug") {
        t.string("slug").null();
    }
    if !t.index_exists("slug") {
        t.index("slug");
    }
});
# }
```

### 3.8 Changing columns

`s.change_column_null(table, column, false)` makes a column `NOT NULL`;
`.backfill(value)` on the `ChangeNullBuilder` first replaces the `NULL`s. As in Rails'
`change_column_null(table, column, true, value)`, a backfill given with `true` is used
when the change is reverted, which makes the column `NOT NULL` again.
`s.change_column_default(table, column, from, to)` changes the default. It takes both
values, so it is always reversible (`change_column_default(table, column, 1)` with one value
does not compile). Rails' one-value
`change_column_default(table, column, value)` is `s.change_column_default_to(table, column, value)`
(`t.change_default_to(column, value)` inside `change_table`): it records no old
default, so reverting it fails with `Error::Irreversible`. SQLite rebuilds the table;
PostgreSQL runs `ALTER COLUMN .. SET DEFAULT` (`DROP DEFAULT` for
`DefaultValue::none()`).
`s.change_column(table, column, |c| …)` changes the type and options; it is
irreversible unless the `ChangeColumnBuilder` is told the previous definition:

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.change_column("books", "isbn", |c| {
    c.string().limit(20);
})
.from(|c| {
    c.string().limit(13);
});
# }
```

The default and the nullability have their own steps, and both run on SQLite (table
rebuild) and PostgreSQL (`ALTER COLUMN`):

```rust
# use loco_orm::migrate::prelude::*;
# use loco_orm::migrate::{Migrations, Migrator};
# use loco_orm::{raw, Db, Error};
struct Base;
impl Change for Base {
    fn change(&self, s: &mut Schema) {
        s.create_table("tallies", |t| {
            t.id();
            t.integer("votes").default(0);
            t.string("label").null();
        });
    }
}
struct Tune;
impl Change for Tune {
    fn change(&self, s: &mut Schema) {
        // One value: irreversible. Give `from` too, and it can be reverted.
        s.change_column_default_to("tallies", "votes", 5);
        s.change_column_null("tallies", "label", false).backfill("none".to_owned());
    }
}
# #[tokio::main]
# async fn main() -> loco_orm::Result<()> {
# let db = Db::connect("sqlite::memory:").await?;
let migrator = Migrator::new(&db, Migrations::new().add(1, "base", Base).add(2, "tune", Tune));
migrator.up().await?;
raw::execute("INSERT INTO tallies (label) VALUES ('a')").run().on(&db).await?;
let (votes,): (i64,) = raw::query("SELECT votes FROM tallies").one().on(&db).await?;
assert_eq!(votes, 5);
let reverted = migrator.down(1).await;
assert!(matches!(reverted, Err(Error::Irreversible { .. })));
# Ok(())
# }
```

#### Converting values: `using`

On PostgreSQL the statement has no `USING` unless you ask for one, as in Rails, and PostgreSQL
refuses a type the old one has no automatic cast to (`varchar` to `integer`). `.cast_as()` is
Rails' `cast_as:`, `USING CAST("col" AS <type>)`, and `.using(sql)` gives the expression (Rails'
`change_column(.., using: ..)`). `.using_back(sql)` is `using` for the reverse direction and needs
`.from(..)`. The type, array-ness and default all come from the
builder, so a `varchar` becomes a `timestamptz`, or a `varchar` becomes a `text[]`:

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.change_column("strings", "somedate", |c| {
    c.timestamp().null();
})
.using("CAST(\"somedate\" AS timestamptz)");

s.change_column("pg_arrays", "snippets", |c| {
    c.array(|e| {
        e.text();
    })
    .default_sql("'{}'");
})
.using("string_to_array(\"snippets\", ',')");

s.change_column("strings", "position", |c| {
    c.integer();
})
.cast_as(); // USING CAST("position" AS integer)
# }
```

`timestamp()` is `timestamptz` on PostgreSQL and `datetime()` is `timestamp`. A column
that is not an array does not become one without a `using` — PostgreSQL rejects the cast,
and the migration fails with `Error::Database`. Both are ignored on SQLite, whose
table rebuild copies the values as they are.

### 3.9 Enums and views

`s.create_enum("mood", ["happy", "sad"])` creates a PostgreSQL enum type (on SQLite
it only records the values for `enum_native` columns); `s.drop_enum(name, values)`
and `s.add_enum_value(name, value)`, which puts the value last.
`s.add_enum_value_with("mood", "calm", |v| { v.before("sad").if_not_exists(); })` takes Rails'
`before`, `after` and `if_not_exists`. `s.create_view(name, sql)` and
`s.drop_view(name, sql)`: redefine a view with a `drop_view` of the old SQL followed by a
`create_view` of the new. A model over a view is `#[model(view, table_name = "..")]` with a `#[primary_key]`
(`PublishedBook::find` works, `new`, `change` and `delete` do not compile).

`s.create_materialized_view(name, sql)` and `s.drop_materialized_view(name, sql)` are PostgreSQL
only (left out on SQLite, which has none; give SQLite a plain `create_view` in an
`s.on(Dialect::Sqlite, ..)` branch). A materialized view holds the rows of the last refresh:
`db.refresh_materialized_view::<Model>(false).await?` is `REFRESH MATERIALIZED VIEW` (`true`
adds `CONCURRENTLY`, which needs a unique index) and is `Error::Unsupported` on SQLite. As in
Rails, `db.schema().views()` and `view_exists` count a materialized view as a view, and the
schema dump writes every view after what it reads (`s.create_view(..)`, `s.create_materialized_view(..)`)
as `SchemaDump::views`; the stored query is the database's own text of it (PostgreSQL rewrites it).

### 3.10 Execute SQL

`s.execute(sql)` runs any statement and cannot be reverted;
`s.execute_with_down(up_sql, down_sql)` can. `s.on(Dialect::Postgres, |s| …)`
records operations for one dialect only.

What such a statement creates is in the schema dump too: for sequences, functions, triggers,
composite types, domains and range types the dump writes the
database's own SQL as `s.execute(..)`. So it does for what the DSL has no word for on a table: a
deferrable primary key, the settings of a column, rules, statistics and comments on them. What it
cannot write (a base type, an operator, a publication, a text search configuration, a cast, an event trigger,
a foreign table or its server, an object in another PostgreSQL schema, privileges and default privileges, an
inherited column that differs from its parent's) is in `SchemaDump::not_dumped`, and `cargo loco db schema` prints each by name.

A SQLite table made by raw SQL is written in the DSL where the DSL can say it, so a database loaded
from the dump spells some things its own way, with the same effect: type names are in lower case, an
`INTEGER PRIMARY KEY` says `NOT NULL` (SQLite still fills it when it is left out), a foreign key or a
check without a name gets one, `REFERENCES p` names the column (`p (id)`), foreign keys may stand in another order, `DEFAULT 1.50` is `1.5`, a view
with a column list names its columns in a `WITH`, and comments in the SQL are gone. A table the DSL cannot say (`STRICT`, a named key) keeps its own SQL.

### 3.11 Messages

```rust
# use loco_orm::migrate::prelude::*;
# fn main() {}
# fn run(s: &mut Schema) {
s.say("Slugs come from titles");            // -- Slugs come from titles
s.say_subitem("in lower case");             //    -> in lower case
s.say_with_time("Backfilling slugs", |s| {  // -- Backfilling slugs
    s.execute("UPDATE posts SET slug = lower(title)");
});                                         //    -> 0.0123s
s.suppress_messages(|s| s.say("not written"));
# }
```

A message is written when the migration gets to it, up and down. `cargo loco db` prints it, an app
that migrates at start logs it, and `Migrator::on_event` sends it as `Event::Message`. A body only
records, so `say_with_time` cannot write Rails' `-> 12 rows` line.

## 4. Reversing

### 4.1 Using the `change` method

The runner reverts `change` by running the inverse of each operation in reverse
order: `create_table` ↔ `drop_table_with`, `add_column` ↔ `remove_column_with`,
`add_index` ↔ `remove_index`, `rename_*` swapped, `change_column_null` and
`change_column_default` swapped, `create_enum` ↔ `drop_enum`, `create_view` ↔ `drop_view`,
and so on. Operations without enough information to invert — `drop_table`,
`remove_column`, `remove_columns`, `change_column` without `.from`, `add_enum_value`, `execute` — make
the revert fail with `Error::Irreversible { version, operation, reason }` before any
statement runs; `reason` says what would make it reversible (`remove_column is only reversible if given a
type: use remove_column_with`). `Migrations::check_reversible()` finds them without a database, and
`Migrations::operations(version, Direction::Down)` lists what a revert would do.

Reverting `remove_column_with` adds the column and not the indexes that held it, as in Rails. On
SQLite an index over several columns had stayed on the others when the column went; it stays so
([Write SQL](writes.md#144-write-sql-touches-and-the-remaining-sti-rows)).

Reverting `drop_table_with` or `remove_column_with` brings back the structure and not the rows: the table is
empty, the column holds its default or `NULL`. The column comes back as the last one of the table. The same holds for
`drop_join_table`, `remove_reference` and `remove_morph`, and for the same calls in a `change_table`.

Reverting `change_column_null(table, column, false)` with a `.backfill(value)` lets the column hold `NULL` again.
The rows that were filled keep `value`: nothing records which ones they were.

Reverting a removal makes what the removal describes, as in Rails. `s.remove_index("items", "big")`
also removes an index that was made with `.unique()` or `.include(["sku"])`, and its revert makes a plain
one on `big`. The revert of the migration that made the first index then does not find it, and fails. Give the
removal the options the index has, so that it comes back the same.

A `NOT NULL` column without a default cannot be added to a table that has rows, so reverting
`remove_column_with` for one fails there. So does reverting `remove_timestamps`, as in Rails: both columns are
`NOT NULL`. Give a default, which is used only on the way back:

```rust
# use loco_orm::migrate::prelude::*;
# fn f(s: &mut Schema) {
s.remove_timestamps_with("audits", |c| {
    c.default_sql("CURRENT_TIMESTAMP");
});
# }
```

### 4.2 Using the `up`/`down` methods

When the inverse is not mechanical, implement `up` and `down` instead of `change`:

```rust
use loco_orm::migrate::prelude::*;

pub struct Backfill;

impl Change for Backfill {
    fn up(&self, s: &mut Schema) {
        s.execute("UPDATE books SET views = 0 WHERE views IS NULL");
    }
    fn down(&self, _s: &mut Schema) {}
}
```

A migration that only writes `up` is irreversible: its `down` is
`Error::Irreversible`. That is also how to prevent a revert on purpose.

### 4.3 Reverting previous migrations

`s.revert(|s| …)` records the inverse of what the closure describes, so a later
migration can undo an earlier one by repeating its body. `s.revert_migration(&m)`
does the same with the earlier migration itself (Rails `revert SomeMigration`): it
records `m`'s `down`, and reverted it runs `m`'s `up`, so it works for `change` and
`up`/`down` migrations alike.

Inside `change`, three blocks choose what runs in each direction, so a migration
with one data step does not have to become an `up`/`down` pair:

- `s.reversible(|dir| { dir.up(|s| …); dir.down(|s| …); })` runs the `up` block
  going up and the `down` block going down (Rails `reversible do |dir|`);
- `s.up_only(|s| …)` runs going up and is skipped going down, for a backfill of a
  column the same migration adds;
- `s.revert` and `s.revert_migration` swap them like any other operation.

```rust
# use loco_orm::migrate::prelude::*;
# struct AddPonies;
# impl Change for AddPonies {
#     fn change(&self, s: &mut Schema) {
#         s.create_table("ponies", |t| {
#             t.id();
#         });
#     }
# }
struct GuideBlocks;
impl Change for GuideBlocks {
    fn change(&self, s: &mut Schema) {
        s.add_column("horses", "state", |c| {
            c.string().null();
        });
        s.reversible(|dir| {
            dir.up(|s| s.execute("UPDATE horses SET state = 'active'"));
            dir.down(|s| s.execute("UPDATE horses SET name = state"));
        });
        s.up_only(|s| s.execute("UPDATE horses SET name = 'migrated'"));
        s.revert_migration(&AddPonies);
    }
}
```

Going down it runs in reverse order: `ponies` is created again, the
`up_only` block is skipped, `UPDATE horses SET name = state` runs, and `state` is
removed. Each block is one recorded operation (`reversible`, `up_only`). The blocks
record, they do not run: the closures are called when the migration is recorded,
so they hold schema operations and SQL, not Rust code that reads rows.

### 4.4 Inspecting recorded operations

`s.recorded()` returns the recorded operations with their arguments, as a
`RecordedOp` per operation, in the order `s.operations()` lists them (Rails'
`CommandRecorder#commands`). Inside `revert` each one is recorded as its inverse:

```rust
# use loco_orm::migrate::prelude::*;
# use loco_orm::migrate::RecordedOp;
let mut s = Schema::new();
s.revert(|s| s.rename_table("books", "volumes"));
assert_eq!(
    s.recorded(),
    [RecordedOp::RenameTable { from: "volumes".to_owned(), to: "books".to_owned() }]
);
```

`Migrations::recorded(version, direction)` gives the same list for one migration, as `Result<Vec<RecordedOp>>` (an unknown version is an error).
`RecordedOp::verb()` is the operation's name (`rename_table`), and an operation with no
inverse is `RecordedOp::Irreversible(op)` (`is_irreversible()`; only where an operation is turned into its inverse, in the `Down` direction or inside `revert`: anywhere else `recorded(version, Direction::Up)` lists the operations as written), so a revert of
`t.remove("name")` shows which column it could not put back. The arguments are plain
data: a `CreateTable` carries a `TableSpec` (its `ColumnSpec`s, with a `ColumnType`
each, `IndexSpec`s, `ForeignKeySpec`s and `CheckSpec`s; `column(name)` finds one), and
`add_reference` carries a `ReferenceSpec` whose `foreign_key` is `None` unless
`.foreign_key(true)` was given. `s.recorded()` returns a new `Vec` because builders are read
when it is called; changing a `RecordedOp` changes nothing in the migration.

### 4.5 Conditional operations

`.if_not_exists()`, `.if_exists()` and the methods with these words in their name do nothing when there is
nothing to do. So does `create_enum` when the type is there, as in Rails.

- **Going up**, the database is asked when the turn of the operation comes, after the operations before it have
  run. It does not matter who made the table or the column: an earlier migration, `execute()`, or somebody by
  hand.
- **What was done is written down** in the `conditional_operations` column of `schema_migrations`, in the
  transaction of the migration: a line such as `ran column notes.body` or `skipped index notes.by_body`.
  A migration without a transaction writes it after each operation. The answers to `column_exists` and the like
  are kept there too ([section 3.7](#37-changing-tables)).
- **Going down**, an operation that did nothing has nothing to undo. A table, column or index that was there
  before the migration stays, with its rows. One exception, as in Rails: undoing `drop_enum_if_exists` makes
  the type, also when there was none to drop.

A migration that ran before Loco kept this, or that came with a schema file, has nothing written down. Then the
earlier migrations say what it did. When they cannot (the table was changed by `execute()`, or no
migration made it), the object is left in place and a warning names it: drop it by hand if the migration made
it.

The column is added to an existing `schema_migrations` by the first migration that needs it. When that is not
allowed, the migration runs and a warning says that nothing is kept.

On SQLite, a plain operation that rebuilds a table cannot follow an `execute()` that changed this table in the
same migration: give the `execute()` a migration of its own.

## 5. Running migrations

```rust
# use loco_orm::prelude::*;
# use loco_orm::migrate::{Migrations, Migrator};
# async fn run(db: &Db, all: Migrations) -> Result<()> {
let applied = Migrator::new(db, all).up().await?;
for m in &applied {
    println!("{} {} {:?} ({:?})", m.version, m.name, m.direction, m.elapsed);
}
# Ok(()) }
```

Every method returns the `Applied` migrations in the order they ran.

| Rails | Loco |
|---|---|
| `db:migrate` | `up()` |
| `db:migrate VERSION=x` | `up_to(x)` / `down_to(x)` |
| `db:migrate:up VERSION=x` / `db:migrate:down VERSION=x` | `run(x, Direction::Up)` / `run(x, Direction::Down)` |
| `ActiveRecord::Migration.check_all_pending!` | `check_pending()`; for several databases, `Migrator::check_all_pending(&migrators)` |
| `db:forward STEP=n` | `forward(n)`: the next `n` after the latest applied |
| `db:rollback STEP=n` | `down(n)` |
| `db:migrate:redo STEP=n` | `redo(n)` |
| `db:migrate:reset` | `reset()`: drop everything migrations can create (PostgreSQL: in the current schema, except what an extension owns, and the schemas an applied migration made with `create_schema`), then `up()`. Like Rails' drop of the whole database, it is for a database whose contents you can lose: tables, schemas and rows made without a migration go too, and so does what uses them in other schemas (a column of a dropped enum). A schema made with `execute()` stays, so write `CREATE SCHEMA IF NOT EXISTS` there, or `up()` fails on it |
| `db:migrate:status` | `status()` |

In a Loco app: `cargo loco db migrate`, `cargo loco db rollback`,
`cargo loco db status`.

The version given to `up_to`, `down_to` or `run` must be one of the migrations
(`up_to` and `down_to` also take `0`, the empty schema): any other is
`Error::UnknownMigrationVersion` and nothing runs. `run` applies or reverts that one
migration whatever else is pending, and returns `None` when it is already in that
state.

To refuse to start on an old schema, as Rails' `CheckPending` does, call
`check_pending()` at boot: it is `Error::PendingMigrations { versions, names }` while a
migration in the code is not applied.

```rust
# use loco_orm::prelude::*;
# use loco_orm::migrate::{Migrations, Migrator};
# async fn boot(db: &Db, all: Migrations) -> Result<()> {
match Migrator::new(db, all).check_pending().await {
    Ok(()) => {}
    Err(Error::PendingMigrations { versions, .. }) => {
        eprintln!("run `cargo loco db migrate` first: {versions:?} pending");
    }
    Err(other) => return Err(other),
}
# Ok(()) }
```

### 5.1 Status and version control

`status()` returns a `Status` per version: `version`, `name`, `applied_at` and a
`MigrationState` (`use loco_orm::migrate::{Migrator, MigrationState, Migrations};`, or `loco_orm::migrate::prelude::*`): `Pending`, `Applied`, `Dirty` ([section 6.2](#62-non-transactional-migrations)) or `Missing` (applied in the database
but no longer in the code). `Status` prints as one `db:migrate:status` line and
`status_table()` is the whole table, header first:

```text
 Status   Migration ID    Migration Name
--------------------------------------------------
   up     20240101        Create posts
  down    20240102        Add tags
```

`println!("{}", migrator.status_table().await?)` is what `cargo loco db status` shows. A missing version does not block `up`; reverting one is
`Error::Configuration`. `down` with nothing applied, or with more steps than there are,
reverts what there is and is no error, as in Rails; the command says so. A version merged late, lower than ones already applied, runs
on the next `up`, on the tables as they are: what a later migration removed stays removed.

When two branches pick the same version for different migrations, only one of them runs.
The ledger has its name, so `up`, `down` and `check_pending` refuse a version that was
applied under another name than the code gives it, and `Status::reused` tells of it.
Give the one that has not run a version of its own. If it is the same migration under a
new name, `cargo loco db migrations repair --applied` (`repair(version, Mark::Applied)`)
records the new name. Rails does not notice this.

`current_version()` is Rails' `current_version`: the highest version applied, or
`None` before the first migration. A `Dirty` version ([section 6.2](#62-non-transactional-migrations)) does not count; a
`Missing` one does, because it is applied. A version is an `i64`
(`20260101120000`).

```rust
# use loco_orm::prelude::*;
# use loco_orm::migrate::{Migrations, Migrator};
# async fn run(db: &Db, all: Migrations) -> Result<()> {
let migrator = Migrator::new(db, all);
migrator.up().await?;
if let Some(version) = migrator.current_version().await? {
    println!("schema at {version}");
}
# Ok(()) }
```

### 5.2 Changing the output

`Migrator::new(db, all).on_event(|e| …)` receives an `Event` for each step:
`MigrationStarted`, `OperationStarted` (with the operation's description, such as
`add_column books.pages`), `OperationFinished` and `MigrationFinished`.
`OperationFinished` carries `statements`, how many SQL statements the operation
sent, and `elapsed`, how long they took (Rails' `-> 0.0012s` line); the runner's own
`schema_migrations` bookkeeping is not counted. A `create_table` whose references
have `index(false)` is one statement on both dialects; each index adds one. For
every statement the pool runs, bookkeeping included, use `Db::on_statement`.

### 5.3 Plans

`plan(Direction::Up, Dialect::Sqlite)` returns the SQL every migration would run,
without a database: a `-- <version> <name>` line, then the statements. Where only the database can tell
whether a conditional operation has something to do, a comment before its statement says so.

Every runner call in one place, on an in-memory SQLite database:

```rust
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Mark, Migrator};
use loco_orm::prelude::*;

struct Posts;
impl Change for Posts {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| { t.id(); t.string("title"); });
    }
}
struct Tags;
impl Change for Tags {
    fn change(&self, s: &mut Schema) {
        s.create_table("tags", |t| { t.id(); t.string("name"); });
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let all = || Migrations::new().add(20240101, "Create posts", Posts).add(20240102, "Add tags", Tags);
    let migrator = Migrator::new(&db, all());

    // The SQL, without touching the database.
    let sql = migrator.plan(Direction::Up, Dialect::Sqlite)?;
    assert!(sql.iter().any(|line| line.starts_with("-- 20240101")));

    assert_eq!(migrator.up_to(20240101).await?.len(), 1);   // db:migrate VERSION=20240101
    assert!(migrator.check_pending().await.is_err());       // the second is still pending
    assert_eq!(migrator.up().await?.len(), 1);
    assert_eq!(migrator.status().await?.len(), 2);
    assert!(migrator.status_table().await?.contains("Add tags"));

    assert_eq!(migrator.down(1).await?.len(), 1);           // db:rollback
    assert_eq!(migrator.redo(1).await?.len(), 2);           // down, then up again
    assert_eq!(migrator.down_to(0).await?.len(), 1);        // back to the empty schema
    assert_eq!(migrator.reset().await?.len(), 2);           // drop everything, then up()

    // Hand-fix a version, then record it (section 6.2).
    migrator.repair(20240102, Mark::Applied).await?;
    Ok(())
}
```

## Data steps

`Schema::run(|db| ..)` and `Schema::run_with_down(up, down)` put a Rust closure in the operation
list. It gets the migration's own `Connection`, runs inside the migration's transaction, and
returns a `DataFuture` (`loco_orm::migrate::DataFuture`, a boxed future of `Result<()>`); the
closure with its name is a `DataStep` (`loco_orm::migrate::DataStep`), which is what `up` and
`down` show in a plan. `run` has no inverse, so going down fails with `Error::Irreversible`
before anything runs; `run_with_down` is reversible.

```rust
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::prelude::*;

struct Seeded;
impl Change for Seeded {
    fn change(&self, s: &mut Schema) {
        s.create_table("seed_tags", |t| { t.id(); t.string("name"); });
        s.run_with_down(
            |db| Box::pin(async move {
                raw::execute("INSERT INTO seed_tags (name) VALUES ('rust')").run().on(db).await?;
                Ok(())
            }),
            |db| Box::pin(async move {
                raw::execute("DELETE FROM seed_tags").run().on(db).await?;
                Ok(())
            }),
        );
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let migrator = Migrator::new(&db, Migrations::new().add(20240101, "Seed tags", Seeded));
    migrator.up().await?;
    assert_eq!(raw::query::<(String,)>("SELECT name FROM seed_tags").all().on(&db).await?.len(), 1);
    migrator.down(1).await?;   // the down step runs, then the table is dropped
    Ok(())
}
```

## 6. Transactions and safety

### 6.1 Transactions

Each migration runs in its own transaction, together with its `schema_migrations`
row: a failing migration leaves no trace and the ones before it stay applied.

A failure is reported as `Event::MigrationFailed`, with the version, the name, the
direction and whether the migration stopped half way. In a Loco app the error of
`cargo loco db migrate` names the migration, and `cargo loco db rollback` without a
number is then refused: the last migration *applied* is the one before the failed one.
`cargo loco db rollback 1` reverts that one.

The `statement_timeout` of the connection does not apply to a migration: building an
index on a large table may take longer than any request should. Set one for a single
migration with `s.execute("SET LOCAL statement_timeout = '15min'")`.

### 6.2 Non-transactional migrations

`fn transactional(&self) -> bool { false }` on a `Change` runs it statement by
statement, recording progress in `schema_migrations`. If one fails, the version is
`Dirty` and every later `up` or `down` fails with
`Error::MigrationDirty { version, completed_operations }` until it is resolved by
hand and recorded with `repair(version, Mark::Applied)` or
`repair(version, Mark::Reverted)`.

In a Loco app that is `cargo loco db migrations repair`:

| Command | When |
|---|---|
| `db migrations repair` | it stopped before its first operation was done; an invalid index it left is dropped first |
| `db migrations repair --reverted` | you undid what it did by hand |
| `db migrations repair --applied` | you did the rest of it by hand |

`Migrator::stopped(direction)` is the migration in question, with the operations that
completed and the invalid indexes it left.

### 6.3 Concurrent indexes

`.concurrently()` on an index makes the migration non-transactional on PostgreSQL
(where `CREATE INDEX CONCURRENTLY` cannot run in a transaction). SQLite ignores it.

A concurrent index that fails, for example a unique one over duplicate rows, stays in
the table as an `INVALID` index, and the migration stops half way. Correct the rows, run
`cargo loco db migrations repair`, which drops the invalid index, then `cargo loco db
migrate`.

### 6.4 The lock

Two processes migrating at once do not both apply a version. PostgreSQL takes an
advisory lock; SQLite takes the write lock per migration. Waiting longer than
`lock_timeout` (60 seconds unless `Migrator::lock_timeout` says otherwise) is
`Error::MigrationLocked`.

## 7. Checking a model against its table

`db.check_schema::<Book>()` compares the model's columns with the live table and
returns one `Drift` per difference: `table`, `column` (an `Option<String>`: a missing table has none), a `DriftKind` (`loco_orm::migrate::DriftKind`) and a sentence.

| `DriftKind` | Meaning |
|---|---|
| `MissingTable` | the table does not exist |
| `MissingColumn` | the model has a column the table lacks |
| `ExtraColumn` | the table has a column the model lacks — harmless when nullable or defaulted |
| `TypeMismatch` | a value of the field's type is not written to the column and read back: a `String` on an `interval` or a native enum. A domain counts as its base type. SQLite keeps any value in any column; there it says that the column is declared for another kind of value |
| `NullabilityMismatch` | `Option<T>` against `NOT NULL`, or `T` against a nullable column |
| `KeyMismatch` | the primary key differs |
| `DefaultMismatch` | `#[column(default)]` on a column without a database default |

An empty list means they agree; run it in a test after `up()`.

## 8a. Reference: constraints, reflection and database tasks

The pieces the sections above use without naming, in one place.

### Constraints and table shapes

- **Unique and exclusion constraints (PostgreSQL).** A table-level `UNIQUE` is a `UniqueSpec`,
  built with a `UniqueBuilder` (`name(..)`, `deferrable()` / `deferrable_immediate()`); an exclusion constraint is an
  `ExclusionSpec`, built with an `ExclusionBuilder` (`using(..)`, `where_(..)`, `name(..)`, `deferrable()` / `deferrable_immediate()`).
  Both can be added and removed: in `change_table`, `t.exclusion_constraint(expr)` adds one,
  `t.remove_exclusion_constraint(expr)` removes it and `t.remove_exclusion_constraint_named("..")`
  removes one by name (the named form has no inverse), and `Schema::remove_exclusion_constraint`
  / `remove_exclusion_constraint_named` are the same on the schema. The default names are Rails':
  `unique_constraint_name` is `uniq_rails_` and a hash of the table and columns, and
  `exclusion_constraint_name` is `excl_rails_` and a hash of the table and expression. `Deferral` is the
  `DEFERRABLE INITIALLY IMMEDIATE` or `DEFERRABLE INITIALLY DEFERRED` they set.
- **A reference by name.** `t.foreign_key("authors")` is a foreign key to `authors(id)` from
  `author_id`. A polymorphic reference is a `MorphSpec`: `<name>_type`, `<name>_id` and an
  index unless `index(false)`. `TimestampsSpec` is `created_at` and `updated_at` added to, or
  removed from, an existing table; `Schema::remove_timestamps_with(..)` removes the ones defined
  with those options.
- **A join table with options.** `join_table(a, b)` returns a `JoinTable` (described by a
  `JoinTableSpec`: the two tables as given and the `table_name(..)` override); finish it with
  `.create(..)` or `.drop(..)`.
- **A table from a query.** `Schema::create_table_as_query(name, &source)` takes a `SelectSource`: a `Query` or
  a `Select`; `select_sql(dialect)` shows the statement it will run, values written in place.
  `Schema::create_table_as(name, sql)` takes raw SQL.
- **Drop if exists.** `Schema::drop_table_with_if_exists(name, ..)` is
  `drop_table(name, if_exists: true) { … }`: reversible, and `IF EXISTS`.
- **`reversible`.** `reversible(|dir| …)` runs the operations `dir.up` recorded going up and the
  operations `dir.down` recorded going down (`Reversible`).

### Migration files and scopes

A file is `<version>_<name>[.<scope>].<ext>`, a `MigrationFile`; `migrate::scan_migration_files(&[dir])` reads every
one under each directory, subdirectories too, ordered by version. A scope is a Rails engine's migrations:
`Migrations::add_scoped(version, name, scope, migration)` adds one, `Migrations::in_scope(Some(scope))` lists a scope's
(`None`: the unscoped ones) in the order they were added, and `from_dir_in(base, dir)` reads
`dir` relative to `base`. `CopyOptions::on_copy` is called with `(scope, copy, original path)`
after each copy. `Migrator::ledger_table_name()` is the ledger table's name
(`schema_migrations`, with any affixes), `Migrator::take_messages()` hands over the progress
lines written so far and forgets them, and `InternalMetadata::is_enabled()` / `named_with(prefix,
suffix)` say whether the `ar_internal_metadata` table is kept and what it is called.
`MigrateOutcome` is what `migrate` answers.

### Reading the schema back

`db.schema()` is a `SchemaReader`. It answers by typed column or by table name:
`schema.column_of(Post::title)`, `primary_key_of`, `table_exists_of`, `foreign_keys_of`,
`check_constraints_of`, `foreign_key_exists_of(Post::author_id)` and `index_exists_of(Post::slug)`
(an index on exactly that one column) for a model; `index_name_exists("posts", "by_slug")` (table, then index name),
`data_sources()` (tables, then views) and `virtual_tables()` (SQLite; empty elsewhere) by name.
```rust
# use loco_orm::prelude::*;
# use loco_orm::raw;
# #[model(table_name = "sr_authors")]
# pub struct Author { pub id: Id<Author>, pub name: String }
# #[model(table_name = "sr_posts")]
# #[belongs_to(author: Author)]
# pub struct Post { pub id: Id<Post>, pub author_id: Id<Author>, pub slug: String }
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = Db::connect("sqlite::memory:").await?;
# raw::execute("CREATE TABLE sr_authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL)").run().on(&db).await?;
# raw::execute("CREATE TABLE sr_posts (id INTEGER PRIMARY KEY, author_id INTEGER NOT NULL REFERENCES sr_authors(id), slug TEXT NOT NULL)").run().on(&db).await?;
raw::execute("CREATE INDEX by_slug ON sr_posts (slug)").run().on(&db).await?;
let schema = db.schema();
assert!(schema.index_exists_of(Post::slug).await?);          // an index on exactly that column
assert!(!schema.index_exists_of(Post::author_id).await?);
assert!(schema.foreign_key_exists_of(Post::author_id).await?);
assert!(schema.index_name_exists("sr_posts", "by_slug").await?);
# Ok(()) }
```

Rails' `column_exists?`, `index_exists?`, `foreign_key_exists?` and `check_constraint_exists?` take
options. Here the `_with` forms do, as a closure over what was read. No columns means any index of the table:

```rust
# use loco_orm::prelude::*;
# use loco_orm::raw;
use loco_orm::reflect::DbColumnType;
# #[tokio::main]
# async fn main() -> Result<()> {
# let db = Db::connect("sqlite::memory:").await?;
# raw::execute("CREATE TABLE hx_authors (id INTEGER PRIMARY KEY)").run().on(&db).await?;
# raw::execute("CREATE TABLE hx_posts (id INTEGER PRIMARY KEY, writer_id INTEGER REFERENCES hx_authors(id), slug varchar(80) NOT NULL, CONSTRAINT slug_ok CHECK (slug <> ''))").run().on(&db).await?;
# raw::execute("CREATE UNIQUE INDEX by_slug ON hx_posts (slug)").run().on(&db).await?;
let schema = db.schema();
assert!(schema.column_exists_with("hx_posts", "slug", |c| c.ty == DbColumnType::Varchar && c.limit == Some(80)).await?);
assert!(schema.index_exists_with("hx_posts", &["slug"], |i| i.unique && i.name == "by_slug").await?);
assert!(schema.foreign_key_exists_with("hx_posts", |k| k.to_table == "hx_authors" && k.column() == "writer_id").await?);
assert!(schema.check_constraint_exists_with("hx_posts", |c| c.name.as_deref() == Some("slug_ok") && c.validated).await?);
# Ok(()) }
```

What it reads is typed: a `DbColumn` (`default_bool()` for a boolean literal, `default_expression()`
for one like `now()`), a `DbForeignKey` (a composite key has several `columns`; its `DbAction` is
what it does when the referenced row changes), a `DbCheck`, a `DbUnique`, a `DbExclusion` and a
`DbVirtualTable` (`CREATE VIRTUAL TABLE name USING module(values)`).

On PostgreSQL `DbColumn::serial` is Rails' `serial?`: the default draws from `<table>_<column>_seq` (names
cut to 63 bytes as Rails does). A column drawing from any other sequence is `identity` but not `serial`.

### Dumping and database tasks

`SchemaDump` is a database's schema, read back and ready to render; `SchemaFile` says where a
database's schema is dumped and `SchemaFormat` what the file holds. `DumpOptions::ignore_where(..)`
leaves out every table the predicate answers `true` for (`ignore_tables = [/^x/]`) and
`fk_ignore_where(..)` dumps a foreign key without its name when the predicate answers `true` for
it. `DbConfig` knows `is_local()` (SQLite files and servers on this machine, which a task may
change), `schema_file()` and `schema_cache_path()`.

`DatabaseTasks` is `rails db:*`. `create`, `drop` and `purge` (drop, then create) act on the database
they are given. `create_all`, `drop_all` and `purge_all` act on every local database and leave one on
a remote host alone; the first two answer with a `CreateReport`.
`drop_checked` and `purge_checked` are `db:drop` and `db:purge`: first
`check_protected_environments`, which reads the environment stored in the database and refuses
when it is protected, then the work. `truncate_all` empties every table except
the migrator's two (`schema_migrations` and `ar_internal_metadata`, or the names below), `dump_all` dumps every database (a file two databases share is written
once), `schema_dump_path` says where a config's schema is dumped, `db_dir` is the database
directory and `target_version(Some("042"))` reads `VERSION` as a number (`042` is 42, as is
`2000_01_01_000042`).

```rust
# use loco_orm::migrate::{DatabaseTasks, DbConfig, Migrations, SchemaFile, SchemaFormat};
# fn main() -> loco_orm::Result<()> {
// A directory of `<version>_<name>.rs` files, read relative to a base directory.
let base = std::env::temp_dir().join(format!("guide_from_dir_{}", std::process::id()));
std::fs::create_dir_all(base.join("db/migrate")).unwrap();
std::fs::write(base.join("db/migrate/20240101000001_create_posts.rs"), "").unwrap();
std::fs::write(base.join("db/migrate/20240101000002_add_slug.rs"), "").unwrap();
let migrations = Migrations::from_dir_in(&base, "db/migrate")?;
assert_eq!(migrations.list().len(), 2);
std::fs::remove_dir_all(&base).unwrap();

// `VERSION=042` is the number 42; an unset or empty one is `None`.
assert_eq!(DatabaseTasks::target_version(Some("042")), Some(42));
assert_eq!(DatabaseTasks::target_version(Some("")), None);
assert_eq!(DatabaseTasks::target_version(None), None);

// A config says where its schema is dumped.
let tasks = DatabaseTasks::new("db");
let config = DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Named("main.rs".into()));
let path = tasks.schema_dump_path(&config, SchemaFormat::Source, None);
assert_eq!(path, Some(std::path::PathBuf::from("db/main.rs")));
let off = DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Disabled);
assert_eq!(tasks.schema_dump_path(&off, SchemaFormat::Source, None), None);
# Ok(())
# }
```

## 8. Notes per database

### 8.1 PostgreSQL

Everything runs in place. Enum types are real types; `add_enum_value` cannot be
reverted.

### 8.2 Referential integrity

Foreign keys are real constraints on both databases (SQLite connections turn them
on). `OnDelete::Restrict` makes deleting a parent with children fail with
`Error::ForeignKeyViolation`.

### 8.3 SQLite table rebuilds

SQLite cannot change a column, add or remove a constraint, or add some columns in
place. For those the runner rebuilds the table, as Rails' SQLite adapter does:
it creates the new table, copies the rows, drops the old one, renames the new one
and recreates its indexes, its triggers and the views and triggers that read it, with
foreign keys off, so the rows of other tables that refer to it stay; then it checks every
foreign key before committing (a violation is `Error::ForeignKeyViolation` and nothing
changes). Rows keep their `rowid`, and an `AUTOINCREMENT` table keeps its counter, so the id
of a deleted row is not given again. (Rails renumbers and forgets; Loco does not.)

The new definition comes from the migrations themselves, or from the database for a table
that `execute()` made or changed. What the database has on the table and no migration names (a
column, index, foreign key or check made by hand) is kept, with its data. Reverting a migration records only its `down`: the table
it rebuilds is described by the earlier migrations and the inverse of each `down`
operation, so `up` is never called on the way down unless a hand-written `down`
contains an operation with no inverse.

SQL can say two things of a SQLite table that a rebuild cannot write again: an `ON CONFLICT`
clause of a constraint, and a primary key with `INTEGER .. DESC` or a `COLLATE` of its own. The
rebuild of such a table is `Error::Unsupported` and changes nothing; make the new table with
`execute()`.

SQLite has no unique constraint to add to an existing table: `add_unique_constraint` is
`Error::Unsupported` there. Use a unique index, `add_index(..).unique()`, on both databases.

## 9. Not covered

Seeds belong to the Loco app, not the ORM.

## Schemas, extensions, foreign tables, structure loads

`Schema::rename_schema(from, to)` is `ALTER SCHEMA .. RENAME TO ..` on PostgreSQL; its inverse
swaps the names, and tables in the schema move with it. The `SchemaReader` answers
`extension_enabled(name)`, `foreign_tables()` and `foreign_table_exists(name)` (PostgreSQL;
`false` or empty elsewhere). `structure::load_with(url, path, &StructureLoad)` is `structure::load`
with `psql` flags and environment; `StructureLoad` carries those options.

```rust
# use loco_orm::structure::{self, StructureDump, StructureLoad};
# use loco_orm::migrate::reflect::Reflect;
# use loco_orm::{raw, Db};
# #[tokio::main]
# async fn main() -> loco_orm::Result<()> {
# let dir = std::env::temp_dir().join(format!("guide_structure_{}", std::process::id()));
# std::fs::create_dir_all(&dir).unwrap();
# let (from, to) = (dir.join("from.sqlite3"), dir.join("to.sqlite3"));
# let (from_url, to_url) = (format!("sqlite://{}?mode=rwc", from.display()), format!("sqlite://{}?mode=rwc", to.display()));
# let source = Db::connect(&from_url).await?;
# raw::execute("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)").run().on(&source).await?;
# source.close().await;
let file = dir.join("structure.sql");
structure::dump(&from_url, &file, &StructureDump::default()).await?;
// `psql` flags and environment only matter on PostgreSQL; SQLite ignores them.
let options = StructureLoad { extra_flags: vec!["--quiet".into()], ..StructureLoad::default() };
structure::load_with(&to_url, &file, &options).await?;
# let copy = Db::connect(&to_url).await?;
# assert!(copy.schema().table_exists("notes").await?);
# copy.close().await;
# std::fs::remove_dir_all(&dir).unwrap();
# Ok(())
# }
```

## Column types, temporary and unlogged tables, composite types

`ColType` is the logical column type the DSL records (what `create_type` takes for each field).
`t.timestamp_naive(name)` (and `ColumnBuilder::timestamp_naive`) is `timestamp` without time zone
whatever `set_datetime_type(DatetimeType::Timestamptz)` says; `datetime_type()` reads that setting
back, and `DatetimeType::Named("..")` names a custom type. `t.bit_varying_unsized(name)` is `bit varying`
with no length.

`t.temporary()` makes `CREATE TEMPORARY TABLE`; `t.unlogged()` makes `CREATE UNLOGGED TABLE` on
PostgreSQL. `set_create_unlogged_tables(true)` makes every non-temporary `create_table` unlogged, and
`create_unlogged_tables()` reads it back. A schema dump leaves `UNLOGGED` out, as Rails does, and names
the table in `SchemaDump::not_dumped`.

```rust
# use loco_orm::migrate::{
#     create_unlogged_tables, datetime_type, set_create_unlogged_tables, set_datetime_type,
#     DatetimeType,
# };
// Process-wide switches, as Rails' class attributes are.
set_datetime_type(DatetimeType::Timestamptz);
assert_eq!(datetime_type(), DatetimeType::Timestamptz);
set_datetime_type(DatetimeType::Timestamp);

set_create_unlogged_tables(true);
assert!(create_unlogged_tables());
set_create_unlogged_tables(false);
```

`schema.create_type("address", [("street", ColType::Text)])` creates a PostgreSQL composite type
(use it with `t.composite(col, "address")`); `schema.drop_type(name, fields)` is its inverse.
Type names are quoted everywhere, so `order` and `MyType` work; write a name as the database holds
it, because `MyType` and `mytype` are two types.

`schema.create_domain("custom_money", ColType::Decimal(Some((8, 2))))` creates a PostgreSQL domain
(`Error::Unsupported` on SQLite); `schema.drop_domain(name, base)` is its inverse. Use the domain as a
column with `t.composite(col, "custom_money")` (it names any PostgreSQL type); the model field takes the
base type's Rust type (`Option<Decimal>`), so a domain column reads and writes like its base type.

`schema.create_range_type(name, subtype, subtype_diff, collation)` creates a PostgreSQL range over a subtype of
your own, `CREATE TYPE name AS RANGE (subtype = ..)` (`Error::Unsupported` on SQLite). `subtype_diff` names the
difference function a GiST index uses, and `collation` the one a text subtype compares under; pass `None` for
either to leave it out. `schema.drop_range_type(..)` is its inverse and takes the same four arguments, so a
`change` body that creates the type can be reverted. Use the type as a column with `t.composite(col, name)`,
and a `PgRange<CustomRange<R>>` field on the model (`querying.md`, custom ranges).

```rust
# use loco_orm::migrate::prelude::*;
# use loco_orm::migrate::ColType;
struct AddFloatRange;
impl Change for AddFloatRange {
    fn change(&self, s: &mut Schema) {
        s.create_range_type("floatrange", ColType::Double, Some("float8mi"), None);
        s.create_table("readings", |t| {
            t.id();
            t.composite("span", "floatrange").null();
        });
    }
}

// To drop it by hand, give the same arguments as the create.
fn down(s: &mut Schema) {
    s.drop_table("readings");
    s.drop_range_type("floatrange", ColType::Double, Some("float8mi"), None);
}
```

## 531. `serial`, `ltree`, and a schema in an index name

```rust
# use loco_orm::migrate::prelude::*;
# fn up(s: &mut Schema) {
s.create_table("things", |t| {
    t.id();
    t.serial("seq");          // seq serial NOT NULL        (Rails t.serial)
    t.bigserial("big_seq");   // big_seq bigserial NOT NULL (Rails t.bigserial)
    t.ltree("path").null();   // path ltree                 (needs the `ltree` extension)
});
s.remove_index("s.things", "name").name("s.things_idx"); // DROP INDEX "s"."things_idx"
# }
```

`serial` / `bigserial` / `smallserial` and `ltree` are PostgreSQL only. On SQLite `ltree` is
`Error::Unsupported`, and so is a serial column, which nothing would fill, unless it is the primary key: that is an `integer` key, which SQLite fills. `dump_schema` writes a serial column as `t.serial(..)` when its default draws from the sequence
Postgres would have named (`<table>_<column>_seq`, Rails' `serial?`), and keeps a default that draws from any
other sequence as `default_sql("nextval(..)")`, so a dump loads back into the same column. `remove_index`
accepts a schema-qualified index name on PostgreSQL (Rails `remove_index "things", name: "s.things_Index"`): the
schema moves onto an unqualified table, and one that differs from the table's own is an error (Rails'
`ArgumentError`).

`db.schema().table(..)` reports a PostgreSQL domain column under the domain's name (`sql_type = "custom_money"`) with
its base type's kind, precision and scale (`Numeric`, 15, 2), which is Rails' `column.type == :decimal`.

## 538. Constraint names are Rails'

A foreign key is named `fk_rails_<10 hex digits of SHA-256("<table>_<column>_fk")>` and keeps that name through `rename_table` and
`rename_column`, as in Rails. The schema dump writes `.name(..)` for a key whose name is not the one its table and columns
give today, so a database built from the dump has the names a migrated one has. (Rails leaves out every `fk_rails_` name, and
the two differ after a rename.) `add_check_constraint(table, name, sql)` keeps the name it is given (no `ck_<table>_` prefix). `create_join_table`
names its columns with Rails' `singularize` (`people` is `person_id`).

## 541. `references` types and `change_column` nullability

`add_reference`, `t.references` and `t.morph` make a `bigint` column on PostgreSQL and an `integer` one on SQLite (Rails' own
`references` types; the key type is not inferred from the target). `change_column` changes the type and, like Rails'
PostgreSQL adapter, leaves nullability and the default alone unless the builder says them: `null()`, `not_null()`, `default(..)`.
On SQLite Rails rebuilds the column from the given options only (a bare call drops NOT NULL and the default); Loco follows Rails there too.

## 552. Booleans in DDL, and comments on SQLite

A boolean default in a migration (`default(true)`, `change_column_default`, and the value `change_column_null(..).backfill(..)` writes) is
`DEFAULT TRUE` / `DEFAULT FALSE` on SQLite, as Rails writes it; a query's bound boolean is still `1` / `0`. SQLite has no
comments: a `create_table` comment, a column `comment(..)` and an index `comment(..)` are ignored there, while
`change_column_comment` and `change_table_comment` raise (Rails: "SQLite3Adapter does not support changing column comments"). On
PostgreSQL all of them are `COMMENT ON`.

## Compatibility levels

A migration written for an older Rails keeps that version's defaults: implement `Change::compat()` and return the level.
Each level also applies the older levels' overrides (`ActiveRecord::Migration::Compatibility`).

```rust
# use loco_orm::migrate::{prelude::*, Compat};
# struct AddEvents;
impl Change for AddEvents {
    fn compat(&self) -> Compat {
        Compat::find("5.2").unwrap() // Compat::V5_2
    }
    fn up(&self, s: &mut Schema) {
        // 5.2: `timestamps` has no precision; 5.0 and older: `id` and `references` are integer
        s.create_table("events", |t| {
            t.string("name");
            t.timestamps();
        });
    }
}
```

`Schema::compat(Compat::V6_1)` sets the level inside a migration. 4.2: `timestamps` null, `references` and `morph` without index. 6.0
and older: a polymorphic reference's index is `index_<table>_on_<name>_type_and_<name>_id`. 6.1 and
older: no default datetime precision. 7.0 and older: a long table name is not checked, `add_index` and `t.index` keep the
`index_<table>_on_<cols>` name (one over the limit is an error, not shortened), and `deferrable()` is `INITIALLY IMMEDIATE`.
8.0 and older: `t.remove_foreign_key(to_table)` without a column removes the key to that table whatever its column; with several it is an error (Rails removes the first it finds): name the column.
7.0 and older: `disable_extension` cascades. 5.2 and older: a reverted change of comment runs again as it is.

## Adapter tasks

`DatabaseTasks::register_task` adds the task for an adapter, as Rails' `register_task` does. A later registration wins over
the built-in SQLite and PostgreSQL tasks, so a test can record the calls.

```rust
# use std::sync::{Arc, Mutex};
# use loco_orm::{Error, Result, migrate::{AdapterTask, DatabaseTasks, DbConfig, TaskFuture}};
#[derive(Debug, Default)]
struct Recorder(Mutex<Vec<String>>);

impl AdapterTask for Recorder {
    fn create<'a>(&'a self, config: &'a DbConfig) -> TaskFuture<'a, ()> {
        Box::pin(async move {
            self.0.lock().unwrap().push(format!("create {}", config.database()));
            Ok(())
        })
    }
}

# #[tokio::main]
# async fn main() -> Result<()> {
let calls = Arc::new(Recorder::default());
let tasks = DatabaseTasks::new("db").register_task("custom", calls.clone());
let config = DbConfig::primary("custom://localhost/app");
tasks.create_with(&config).await?;
assert_eq!(*calls.0.lock().unwrap(), ["create app"]);

// A task the adapter does not have is an error, as Rails' `DatabaseNotSupported`.
let dumped = tasks.structure_dump(&config, "structure.sql", None).await;
assert!(matches!(dumped, Err(Error::Configuration(_))));
# Ok(()) }
```

`create_all_with` and `drop_all_with` are `create_all` and `drop_all` with the registered tasks.
`charset_current(&configs, "production", None)` and `collation_current(..)` ask one database of an environment (its first, or
the one named). The built-in tasks have all of them: `structure_dump` and `structure_load` are `structure::dump` and
`structure::load_with` on the configuration's URL.

`migrate` clears the schema cache when it is done.

## The migration lock

A run holds PostgreSQL advisory lock `advisory_lock_id(current_database)`, the id Rails takes, so migrators of one database
wait for each other. A block can hold it too, and a lock that is gone by the time it is released is an error.

```rust
# use loco_orm::{Result, migrate::Migrator};
# async fn run(migrator: &Migrator<'_>) -> Result<()> {
let id = migrator.advisory_lock_id().await?;
migrator
    .with_advisory_lock(async |lock| {
        // work done while no other migrator runs
        lock.release().await.map(drop) // Err(Error::ConcurrentMigration) when the block returns
    })
    .await?;
# Ok(()) }
```

`Schema::datetime_type(DatetimeType::Timestamptz)` and `DumpOptions::new().datetime_type(..)` set what `datetime` means for one
migration or one dump, as Rails' `with_postgresql_datetime_type`; `DumpOptions::force_cascade()` writes `create_table_force_cascade`.

## 598. Reference: the remaining public names

Public names the topics of this page use that no earlier section names. Each is part of the Rails-shaped surface; the rustdoc has the signature.

**Migration schema surface**

| Name | What it is |
|---|---|
| `AdapterTask` | What one adapter does for the database tasks (`create`, `drop_db`, `purge`, ..); see "Adapter tasks". |
| `AdvisoryLock` | The lock `Migrator::with_advisory_lock` hands to its block: `id()` and `release()`. |
| `CachedIndex` | One index of a `SchemaCache`. |
| `DbView` | A view read back: the name and the `SELECT` it is defined by. |
| `DumpSchemas` | Which PostgreSQL schemas a dump covers (Rails `ActiveRecord.dump_schemas`). |
| `EnvConfigs` | The databases of each environment (Rails `configurations`). |
| `PgType` | One entry of the PostgreSQL type map, read from `pg_type` / `pg_range`. |
| `SchemaCache` | Rails `ConnectionAdapters::SchemaCache`: what was read of the tables, kept, dumped and loaded. |
| `TaskFuture` | The boxed future an `AdapterTask` method returns. |
| `adapter_collation` | `DatabaseTasks::collation`, but `Error::Unsupported` on SQLite. |
| `charset_with` | Rails `DatabaseTasks.charset(config)`, through the adapter's task. |
| `check_coded_columns` | Rails `serialize :attr` over a column the database already types as JSON or an array raises `ColumnNotSerializableError` when the class is used. |
| `check_schema_file` | Rails `check_schema_file(file)`: `Error::Configuration` when the schema file is not there. |
| `clear_data_source_cache` | Rails `clear_data_source_cache!(name)`: forget what is known of one table. |
| `client_min_messages` | Rails `client_min_messages` (PostgreSQL): the connection's `SHOW client_min_messages`. |
| `collation_with` | Rails `DatabaseTasks.collation(config)`, through the adapter's task. |
| `compat_level` | The compatibility level a `Schema` is written for. |
| `create_current` | Rails `create_current(environment)`: create the databases of the current environments. |
| `current_schema` | Rails `current_schema` (PostgreSQL): the first schema of the search path that exists. |
| `database_tasks` | Rails `database_tasks:`; `false` leaves a `DbConfig` out of the `db:*` tasks. |
| `database_version` | Rails `connection.database_version`: the server's version as one number. |
| `default_sequence_name` | Rails `default_sequence_name(table, pk)` (PostgreSQL): the serial sequence of the column, as `schema.sequence`; `table_pk_seq` when the table is not there. |
| `delete_version` | Forget a version (Rails `SchemaMigration#delete_version`): whether a row went. |
| `delimiter` | `pg_type.typdelim`: the separator between an array's elements (`,`, `;` for `box`). |
| `drop_current` | Rails `drop_current(environment)`; it asks nothing first, `drop_current_checked` does. |
| `drop_db` | `AdapterTask`'s `drop` (`drop` is `Drop`'s method). |
| `drop_with` | Rails `DatabaseTasks.drop(config)`, through the adapter's task. |
| `fetch_cast_type` | Rails `column.fetch_cast_type(connection)`: the type symbol of a cached column. |
| `for_env` | The databases of an environment that take part in `db:*` tasks. |
| `ignored_table` | Rails `schema_cache_ignored_table?`. |
| `no_default` | Rails `default: nil`: no default, whatever the compatibility level would add. |
| `normalize_migration_number` | A migration number with at least three digits: `"2"` is `"002"`. |
| `order_all` | The same order text for every column of an index (Rails `order: "NULLS FIRST"`; PostgreSQL). |
| `pg_type` | Rails `connection.send(:type_map).lookup(oid)` (PostgreSQL): the type, with the subtype of an array or range read from the catalog. |
| `purge_all` | Rails `purge_all`: purge every local database it is given. |
| `purge_current` | Rails `purge_current(environment)`; it asks nothing first, `purge_current_checked` does. |
| `purge_with` | Rails `DatabaseTasks.purge(config)`, through the adapter's task. |
| `rails_sql_type` | Rails `column.sql_type`: the declared type without the array suffix (`character varying(255)` for a `varchar(255)[]`; `array` says it is one). |
| `rails_type` | Rails' `column.type`: the symbol the adapter's type map gives the declared type (`string`, `interval`, `oid`, `binary`, ..); a type the map does not know is its own name. |
| `range_schema_literal` | The Rust expression of a range, as the schema dump writes a range default. |
| `schema_exists` | Rails `schema_exists?(name)` (PostgreSQL; `false` elsewhere). |
| `sequence_name` | Rails `Model.sequence_name`: the serial sequence of the model's key on PostgreSQL; `None` on SQLite, and for a model with a composite key. |
| `serial_sequence` | Rails `serial_sequence(table, column)` (PostgreSQL): `pg_get_serial_sequence`, as `schema.sequence`; `None` when the column owns no sequence. |
| `serialize_integer_array` | Rails `type.serialize(array)` for an array of integers: `{1,2}`; a value past the element type's limit is `Error::ValueOutOfRange`. |
| `serialize_integer_range` | Rails `type.serialize(lo..hi)` for an integer range: `[lo,hi]` (`[lo,hi)` when `exclude_end`). |
| `sqlite_cast_decimal` | Rails `connection.type_map.lookup(sql_type).cast(value)` for a SQLite `decimal(p, s)` / `numeric(p)` / `number(p, s)` column: the float read as a decimal at the declared scale. |
| `sqlite_lookup_limit` | Rails `connection.type_map.lookup(sql_type).send(:_limit)` for SQLite: `bigint` is an 8-byte integer; every other integer type reports no limit of its own. |
| `sqlite_lookup_type` | Rails `connection.type_map.lookup(sql_type).type` for SQLite: `"varchar(255)"` is `"string"`, `"NUMBER(2,8)"` is `"decimal"`. |
| `structure_load` | Rails `structure_load(filename, extra_flags)`, through the adapter's task; the built-in ones run `structure::load_with`. |
| `truncate_current` | Rails `truncate_all(environment)`: empty the tables of the current environment's databases. |
| `type_to_sql` | Rails `connection.type_to_sql(type)`: the column type as `dialect` spells it, with the default precision. |
| `version_check` | Replace the check `DatabaseTasks::migrate` makes of `VERSION`. |
| `version_exists` | Whether a version is recorded (Rails `exists?(version:)`). |
| `with_database_tasks` | Set `database_tasks` of a `DbConfig`. |
| `with_seeds` | Set Rails `seeds:` of a `DbConfig`. |

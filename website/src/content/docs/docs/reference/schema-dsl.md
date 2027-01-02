---
title: Schema DSL
description: "The loco-orm migration DSL: the Change trait, Schema operations, column types and modifiers, references, enums, reversibility, and the i64 auto-PK default."
sidebar:
  order: 9
---

Migrations are written against loco-orm's schema DSL, `loco_rs::orm::migrate`. A migration file imports `loco_rs::orm::migrate::prelude::*`, which brings `Change`, `Schema`, `Migrations`, `Migrator`, `MigrationState`, `Direction`, `DefaultValue`, `OnDelete`, `Collation`, `Columns`, `Compat` and `Dialect`. It is the Rails migration DSL with Rust closures in place of blocks. loco-orm's own guide (`loco-orm/docs/guide/migrations.md`) is the exhaustive reference; this page covers what a Loco app uses day to day.

The module needs a database feature (`sqlite` or `postgres`). Only PostgreSQL and SQLite are supported; where SQLite cannot alter a table in place, the runner rebuilds it. The new table has the same columns, constraints and indexes, but the names of constraints and the comments in a `CREATE TABLE` you wrote with `execute()` are not kept, so `remove_constraint` does not find such a constraint by its name afterwards. A table with an `ON CONFLICT` clause, an `INTEGER PRIMARY KEY DESC` or a primary key with its own `COLLATE` cannot be written again this way: the migration stops and changes nothing. SQL you wrote with `execute()` is written anew from what it means, so its spacing or the quotes around a name can differ. In a table made with `execute()`, a `UNIQUE (a, b)` without a name becomes a unique index on the same columns, and an `INTEGER PRIMARY KEY` says `NOT NULL` (SQLite still fills it when it is left out); reverting the migration does not change these back. When a table or a column is renamed, SQLite itself writes the new name with quotes in the views, indexes and checks that use it, and keeps them when it is renamed back.

## Where migrations live

A migration is one file in `src/migrations/`, named `m<YYYYMMDD>_<HHMMSS>_<name>.rs`; the number is the version. `src/migrations/mod.rs` lists them with one macro:

```rust no-syntax-check="the macro declares file modules"
//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20220101_000001_create_users,
    m20261202_101500_create_posts,
    // inject-above (do not remove this comment)
);
```

`migrations!` declares `pub mod` for each file and a `pub fn all() -> Migrations`. Two files with the same version are a compile error. The app hands the list to Loco through the `Hooks::migrations` hook in `src/app.rs`:

```rust
fn migrations() -> loco_rs::orm::migrate::Migrations {
    crate::migrations::all()
}
```

There is no separate `migration/` crate and no `Migrator` type to maintain. `cargo loco generate model|migration|scaffold` writes the file and adds the line to the list. Apply it with `cargo loco db migrate` (see the [CLI reference](/docs/reference/cli)).

## A migration

A migration is a struct that implements `Change`. Its `change` method describes the schema change through a `Schema`; nothing runs while it is described. The runner applies the recorded operations and stores applied versions in `schema_migrations`.

```rust
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title");
            t.text("content").null();
            t.references("user_id", "users").foreign_key(true);
            t.timestamps();
        });
    }
}
```

Columns are `NOT NULL` unless `.null()` is written — the opposite of Rails, matching `T` versus `Option<T>` in the `#[model]` struct. Table and column names are strings on purpose: a migration is a frozen record of a past schema and must keep compiling after the model has moved on. Names are used as written; the DSL does not pluralize them (the generators do that when they write the file).

## The i64 auto primary key

`t.id()` adds an auto-incrementing 64-bit primary key (`bigserial` on PostgreSQL, `integer .. AUTOINCREMENT` on SQLite), so the model's key is `Id<Self>` over an `i64`. Every foreign key `t.references(..)` adds is also `bigint` (`integer` on SQLite, where both hold 64 bits), so it matches. `t.uuid_id()` is the alternative: a `uuid` primary key without a default (the model supplies the key with `#[column(generate = Uuid::new_v4)]`, or PostgreSQL does with `.default_sql("gen_random_uuid()")`; pair it with `.uuid()` on references that point at it). A table keyed by other columns names them with `t.primary_key(["book_id", "tag_id"])`.

## Column types

`s.create_table(name, |t| …)` gives a `TableBuilder`. Each column method takes the column name and returns a `ColumnBuilder`:

| Method | PostgreSQL | SQLite |
|---|---|---|
| `boolean` | `boolean` | `boolean` |
| `small_integer`, `integer`, `bigint` | `smallint`, `integer`, `bigint` | same |
| `real` | `real` | `real` |
| `float`, `double` | `double precision`; as an array element `float` is `real` (`Vec<f32>`) | `float`, `double` |
| `decimal(name, precision, scale)` | `numeric(p, s)` | `decimal(p, s)` |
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
| `array(name, element)` | `element[]` | unsupported |

SQLite does not enforce a column's length or integer range, and Loco adds no `CHECK` for it, as in Rails. `#[validate(length(maximum = n))]` checks a length on both databases. A Rust integer field cannot hold a value outside its own type.

Shorthands: `t.timestamps()` (`created_at` and `updated_at`, `NOT NULL`), `t.soft_delete()` (a nullable `deleted_at`) and `t.lock_version()` (an `integer` defaulting to 0).

### Column modifiers

On a `ColumnBuilder`: `null`, `default(value)`, `default_sql("now()")`, `limit(n)`, `precision(n)` (of a time, timestamp or datetime), `unique`, `index`, `primary_key`, `collation(..)`, `check("price >= 0")`, `comment(..)` (PostgreSQL) and `generated("price * quantity")` for a stored generated column. A default is a `DefaultValue`: any value or string converts into one, and `DefaultValue::sql("now()")` is an expression.

```rust
s.create_table("products", |t| {
    t.id();
    t.string("sku").limit(32).unique();
    t.decimal("price", 10, 2);
    t.integer("stock").default(0);
    t.boolean("active").default(true);
    t.timestamps();
});
```

## Table-level operations

All are methods on `s: &mut Schema`, called from `change` (or `up`/`down`).

| Method | Does |
|---|---|
| `create_table(name, \|t\| ..)` | creates a table |
| `create_join_table(a, b, \|t\| ..)` | creates `a_b` (names sorted) with two `NOT NULL` key columns, of the type of a reference; no key, no foreign keys, only the indexes the closure adds |
| `change_table(name, \|t\| ..)` | the same `TableBuilder`, plus `t.remove`, `t.rename`, `t.remove_index`, `t.change`, `t.change_default`, `t.change_null`, … |
| `add_column(table, name, \|c\| ..)` | adds a column: `s.add_column("books", "pages", \|c\| { c.integer().default(0); })` |
| `remove_column_with(table, name, \|c\| ..)` | removes a column; the definition makes it reversible |
| `remove_column(table, name)` | removes a column; irreversible |
| `remove_columns_with(table, ["a", "b"], \|c\| ..)` | removes several columns of one definition, reversibly |
| `remove_columns(table, ["a", "b"])` | removes several columns; irreversible |
| `rename_column(table, from, to)` | renames a column, keeping its type and data |
| `change_column(table, name, \|c\| ..)` | changes type and options; reversible only with `.from(\|c\| ..)`. On SQLite, as in Rails, the column keeps only what you write: repeat `c.not_null()` and `c.default(..)`. A unique constraint or a check stays, except the list of `c.enum_text(..)` and `c.enum_int(..)`: the new list replaces the old one, also after a rename, and one you wrote in SQL on the column without a name (`CHECK (status IN (..))`). A list stays when the new type has none and `.from(..)` does not name the old one |
| `change_column_null(table, name, nullable)` | `.backfill(v)` replaces `NULL`s first |
| `change_column_default(table, name, from, to)` | always reversible; `change_column_default_to(table, name, v)` is not |
| `add_reference(table, column, ref_table)` / `remove_reference(..)` | a foreign key column on an existing table |
| `add_index(table, columns)` / `remove_index(..)` | returns an `IndexBuilder` (`.unique()`, `.name(..)`, `.where_(..)`, …); `.concurrently()` builds or drops it on PostgreSQL without blocking writes, and takes the migration out of its transaction |
| `add_foreign_key(table, ref_table)` (`.column(..)`, `.primary_key(..)`) | an explicit constraint |
| `add_timestamps(table)` / `remove_timestamps(table)` | `created_at` and `updated_at` |
| `rename_table(from, to)` | renames, along with conventionally named indexes |
| `drop_table_with(name, \|t\| ..)` | drops; the definition makes it reversible |
| `drop_table(name)` | drops; irreversible |
| `execute(sql)` / `execute_with_down(up, down)` | raw SQL |
| `say(message)` / `say_subitem(message)` | writes `-- message` or `   -> message` when the migration gets there |
| `say_with_time(message, \|s\| ..)` | writes the message, runs the block, writes how long it took |
| `suppress_messages(\|s\| ..)` | runs the block without its messages |
| `on(Dialect::Postgres, \|s\| ..)` | operations for one database only |

## References

`t.references("author_id", "authors")` adds the key column (`bigint`, or `uuid` with `.uuid()`) and an index, as Rails' `t.references` does, and returns a `ReferenceBuilder`: `.null()`, `.foreign_key(true)` to add the constraint to `authors(id)`, `.on_delete(OnDelete::Cascade)`, `.on_update(..)`, `.name(..)` for the constraint, `.primary_key("code")` to reference another column than `id`, `.index_with(|i| { i.name("by_author").unique(); })` for the options of the index, and `.index(false)` to skip it. `OnDelete` is `Restrict`, `Cascade`, `SetNull`, `NoAction` or `SetDefault`.

As in Rails, `references` adds no foreign key constraint unless given `.foreign_key(true)`. The generators always write `.foreign_key(true)`, plus `.null()` for an optional (`references?`) reference:

```rust
t.references("user_id", "users").foreign_key(true);
t.references("editor_id", "users").foreign_key(true).null().on_delete(OnDelete::SetNull);
s.add_reference("movies", "user_id", "users").foreign_key(true);
```

Constraint and index names follow Rails (`index_<table>_on_<a>_and_<b>`, `fk_rails_<hash>`), so `remove_reference(..).foreign_key(true)` finds the key `add_reference` or `t.references` made, whichever created it. The column takes every index on it along, whatever its name.

## Enums

There are three kinds of enum column:

- `t.enum_text("status", ["draft", "published"])` — a string column with a `CHECK`. This is what the generators write for `status:enum:draft,published`, paired with a `#[db_enum]` type in the model.
- `t.enum_int("level", [..])` — a `smallint` with a `CHECK`.
- `t.enum_native("mood", "mood")` — a native PostgreSQL enum created with `s.create_enum("mood", ["happy", "sad"])` (on SQLite it records the values and becomes `varchar` + `CHECK`). `s.add_enum_value(name, value)` extends it, and `s.add_enum_value_with(name, value, |v| { v.before("sad"); })` says where (`before`, `after`, `if_not_exists`); `s.drop_enum(name, values)` drops it.

## Reversibility

The runner reverts `change` by running the inverse of each operation in reverse order: `create_table` ↔ `drop_table_with`, `add_column` ↔ `remove_column_with`, `add_index` ↔ `remove_index`, `rename_*` swapped, and so on. Operations without enough information to invert — `drop_table`, `remove_column`, `remove_columns`, `change_column` without `.from`, `add_enum_value`, `execute` — make the revert fail with `Error::Irreversible` before any statement runs.

When the inverse is not mechanical, implement `up` and `down` instead of `change`:

```rust
use loco_rs::orm::migrate::prelude::*;

pub struct Backfill;

impl Change for Backfill {
    fn up(&self, s: &mut Schema) {
        s.execute("UPDATE books SET views = 0 WHERE views IS NULL");
    }
    fn down(&self, _s: &mut Schema) {}
}
```

Inside `change`, `s.reversible(|dir| { dir.up(..); dir.down(..); })` and `s.up_only(..)` choose what runs per direction.

Each migration runs in its own transaction together with its `schema_migrations` row, so a failing migration leaves no trace. `fn transactional(&self) -> bool { false }` opts out (needed for `CREATE INDEX CONCURRENTLY` on PostgreSQL).

## Timestamps and `--without-tz`

The generators add `t.timestamps()` to every table they create. The `--without-tz` flag leaves it out:

```sh
cargo loco g migration CreatePosts title:string --without-tz
cargo loco g migration CreateJoinTableUsersAndGroups count:int --without-tz
cargo loco g scaffold post title:string! user:references --without-tz
```

## Related: generator field-type mapping

The `cargo loco g model|migration|scaffold` field shorthand (e.g. `title:string!`, `count:int^`, `user:references`) maps onto the column methods above via `loco-gen/src/column.rs` (`parse_column` and `Column::orm_call`). The `int`, `big_int`, `unsigned` and `big_unsigned` shorthands all produce `bigint` columns (`i64` in the model), consistent with the 64-bit `t.id()` default; `references` produces `t.references(..)` and an `Id<Target>` field. See the [generators reference](/docs/reference/generators) for the full table.

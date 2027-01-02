---
title: Upgrades
description: ""
sidebar:
  order: 4
---

## What to do when a new Loco version is out?

- Create a clean branch in your code repo.
- Update the Loco version in your main `Cargo.toml`
- Consult with the [CHANGELOG](https://github.com/loco-rs/loco/blob/master/CHANGELOG.md) to find breaking changes and refactorings you should do (if any).
- Run `cargo loco app update` to bring the files Loco wrote for you up to date, as Rails' `app:update`. It asks `(y)es (n)o (d)iff (m)erge` for each file that differs, and shows the difference before it asks to replace a file you have; answering `a` takes the rest of the new files and still asks about those. `--pretend` only reports. `--yes` takes every change, prints what it replaced, and refuses while one of those files has changes git does not have, so commit first. A file with unresolved conflict markers stops the command. `--all` covers every file of the template, and `--fix` applies code changes (the `src/workers/` to `src/jobs/` rename; the code in it you [turn into jobs](#background-work-is-a-job)).
- Run `cargo loco doctor` inside your project to verify that your app and environment is compatible with the new version

As always, if anything turns wrong, [open an issue](https://github.com/loco-rs/loco/issues) and ask for help.

## Major Loco dependencies

Loco is built on top of great libraries. It's wise to be mindful of their versions in new releases of Loco, and their individual changelogs.

These are the major ones:

- loco-orm, Loco's own ORM, which lives in the Loco repository (`loco-orm/`) and ships with each Loco release. Before it, Loco used [SeaORM](https://www.sea-ql.org/SeaORM); see [Migrating from SeaORM to loco-orm](#migrating-from-seaorm-to-loco-orm).
- [SQLx](https://github.com/launchbadge/sqlx), [CHANGELOG](https://github.com/launchbadge/sqlx/blob/main/CHANGELOG.md)
- [Axum](https://github.com/tokio-rs/axum), [CHANGELOG](https://github.com/tokio-rs/axum/blob/main/axum/CHANGELOG.md)

## Upgrade from 1.x to 2.0

2.0 replaces SeaORM with [loco-orm](#migrating-from-seaorm-to-loco-orm), draws
every route in `src/routes.rs`, and drops some old names. The database keeps
its tables and rows: one command tells 2.0 which migrations it already has.

Do the steps in order on a branch. The app does not compile again until step
12, so make each change everywhere before you go on. When an error is unclear,
look it up in [Errors you meet on the way](#errors-you-meet-on-the-way).

Before you start:

- Use Rust 1.95 or newer (`rustup update`), also in your Dockerfile and CI. Both stages of the Dockerfile need the same Debian: `rust:1.95.0-slim` is Debian 13 now, and what it builds doesn't start on `debian:bookworm-slim`. Write `FROM rust:1.95.0-slim-trixie AS builder` and `FROM debian:trixie-slim`.
- Be on 1.4 with its tests passing, and with every migration applied in every
  environment (`cargo loco db status`).
- Check the crates you use against
  [Extensions that do not work with 2.0](#extensions-that-do-not-work-with-20).
- Back up the production database, and try steps 13 to 15 on a restored copy
  first.
- Save the route list, for step 6: `cargo loco routes > routes-1.x.txt`. The app
  has to compile for that, so do it now.
- `cargo loco generate` works again only when the app compiles, so write the
  files of steps 2 to 11 by hand.

### Step 1: `Cargo.toml`

```toml
# before
[workspace]
members = [".", "migration"]   # some starters have a bare [workspace]

[workspace.dependencies]
loco-rs = { version = "1.4", default-features = false }

[dependencies]
loco-rs = { workspace = true, features = ["auth", "cli", "with-db", "cache_inmem", "worker", "db-postgres", "compression", "generators", "mailer"] }
migration = { path = "migration" }
sea-orm = { version = "2.0", features = ["sqlx-postgres", "runtime-tokio-rustls", "macros"] }
chrono = { version = "0.4" }
validator = { version = "0.20" }
uuid = { version = "1.6", features = ["v4"] }

[dev-dependencies]
loco-rs = { workspace = true, features = ["testing-core"] }
serial_test = { version = "3.1.1" }

# after
[workspace]

[workspace.dependencies]
loco-rs = { version = "2.0", default-features = false }

[dependencies]
loco-rs = { workspace = true, features = ["postgres", "auth", "mailer", "cli"] }
chrono = { version = "0.4", features = ["serde"] }

[dev-dependencies]
loco-rs = { workspace = true, features = ["testing"] }
```

Keep `validator` and `uuid` if your own code names them; `Uuid` and `Validate`
are in `loco_rs::prelude`. Keep `async-trait` while an initializer or
`SessionUser` uses it. Remove a direct `sqlx` dependency or match its
version to Loco's.

Copy the `[profile.dev]` sections from the `Cargo.toml` of an app that 2.0's
`loco new` wrote, all of them: they set how far each dependency is optimised, and
they turn the debug checks off for every dependency but Loco's own crates.

Several features were renamed. The old names are deprecated: they work in 2.x and are
removed in 3.0:

| 1.x | 2.0 |
|---|---|
| `db-sqlite`, `db-postgres` | `sqlite`, `postgres` |
| `with-db` | remove it: naming a database is enough |
| `worker`, `cache_inmem`, `compression`, `macros` | remove them: always on |
| `generators` | `cli` |
| `auth_session`, `auth_session_encrypted` | `auth` |
| `auth_oauth` | `oauth` |
| `worker_redis`, `cache_redis`, `redis_tls` | `redis` |
| `storage_aws_s3`, `storage_azure`, `storage_gcp` | `storage-s3`, `storage-azure`, `storage-gcs` |
| `embedded_assets` | `embedded-assets` |
| `testing-core` | `testing` |

Three of them mean something else now:

- The default features include SQLite only. An app that relied on them for
  PostgreSQL must add `postgres`.
- `with-db` alone no longer gives you a database.
- `testing` no longer includes the HTML assertions of `loco_rs::testing::selector`
  (`assert_css_*`, `assert_attribute_exists`, `assert_attribute_eq`,
  `assert_count`, `assert_link`, `select`); add `testing-html` if you use them.

Optional: an app that renders HTML can read its translations without the default
`ignore` feature of `fluent-templates`, which starts a thread per core and reads the
git ignore files for each language, also in every test:

```toml
fluent-templates = { version = "0.15", default-features = false, features = ["macros", "tera", "walkdir"] }
```

It then also reads `.ftl` files that git ignores.

### Step 2: migrations

Port each file of `migration/src/` to `src/migrations/`, then delete the
`migration/` crate. **Keep every file name**: it is how the database's records
are matched in step 13. A file may contain the same steps written differently,
because an applied migration does not run again; new databases (tests, a new
laptop) are built from it, so it must describe the same tables.

```rust no-syntax-check="code for Loco 1.x"
// before: migration/src/m20261222_101823_posts.rs
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "posts",
            &[
                ("id", ColType::PkAuto),
                ("title", ColType::String),
                ("content", ColType::TextNull),
                ("published_at", ColType::TimestampWithTimeZoneNull),
                ("views", ColType::BigIntegerNull),
            ],
            &[("user", "")],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "posts").await
    }
}
```

```rust
// after: src/migrations/m20261222_101823_posts.rs
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title");
            t.text("content").null();
            t.timestamp("published_at").null();
            t.bigint("views").null();
            t.references("user_id", "users")
                .index(false)
                .foreign_key(true)
                .on_delete(OnDelete::Cascade)
                .on_update(OnDelete::Cascade);
            t.timestamp("created_at").default_sql("CURRENT_TIMESTAMP");
            t.timestamp("updated_at").default_sql("CURRENT_TIMESTAMP");
        });
    }
}
```

There is no `down` to write: `change` is reversed for you, all but `s.execute(..)`,
which needs the SQL that undoes it. `create_table` added `created_at` and `updated_at` by itself in 1.x; the two `t.timestamp`
lines are those columns. New tables use `t.timestamps()`, which has no default
and, on PostgreSQL, no time zone. A 1.x reference also deleted the children
with their parent (`ON DELETE CASCADE`; `SET NULL` for `"user?"`) and had no
index, which is what the options on `t.references` say. Leave any of these out
and your tests run against rules that production does not have.

| 1.x `ColType` | 2.0 |
|---|---|
| `PkAuto`, `PkUuid` | `t.id()`, `t.uuid_id()` |
| `String`, `StringLen(n)`, `Text` | `t.string(..)`, `t.string(..).limit(n)`, `t.text(..)` |
| `Char`, `CharLen(n)` | `t.char(.., 1)`, `t.char(.., n)` |
| `SmallInteger`, `Integer`, `BigInteger` | `t.small_integer(..)`, `t.integer(..)`, `t.bigint(..)` |
| `SmallUnsigned`, `Unsigned`, `BigUnsigned` | the same three: PostgreSQL and SQLite have no unsigned type |
| `Float`, `Double`, `DecimalLen(p, s)`, `Money` | `t.real(..)`, `t.double(..)`, `t.decimal(.., p, s)`, `t.money(..)` (PostgreSQL only; `t.decimal(.., 19, 4)` elsewhere) |
| `Decimal` | `t.decimal_unbounded(..)` |
| `Boolean`, `Uuid` | `t.boolean(..)`, `t.uuid(..)` |
| `Blob`, `Binary`, `BinaryLen(n)`, `VarBinary(n)` | `t.binary(..)` |
| `VarBitLen(n)` | `t.bit_varying(.., n)` (PostgreSQL) |
| `Interval(..)` | `t.interval(..)` (PostgreSQL); the field is a `loco_rs::orm::pg::PgInterval` |
| `Date`, `Time` | `t.date(..)`, `t.time(..)` |
| `TimestampWithTimeZone`, `DateTime` | `t.timestamp(..)`, `t.datetime(..)` |
| `Json`, `JsonBinary` | `t.json(..)`, `t.jsonb(..)` |
| `Array(..)`, `Enum(name, ..)` | `t.array(.., \|e\| { e.text(); })`, `t.enum_native(.., name)` after `s.create_enum(name, [..])` |
| `..Null` | `.null()`; without it a column is `NOT NULL` |
| `..Uniq` | `.unique()` |
| `..WithDefault(v)` | `.default(v)`, and `#[column(default)]` on the field in [step 4](#step-4-models) |
| reference `("user", "")` | `t.references("user_id", "users")` with the options above |
| reference `("user?", "")` | the same with `.null()`, `.on_delete(OnDelete::SetNull)` and no `on_update` |
| `add_column(m, "posts", "slug", ColType::StringNull)` | `s.add_column("posts", "slug", \|c\| { c.string().null(); })` |
| `remove_column(m, "posts", "slug")`, `rename_column`, `drop_table` | the same names on `s`, without `m` |
| `add_reference(m, "posts", "users", "")` | `s.add_reference("posts", "user_id", "users")` with the options above |
| `alter(table)` with `TableAlterStatement` | one call for each change (`s.add_column(..)`, `s.rename_column(..)`, ..), or `s.execute("ALTER TABLE ..")` |
| `enum_type_with_default(name, ..)` | `t.enum_native(.., name).default(v)` |
| `remove_reference(m, "posts", "users", "")` | `s.remove_foreign_key("posts", "users")`: like 1.x, it keeps the column |
| `create_join_table(m, "tags_posts", ..)` | `s.create_table(..)` with both references and `t.primary_key(["tag_id", "post_id"])` |
| `create_table_without_timestamps` | `s.create_table(..)` without the two timestamp columns |
| `add_enum_values`, `drop_enum_type` | `s.add_enum_value("status", "archived")`, `s.drop_enum("status", ["draft", "archived"])` |
| `m.create_index(..)` | `s.add_index("posts", ["slug"]).unique().name("..")`, with the name it had |
| `m.get_connection().execute_unprepared("..")` | `s.execute_with_down("..", "..")`, or `s.execute("..")`, which cannot be rolled back |

The column helpers of `sea_orm_migration::schema` and `loco_rs::schema` are named after the
types above: `string_null` is `String` with `..Null`. `big_integer` and `timestamptz` are
`BigInteger` and `TimestampWithTimeZone`, and `table_auto_tz` adds the two timestamps.

The 1.x functions made table names plural (`"post"` created `posts`); 2.0 takes the
name as you write it, so write `posts`.

Tables from before 1.0, with `integer` keys or timestamps without a time zone,
work with the same models; nothing has to be converted on PostgreSQL.

`s.execute("..")` runs SQL the DSL does not cover, and
`s.on(Dialect::Postgres, |s| ..)` limits steps to one database. See the
[Schema DSL](/docs/reference/schema-dsl).

List the files, in order, in `src/migrations/mod.rs`:

```rust no-syntax-check="declares the files of the migrations"
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20220101_000001_users,
    m20261222_101823_posts,
    // inject-above (do not remove this comment)
);
```

### Step 3: values stored by 1.x on SQLite

Skip this step on PostgreSQL, where 1.x and 2.0 store the same values.

SQLite has no date, time or UUID type, and 1.x wrote them in another form than
2.0 does:

| Column | 1.x | 2.0 |
|---|---|---|
| timestamp with time zone | `2024-03-05T09:07:08.500+03:00` | `2024-03-05 06:07:08.500000` (UTC, fraction only when there is one) |
| timestamp without time zone | `2024-03-05 06:07:08.500` | `2024-03-05 06:07:08.500000` |
| time | `06:07:08`, `06:07:08.500` | `2000-01-01 06:07:08`, `2000-01-01 06:07:08.500000` |
| UUID | 16 bytes | `67e55044-10b1-426f-9247-bb680e5fe0c8` |

Until they are converted, `WHERE created_at > ..` and `ORDER BY` give **wrong
results** on old rows without an error, and a row with a UUID cannot be read
(`cannot decode User.pid: invalid utf-8 sequence`). Some answers also change for the better: 1.x
compared the stored text, so it counted wrong rows when a row or a bound was not in UTC, and in
`date_range`. Dates, numbers, booleans,
JSON and text are the same in both.

**The app tells you which columns are left.** Once the migration records are
carried over (step 13), a message names every column with such values. The app does not
start with them, and `cargo loco task`, `scheduler` and `db seed` stop too, before they
change anything. `db migrate`, `db status` and `db migrations import` print it as a
warning, and so does `cargo loco doctor`:

```text
Warning: posts.published_at, users.pid hold values written by Loco 1.x. ..
```

It looks at the columns 1.x declared as a timestamp, time or UUID. A column that
you made with raw SQL, or declared as `TEXT`, is not checked: add it to the list
yourself.

Add this migration as the last one, with a version later than every other but not in
the future, which is refused: a new database runs it too, after the tables exist. List your own tables and columns in
`change`, and keep only the helpers you call. `users` below has the columns of the 1.4 starter. A column
listed under the wrong helper, or left out, is not converted, so run
`cargo loco db status` afterwards: it must print no warning. The migration
rewrites those values in place, keeps the instant they name to the microsecond,
leaves `NULL` and anything it does not recognise alone, and does nothing the
second time. It cannot be rolled back, so back the file up first.

```rust
// src/migrations/m20261223_000001_convert_sqlite_values.rs
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

/// `2024-03-05T09:07:08.5+03:00` and `2024-03-05 06:07:08.500` become
/// `2024-03-05 06:07:08.500000`: UTC, with a fraction only when it is not zero.
fn datetimes(s: &mut Schema, table: &str, columns: &[&str]) {
    for c in columns {
        s.execute(&format!(
            r#"UPDATE "{table}" SET "{c}" =
  strftime('%Y-%m-%d %H:%M:%S', substr("{c}", 1, 19) || ltrim(substr("{c}", 20), '.0123456789'))
  || CASE WHEN substr("{c}", 20, 1) = '.'
       AND substr(substr("{c}", 21, length(substr("{c}", 21)) - length(ltrim(substr("{c}", 21), '0123456789'))) || '000000', 1, 6) <> '000000'
     THEN '.' || substr(substr("{c}", 21, length(substr("{c}", 21)) - length(ltrim(substr("{c}", 21), '0123456789'))) || '000000', 1, 6)
     ELSE '' END
WHERE "{c}" GLOB '????-??-??[T ]??:??:??*'
  AND strftime('%s', substr("{c}", 1, 19) || ltrim(substr("{c}", 20), '.0123456789')) IS NOT NULL"#
        ));
    }
}

/// `06:07:08.5` becomes `2000-01-01 06:07:08.500000`.
fn times(s: &mut Schema, table: &str, columns: &[&str]) {
    for c in columns {
        s.execute(&format!(
            r#"UPDATE "{table}" SET "{c}" = '2000-01-01 ' || substr("{c}", 1, 8)
  || CASE WHEN substr(substr("{c}", 10) || '000000', 1, 6) <> '000000'
     THEN '.' || substr(substr("{c}", 10) || '000000', 1, 6) ELSE '' END
WHERE "{c}" GLOB '??:??:??*'"#
        ));
    }
}

/// The 16 bytes of a UUID become its text, `67e55044-10b1-426f-9247-bb680e5fe0c8`.
fn uuids(s: &mut Schema, table: &str, columns: &[&str]) {
    for c in columns {
        s.execute(&format!(
            r#"UPDATE "{table}" SET "{c}" = lower(
  substr(hex("{c}"), 1, 8) || '-' || substr(hex("{c}"), 9, 4) || '-' || substr(hex("{c}"), 13, 4)
  || '-' || substr(hex("{c}"), 17, 4) || '-' || substr(hex("{c}"), 21))
WHERE typeof("{c}") = 'blob' AND length("{c}") = 16"#
        ));
    }
}

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.on(Dialect::Sqlite, |s| {
            uuids(s, "users", &["pid"]);
            datetimes(s, "users", &["created_at", "updated_at", "reset_sent_at"]);
            datetimes(
                s,
                "users",
                &["email_verification_sent_at", "email_verified_at"],
            );
            datetimes(s, "users", &["magic_link_expiration"]);
            datetimes(s, "posts", &["created_at", "updated_at", "published_at"]);
            times(s, "shops", &["opens_at"]);
        });
    }
}
```

### Step 4: models

Delete `src/models/_entities/`. Each table is one `#[model]` struct, with the
relations and validations on it. Its file is named after the struct, as in
Rails: `src/models/user.rs`, not `users.rs`. The generators look for models
under that name.

```rust no-syntax-check="code for Loco 1.x"
// before: src/models/users.rs, beside the generated _entities/users.rs
pub use super::_entities::users::{self, ActiveModel, Entity, Model};

#[derive(Debug, Validate, Deserialize)]
pub struct Validator {
    #[validate(length(min = 2, message = "Name must be at least 2 characters long."))]
    pub name: String,
    #[validate(email(message = "invalid email"))]
    pub email: String,
}

impl Validatable for ActiveModel { /* .. */ }

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        self.validate()?;
        if insert {
            let mut this = self;
            this.pid = ActiveValue::Set(Uuid::new_v4());
            this.api_key = ActiveValue::Set(format!("lo-{}", Uuid::new_v4()));
            Ok(this)
        } else {
            Ok(self)
        }
    }
}
```

```rust
// after: src/models/user.rs
use loco_rs::prelude::*;
use serde::Deserialize;

fn new_api_key() -> String {
    format!("lo-{}", Uuid::new_v4())
}

#[model(crate = loco_rs::orm)]
#[derive(Deserialize)]
#[has_many(posts: super::post::Post)]
pub struct User {
    pub id: Id<User>,
    #[column(generate = Uuid::new_v4)]
    pub pid: Uuid,
    #[validate(email(message = "invalid email"))]
    pub email: String,
    pub password: String,
    #[column(generate = new_api_key)]
    pub api_key: String,
    #[validate(length(minimum = 2, message = "Name must be at least 2 characters long."))]
    pub name: String,
    pub reset_token: Option<String>,
    pub reset_sent_at: Option<Timestamp>,
    pub email_verification_token: Option<String>,
    pub email_verification_sent_at: Option<Timestamp>,
    pub email_verified_at: Option<Timestamp>,
    pub magic_link_token: Option<String>,
    pub magic_link_expiration: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

```rust
// after: src/models/post.rs
use loco_rs::prelude::*;

use super::user::User;

#[model(crate = loco_rs::orm)]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub views: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

- The struct lists every column of the table, `NULL`able ones as `Option`.
- A field cannot have the name of a model method, such as `key`, `count`,
  `first`, `last`, `all`, `ids`, `query` or `change`. Rename the field and keep
  the column: `#[column(name = "key")] pub lookup_key: String`.
- `created_at` and `updated_at` are set for you; delete the `before_save` that
  did it. Other callbacks are described in
  [Validations and callbacks](/docs/how-to/model-validations-callbacks).
- A key is an `Id<User>`, not an `i32` or `i64`: `Id::new(1)` makes one and
  `id.into_inner()` gives the number. `Id<User>` and `Id<Post>` do not mix.
- A UUID key (`PkUuid`) stays a `Uuid`: `#[primary_key]` and `#[column(generate = Uuid::new_v4)]` on
  `pub id: Uuid`.
- The rules have Rails' names, listed below, and a message goes inside the rule's
  own parentheses, as above. Without one the text differs from 1.x (`is
  invalid`, `is too short (minimum is 2 characters)`).
- A `NOT NULL` column left unset now fails validation with `can't be blank`. If the database has a
  default for it (`..WithDefault` in 1.x), mark the field `#[column(default)]`, with a scale
  `#[column(decimal(10, 2), default)]`; otherwise every create that relied on the default fails.
- `length`, `range`, `numericality`, `inclusion` and `format` refuse a `NULL`, as
  in Rails; 1.x skipped it. A nullable column that may stay empty adds `allow_nil`:
  `#[validate(range(min = 1, max = 5), allow_nil)]`.
- The name of a `belongs_to` is that of the key without `_id`: `#[belongs_to(assignee: User)]` for `assignee_id`,
  `#[belongs_to(parent: Category)]` for a `parent_id` to the same table.
- A table whose name is not the plural of the struct's needs
  `#[model(crate = loco_rs::orm, table_name = "..")]`.
- The table of a many-to-many relation has a model too. It has no `id`, so name its key columns:
  `#[model(crate = loco_rs::orm, table_name = "tags_posts", primary_key = (tag_id, post_id))]` on
  `pub struct Tagging`, with `#[belongs_to(tag: Tag)]` and `#[belongs_to(post: Post)]`. `Tag` then has
  `#[has_many(taggings: Tagging)]` and `#[has_many(posts: Post, through = taggings)]`.
- Each column is a constant of the struct, `Post::active`, so a method cannot have the name of a column.
  Rename a finder such as `fn active()`.
- `Column` types become: `DateTimeWithTimeZone` → `Timestamp`, `DateTime` →
  `chrono::NaiveDateTime`, `Date` → `chrono::NaiveDate`, `Time` →
  `chrono::NaiveTime`, `Json` → `serde_json::Value`, an `i64` key → `Id<User>`.
  `Decimal`, `Uuid` and `Vec<String>` stay; the first two are in the prelude.
- An `Interval` column is a `loco_rs::orm::pg::PgInterval`. A `String`, as 1.x generated it, compiles but cannot be read or written;
  `cargo loco doctor` names it.
- A `Decimal` column with a scale says so: `#[column(decimal(10, 2))]`. Values are
  then rounded to it. On SQLite a value just written now prints with its scale, `168.00` where 1.x gave `168`.
- An enum with `DeriveActiveEnum` becomes one of these, where `#[stored("..")]` is the old
  `string_value` if it is not the variant's name in `snake_case`:

```rust no-syntax-check="three enums of one name"
#[db_enum(text, crate = loco_rs::orm)]              // rs_type = "String", db_type = "String(..)"
pub enum Status { Draft, #[stored("PUB")] Published }

#[db_enum(int, crate = loco_rs::orm)]               // rs_type = "i32"
pub enum Status { Draft = 0, Published = 1 }

#[db_enum(native = "status", crate = loco_rs::orm)] // db_type = "Enum"
pub enum Status { Draft, Published }
```

With `#[derive(Serialize, Deserialize)]` its JSON, also in `db/seeds/`, is now the stored text (`"draft"`), where 1.x
wrote the variant's name (`"Draft"`). `#[serde(rename_all = "PascalCase")]` keeps the old one.

| `validator` rule in 1.x | `#[validate(..)]` on the `#[model]` field |
|---|---|
| `length(min = 2, max = 9)`, `length(equal = 4)` | `length(minimum = 2, maximum = 9)`, `length(is = 4)` |
| `range(min = 1, max = 5)`, `email`, `url` | the same |
| `required` | `presence` |
| `regex(path = ..)` | `format = "^[a-z]+$"` |
| `contains(..)`, `does_not_contain(..)` | `format(with = "..")`, `format(without = "..")` |
| `must_match(other = "..")` | `confirmation`, with a `#[transient]` field `<name>_confirmation` |
| `custom(function = "check")` | `custom = check`; for a fixed list, `inclusion(["draft", "live"], message = "..")` |
| `code = ".."` | not supported; the codes are Rails' (`blank`, `too_short`, `taken`) |
| a query for a duplicate | `uniqueness` |

A struct that is not a model, such as request parameters, still derives
`validator::Validate` and keeps the names of 1.x. `ModelValidationMessage` and
`into_db_error` are gone: a save that fails validation returns
`ModelError::Validation(e)`. Its text is only `Model validation failed`, where 1.x
wrote the messages as JSON; they are in `e.errors`.

More shapes are in [Entities are gone](#entities-are-gone-the-model-struct-is-the-model).

### Step 5: queries

Queries name no database: they run on the request's. Remove the `db` argument
from your own finders too, and `users::Model` becomes `User` everywhere, in
mailers, tasks and views as well.

```rust no-syntax-check="code for Loco 1.x"
// before
impl Model {
    pub async fn find_by_email(db: &DatabaseConnection, email: &str) -> ModelResult<Self> {
        let user = users::Entity::find()
            .filter(model::query::condition().eq(users::Column::Email, email).build())
            .one(db)
            .await?;
        user.ok_or_else(|| ModelError::EntityNotFound)
    }
}

let txn = db.begin().await?;
let mut user = user.into_active_model();
user.name = Set(name);
let user = user.update(&txn).await?;
txn.commit().await?;
```

```rust
// after
impl User {
    pub async fn find_by_email(email: &str) -> orm::Result<Self> {
        Self::find_by(Self::email.eq(email)).await.required()
    }
}
```

```rust
// after: where it is called
let user = User::find_by_email("ann@example.com").await?;
let name = "Ann";
let user = transaction(async |_tx| {
    user.change().set(User::name, name).update().await
}).await?;
```

The methods of `impl ActiveModel` move to `impl User`, and their callers drop
`.into_active_model()`:

```rust no-syntax-check="code for Loco 1.x"
// before
impl ActiveModel {
    pub async fn verified(mut self, db: &DatabaseConnection) -> ModelResult<Model> {
        self.email_verified_at = ActiveValue::set(Some(Local::now().into()));
        self.update(db).await.map_err(ModelError::from)
    }
}
user.into_active_model().verified(&ctx.db).await?;
```

```rust
// after
use chrono::Utc;

impl User {
    pub async fn verified(self) -> orm::Result<Self> {
        self.change().set(Self::email_verified_at, Some(Utc::now())).update().await
    }
}
```

The call is `user.verified().await?`.

`Utc` is not in the prelude: in `src/models/user.rs`, `use
chrono::{offset::Local, Duration};` becomes `use chrono::{Duration, Utc};`.

`transaction` is in the prelude and runs on the database in scope, so a model
method can call it too. An error the block returns rolls it
back. `ModelResult` still works; a method needs it only for an error of `ModelError`, such as `ModelError::msg(..)`. `db.begin()`, `commit()` and `rollback()` are still there, but each statement
must then name the guard, `.update().on(&tx).await?`, or it fails.

A query with a join, a sort and a sum:

```rust no-syntax-check="code for Loco 1.x"
// before
let posts = posts::Entity::find()
    .join(JoinType::InnerJoin, posts::Relation::Users.def())
    .filter(Condition::all().add(users::Column::Email.eq("ann@example.com")).add(posts::Column::Views.gte(10)))
    .order_by_desc(posts::Column::CreatedAt)
    .limit(50)
    .all(db)
    .await?;
let views = posts::Entity::find()
    .select_only()
    .column(posts::Column::UserId)
    .column_as(posts::Column::Views.sum(), "views")
    .group_by(posts::Column::UserId)
    .into_model::<ViewsByUser>()
    .all(db)
    .await?;
```

```rust
// after
let posts = Post::query()
    .joins(Post::user)
    .filter(User::email.eq("ann@example.com") & Post::views.ge(10))
    .order(Post::created_at.desc())
    .limit(50)
    .all()
    .await?;
let views: Vec<(Id<User>, Option<i64>)> = Post::query()
    .group(Post::user_id)
    .select((Post::user_id, sql::sum(Post::views)))
    .all()
    .await?;
```

Raw SQL read into a model matches the columns by name, as in 1.x, so `SELECT *` works whatever the
order of the table. A column of the struct that the statement leaves out is an error. A tuple reads
the columns in the order of the statement. On PostgreSQL an interval cast to text is ISO 8601 now, `P2DT3H` for
`2 days 03:00:00`.

If the model signs users in, `Authenticable` becomes `SessionUser`, which names
no database:

```rust no-syntax-check="code for Loco 1.x"
// before
#[async_trait]
impl Authenticable for Model {
    async fn find_by_api_key(db: &DatabaseConnection, api_key: &str) -> ModelResult<Self> {
        Self::find_by_api_key(db, api_key).await
    }
    async fn find_by_claims_key(db: &DatabaseConnection, claims_key: &str) -> ModelResult<Self> {
        Self::find_by_pid(db, claims_key).await
    }
}
```

```rust
// after
#[async_trait]
impl SessionUser for User {
    async fn find_by_session_id(_ctx: &AppContext, pid: &str) -> Result<Option<Self>> {
        let Ok(pid) = Uuid::parse_str(pid) else { return Ok(None) };
        Ok(Self::find_by(Self::pid.eq(pid)).await?)
    }
    async fn find_by_api_key(_ctx: &AppContext, key: &str) -> Result<Option<Self>> {
        Ok(Self::find_by(Self::api_key.eq(key)).await?)
    }
}
```

The default `find_by_claims` hands the token's `pid` to `find_by_session_id`,
so tokens that 1.x issued keep working. Say in `config/*.yaml` how a request may
sign in; without it only the session cookie counts:

```yaml
auth:
  strategies: [jwt, api_key]
```

List each way the app uses. An app that takes tokens and also signs people in
with the session cookie needs `[session, jwt]`.

Requests, jobs and tasks have a database in scope. Elsewhere, or to use a second
database, name it before the `.await`: `Post::query().all().on(&db).await?`. See
[How a query finds its database](/docs/explanation/finding-the-database).

A query with `.includes(..)` gives a type of its own, which has the accessor `post.user()`. A finder that
returns it says so: `ModelResult<Vec<post::With<(post::user,)>>>`. The module `post` is made beside the struct,
so another file imports it with `use super::post::{post, Post};`.

`count()` gives an `i64`, where 1.x gave a `u64`. `find_by` gives an `Option`; `.required()` turns `None` into the not-found
error. The other calls are in [Query API mapping](#query-api-mapping).

### Step 6: routes

Controllers no longer have a `routes()` function. Handlers are `pub`, and
`src/routes.rs` draws them all.

```rust no-syntax-check="code for Loco 1.x"
// before: src/controllers/posts.rs
async fn list(State(ctx): State<AppContext>) -> Result<Response> { /* .. */ }

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/", get(list))
        .add("/", post(create))
        .add("/{id}", get(get_one))
        .add("/{id}", put(update))
        .add("/{id}", delete(remove))
}

// before: src/app.rs
fn routes(_ctx: &AppContext) -> AppRoutes {
    AppRoutes::with_default_routes()
        .add_route(controllers::posts::routes())
        .add_route(controllers::auth::routes())
}
```

```rust no-syntax-check="routes to the handlers of the 1.x app above"
// after: src/routes.rs
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.namespace("api", |api| {
        api.resources(resources!(controllers::posts, except: [new, edit]));
    });
    routes.scope("/api/auth", |auth| {
        auth.post("/register", controllers::auth::register);
        auth.get("/verify/{token}", controllers::auth::verify);
    });
    routes.get("/", controllers::page::index);
}
```

```rust
// after: src/app.rs
use crate::routes;

fn routes(routes: &mut RouteSet) {
    routes::draw(routes);
}
```

| 1.x | 2.0 |
|---|---|
| `Routes::new().add("/posts", get(index))` | `routes.get("/posts", controllers::posts::index)` |
| `.prefix("/api")` | `routes.scope("/api", \|api\| { .. })` |
| `.layer(l)` on a `Routes` | `scope.layer(l)` inside the scope |
| `list`, `get_one`, `add`, `remove` handlers | `index`, `show`, `create`, `destroy`, if you use `resources!` |
| `AppRoutes::with_default_routes()` | nothing: the health checks are always there |
| `.add_route(oauth::routes::<OAuth>())` | `oauth::routes::<OAuth>(routes)` |
| `boot::list_endpoints::<App>(&ctx)` | `boot::drawn_routes::<App>()` |
| `AppRoutes::to_router(..)` | `boot::build_router::<App>(routes, ctx, Router::new())` |

When the app compiles again, compare `cargo loco routes` with the list you
saved: nothing else checks that you drew them all. The new list is a table, not a
tree. 2.0 also lists `PATCH` beside each `PUT` of `resources!`, `/up` and `/_loco/jobs`.

### Step 7: controllers

```rust no-syntax-check="code for Loco 1.x"
// before
#[debug_handler]
async fn list(
    State(ctx): State<AppContext>,
    Query(pagination): Query<query::PaginationQuery>,
) -> Result<Json<Page<PostDto>>> {
    let res = query::paginate(
        &ctx.db,
        Entity::find().order_by_asc(Column::Id),
        None,
        &pagination,
    )
    .await?;
    Ok(Json(Page::from_query(res)))
}
```

```rust
// after
use loco_rs::{orm::Page as OrmPage, prelude::*};
use serde::Serialize;

// `Page` and `PostDto` are the starter's own, from `src/dtos/`
#[derive(Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total_items: u64,
}

impl<T> Page<T> {
    pub fn from_query<M: Into<T>>(res: OrmPage<M>) -> Self {
        Self {
            items: res.items.into_iter().map(Into::into).collect(),
            total_items: res.total_items,
        }
    }
}

#[derive(Serialize)]
pub struct PostDto {
    pub id: i64,
}

impl From<Post> for PostDto {
    fn from(m: Post) -> Self {
        Self { id: m.id.into_inner() }
    }
}

#[debug_handler(state = AppContext)]
pub async fn index(Query(pagination): Query<PaginationQuery>) -> Result<Json<Page<PostDto>>> {
    let page = Post::query()
        .order(Post::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;
    Ok(Json(Page::from_query(page)))
}
```

- `loco_rs::orm::Page<T>` replaces `query::PageResponse<T>`. It has `items`,
  `page`, `page_size`, `total_pages` and `total_items`. In the starter's own
  `Page::from_query` (`src/dtos/common.rs`), import `loco_rs::orm::Page` under
  another name (`use loco_rs::orm::Page as OrmPage;`), `res.page` becomes `res.items` and
  `res.meta.page` becomes `res.page`, and so on for the other three. `?page=0`
  now answers with `page: 1`. Loco's own envelope, which new apps use, is
  `Pager::from(page)`: `{"results": [..], "pagination": {..}}`. Keep your `Page`
  if clients read its JSON.
- `orm::Page` is not `Serialize`. A handler that sent the `PageResponse` itself answered
  `{"page": [..], "meta": {..}}`: to keep that, send a struct of your own with these two fields, filled from
  `results` and `info` of `Pager::from(page)`.
- A handler that sent a model itself needs a struct in `src/views/` with the same fields, or `Serialize` on
  the model, which sends every column.
- **A page has at most 100 rows.** A larger `page_size` is lowered to that without an error, so a client that
  asked for all rows at once now gets the first 100. Raise `server.max_page_size`, or take
  `Query<PaginationUpTo<1000>>` in that handler.
- One extractor says who is signed in, whatever the credential. `auth::JWT`,
  `auth::JWTWithUser<T>`, `auth::ApiToken<T>` and `Authenticable` are gone:

  | 1.x | 2.0 |
  |---|---|
  | `auth: auth::JWT`, then `User::find_by_pid(&ctx.db, &auth.claims.pid)` | `CurrentUser(user): CurrentUser<User>` |
  | `auth: auth::JWTWithUser<User>`, `auth::ApiToken<User>`, then `auth.user` | the same |

  A route that must accept only API keys needs its own check, because
  `auth.strategies` holds for the whole app. With `session` among them, the
  session cookie also opens the routes that took only a token in 1.x.
- A handler that only used `ctx` for `&ctx.db` can drop `State(ctx)`; the
  compiler warns about each one.
- `#[debug_handler]` needs `(state = AppContext)` in a handler that no longer
  takes `State(ctx)`.
- An `i64` from a request becomes a key with `Id::new(params.user_id)`.
  `Path(id): Path<Id<Post>>` works directly.
- The prelude no longer exports SeaORM's names: `Set`, `Condition`,
  `DatabaseConnection`, `EntityTrait`, `ColumnTrait`, `ModelTrait`,
  `ActiveModelTrait`, `IntoActiveModel`, `QueryFilter`, `QueryOrder`,
  `QuerySelect`, `TransactionTrait` and the others. Delete the imports; their
  methods are on the model and its queries
  ([Query API mapping](#query-api-mapping)). It has new ones that can clash with
  yours, such as `Clock`, `clock`, `Service`, `Settings`, `path`, `header`,
  `StatusCode`, `Valid`, `Invalid`, `Record`, `Mail`, `Flash`, `Id`, `Db`,
  `select` and `sql`. An explicit `use` of your own wins.
- **A failed validation answers `422`, not `400`**, with the messages in lists:
  `{"error": .., "description": .., "errors": {"name": ["is too short"]}}`. 1.x
  answered `{"errors": {"name": [{"code": .., "message": ..}]}}`. Change the
  clients that read it, or keep the old answer with
  `errors: { validation_response: bad_request }` in `config/*.yaml`.
- A body that cannot be read answers `{"error": .., "description": ..}` with an error that names the status:
  `payload_too_large` (`413`), `unsupported_media_type` (`415`), `unprocessable_entity` (`422`). All three were
  `{"error": "Bad Request"}`.
- `/posts/` is the route `/posts`. In 1.x it was a `404` of its own.
- `ErrorDetail::errors` holds a box: `Some(Box::new(value))`.
- `JsonValidate` and the other old extractors are gone
  ([replacements](#removed-extractors)).
- Errors that no handler shaped answer with `{"error": .., "description": ..}`,
  and a browser gets `assets/views/errors/<status>.html` when the app has that
  template. In development a server error's JSON also has a `debug` member
  ([details](/docs/how-to/see-what-a-request-did)).

### Step 8: views and DTOs

```rust no-syntax-check="code for Loco 1.x"
// before
use sea_orm::prelude::{Date, DateTimeWithTimeZone};

impl From<posts::Model> for PostDto {
    fn from(m: posts::Model) -> Self {
        Self { id: m.id, user_id: m.user_id, created_at: m.created_at }
    }
}
```

```rust
// after
use loco_rs::orm::Timestamp;

pub struct PostDto {
    pub id: i64,
    pub user_id: i64,
    pub created_at: Timestamp,
}

impl From<Post> for PostDto {
    fn from(m: Post) -> Self {
        Self { id: m.id.into_inner(), user_id: m.user_id.into_inner(), created_at: m.created_at }
    }
}
```

`Timestamp` is in UTC and its JSON is the same as before,
`2024-03-05T06:07:08Z`. Only a value that 1.x stored on SQLite with another
offset (`+03:00`) is now written in UTC. Tera templates need no change.

Keep the `#[ts(..)]` attributes of a DTO: `cargo test` writes the same types to
`frontend/src/bindings/` as before.

### Step 9: mailers

The templates and `mail_template` are unchanged, and so is `impl Mailer`, with its
`#[async_trait]`. A mailer that sends an `Email` it built itself calls
`Self::deliver_email(ctx, &email)`: that was `Self::mail(ctx, &email)`, and
`mail(action, locals)` now starts a message from a template. The model type in
the arguments differs too:

```rust no-syntax-check="code for Loco 1.x"
// before
use crate::models::users;
pub async fn send_welcome(ctx: &AppContext, user: &users::Model) -> Result<()> { /* .. */ }
```

```rust
// after
use crate::models::user::User;
pub async fn send_welcome(ctx: &AppContext, user: &User) -> Result<()> { todo!() }
```

- `ctx.mailer` is no longer an `Option`: drop the `.unwrap()` or `if let`.
- Links in mails are built from `server.host`. Check that it holds the public
  address in production.

### Step 10: workers and tasks

A job names the type in `Hooks::jobs`, and the queue finds it by its **name**.
Jobs that 1.x queued run in 2.0 when a job with the same name takes the same
arguments, so keep both.

```rust no-syntax-check="code for Loco 1.x"
// before: src/workers/report.rs
pub struct Worker {
    pub ctx: AppContext,
}

#[async_trait]
impl BackgroundWorker<WorkerArgs> for Worker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }
    fn class_name() -> String {
        "Report".to_string()
    }
    async fn perform(&self, args: WorkerArgs) -> Result<()> { /* .. */ }
}

Worker::perform_later(&ctx, WorkerArgs {}).await?;
```

```rust
// after: src/jobs/report.rs
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub struct ReportArgs {}

pub struct Report;

impl Job for Report {
    type Args = Json<ReportArgs>;

    async fn perform(ctx: &AppContext, Json(args): Json<ReportArgs>) -> Result<()> { todo!() }
}
```

```rust
// after: where it is queued
Report::perform_later(&ctx, &Json(ReportArgs {})).await?;
```

Move `src/workers/` to `src/jobs/`, with a `mod.rs` that lists the files, and
`tests/workers/` to `tests/jobs/` (`mod workers;` in `tests/mod.rs` becomes `mod jobs;`).

A job's name is its struct's name. `cargo loco generate worker` wrote
`struct Worker` with `class_name()` `"Report"`: call the struct `Report`, or
return the old name from `job_name`. A worker without `class_name` was already
named after its struct. Mail that 1.x queued (`MailerWorker`) is sent without a
job of yours. `tags()` now returns `&'static [&'static str]`; drop one that
returned an empty list.

Tasks lose `#[async_trait]` and are otherwise unchanged:

```rust no-syntax-check="code for Loco 1.x"
// before
#[async_trait]
impl Task for UserDelete { /* .. */ }
```

```rust
// after: src/tasks/user_delete.rs
use loco_rs::prelude::*;

pub struct UserDelete;

impl Task for UserDelete {
    fn task(&self) -> TaskInfo { todo!() }
    async fn run(&self, ctx: &AppContext, vars: &task::Vars) -> Result<()> { todo!() }
}
```

### Step 11: `app.rs`, `main.rs` and `lib.rs`

```rust no-syntax-check="code for Loco 1.x"
// before: src/app.rs
#[async_trait]
impl Hooks for App {
    async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult> {
        create_app::<Self, Migrator>(mode, environment, config).await
    }
    fn routes(_ctx: &AppContext) -> AppRoutes { /* .. */ }
    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue.register(crate::workers::report::Worker::build(ctx)).await?;
        Ok(())
    }
    fn register_tasks(tasks: &mut Tasks) {
        tasks.register(tasks::user_delete::UserDelete);
    }
    async fn truncate(ctx: &AppContext) -> Result<()> {
        truncate_table(&ctx.db, users::Entity).await?;
        Ok(())
    }
    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        db::seed::<users::ActiveModel>(&ctx.db, &base.join("users.yaml").display().to_string())
            .await?;
        Ok(())
    }
}
```

```rust
// after: src/app.rs
use std::path::Path;

use loco_rs::{
    app::{AppContext, Hooks},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    db,
    environment::Environment,
    prelude::{Jobs, RouteSet},
    task::Tasks,
    Result,
};

use crate::{jobs::report::Report, models::user::User, routes, tasks};

pub struct App;
impl Hooks for App {
    async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }
    fn routes(routes: &mut RouteSet) {
        routes::draw(routes);
    }
    fn migrations() -> loco_rs::orm::migrate::Migrations {
        crate::migrations::all()
    }
    fn models(models: &mut loco_rs::describe::Models) {
        models.register::<User>();
    }
    fn jobs(jobs: &mut Jobs) {
        jobs.register::<Report>();
    }
    fn tasks(tasks: &mut Tasks) {
        tasks.register(tasks::user_delete::UserDelete);
    }
    async fn truncate(ctx: &AppContext) -> Result<()> {
        db::truncate::<User>(&ctx.db).await?;
        Ok(())
    }
    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?;
        Ok(())
    }
}
```

- `cargo loco db prepare`, which the new Dockerfile runs at each start, also calls
  `seed` when the database had no tables. The seeds of a 1.x starter are users with a
  password anyone can read in its repository. Unless you replaced them, start `seed`
  with `if ctx.environment == Environment::Production { return Ok(()); }`.
- `Hooks::models` is new: name every model. `cargo loco doctor`, `describe` and the
  console know only those, and in development the log warns about one that is missing.
- `truncate_table(&db, users::Entity)` is `db::truncate::<User>(&db)`, and
  `db::seed` takes the model and a `&Path`. `db::migrate::<Migrator>(&db)`, `reset`,
  `down` and `status` take the app: `db::migrate::<App>(&db)`. `reset_autoincrement`,
  `dump_tables`, `get_tables`, `entities`, `run_app_seed` and `run_app_dump` are gone.
- `db::dump::<users::ActiveModel>(&ctx.db, "path")` in `Hooks::dump` is
  `db::dump::<User>(&ctx.db, &base.join("users.yaml"))`. It needs `Deserialize` on the
  model and no `Serialize`.
- `db::verify_access(&db)` is gone. It asked PostgreSQL only whether the user owns a
  table, so it failed for a user who was granted the rights, and for a new, empty
  database. `cargo loco doctor` names the tables the user may not read or write; in
  code, run a query on the table you need.
- `Hooks::seed` reads `db/seeds/` now: run `mkdir -p db && git mv src/fixtures
  db/seeds`. While YAML files are left in `src/fixtures/`, `cargo loco db seed`
  stops with an error.
- `Hooks::middlewares` returned a list; `Hooks::middleware(stack)` changes the
  default one, outermost layer first: `stack.push(..)`, `insert_before::<M>(..)`,
  `swap::<M>(..)`, `remove::<M>()`. It gets no `ctx`: add a layer that needs the settings in
  `Hooks::after_routes(router, ctx)`.
- `AppContext` shares its fields, so one cannot be moved out of it. Where the
  compiler says `cannot move out of dereference of AppContext`, clone the field:
  `ctx.config` → `ctx.config.clone()`. Reading a field and
  `ctx.config.server.port = 5150` work as before, except that two fields of one
  `mut ctx` cannot be borrowed at once when either borrow is mutable. A
  pattern, `let AppContext { config, .. } = ctx`, becomes one `let` per field.
- Remove `#[async_trait]` from `impl Hooks`. `Initializer` and `Mailer` keep
  it.
- Imports in `app.rs`: add `loco_rs::prelude::{Jobs, RouteSet}` and your own
  `routes`, jobs and models; remove `controllers`, `async_trait`, `AppRoutes`,
  `BackgroundWorker`, `Queue`, `truncate_table` and `migration::Migrator`.
- `src/bin/main.rs`: `cli::main::<App, Migrator>()` → `cli::main::<App>()`, and
  drop `use migration::Migrator`.
- `src/lib.rs`: add `pub mod jobs;`, `pub mod migrations;` and
  `pub mod routes;`, remove `pub mod workers;`.
- `src/models/mod.rs`: remove `pub mod _entities;`, but keep its
  `#[allow(unknown_lints, clippy::empty_enums)]`, as `#![allow(..)]` at the top,
  if CI runs clippy with `-W clippy::pedantic`.
- `examples/playground.rs` compiles as it is; only its commented-out queries
  show SeaORM.

### Step 12: tests and fixtures

`boot_test` now gives each test its own rolled-back database state, so
`serial_test`, `seed::<App>` and the `_with_create_db` variants are gone. Your
model's queries run inside `app.scope(..)`, and inside `request` as they are.

```rust no-syntax-check="code for Loco 1.x"
// before
#[tokio::test]
#[serial]
async fn can_find_by_email() {
    let boot = boot_test::<App>().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();
    let user = Model::find_by_email(&boot.app_context.db, "user1@example.com").await;
    assert!(user.is_ok());
}
```

```rust
// after
#[tokio::test]
async fn can_find_by_email() {
    let app = boot_test::<App>().await.unwrap();
    app.scope(async {
        let user = User::find_by_email("user1@example.com").await;
        assert!(user.is_ok());
    })
    .await;
}
```

| 1.x | 2.0 |
|---|---|
| `boot.app_context` | `app.ctx` |
| `boot_test_with_create_db`, `boot_test_unique_port` | `boot_test` |
| `request`, `request_with_create_db` | `boot_test`, then `app.request` and `app.ctx`. `request` is deprecated and removed in 3.0 |
| `request_with_config`, `request_config_with_create_db` | `boot_test::<App>().request_config(config)`. `request_with_config` is deprecated and removed in 3.0 |
| `ctx.mailer.unwrap().deliveries()` | `ctx.mailer.deliveries()` |
| `Worker::perform_later(..)` | `Report::perform_later(..)`. With `workers.mode: ForegroundBlocking`, as in the `config/test.yaml` of 1.x, it runs the job at once and returns its error, as before; with a queue, follow it with `app.perform_enqueued_jobs()` |

- `loco_rs::testing::prelude::*` includes `loco_rs::prelude::*`, so a test imports only
  the first; importing both warns. That replaces the `sea_orm` imports of the tests too.
- A helper that returned an `ActiveModel` to insert returns a `loco_rs::orm::Build<Post>`,
  what `Post::new().set(..)` gives, and the test calls `.create()` on it.
- The rows of `tests/fixtures/` are there in every test, where 1.x loaded them
  in the tests that called `seed`. A test that needs an empty table starts with
  `User::query().all_rows().delete_all().await?`.
- Many tests no longer use `ctx`: write `_ctx` where the compiler says so.
- A `serde_json::Value` keeps the order of its keys, where 1.x sorted them. A snapshot of one changes, and so
  does the order of the keys in a response made with `json!`.
- A snapshot of a finder that found nothing, such as `can_find_by_email`, changes from
  `EntityNotFound` to `NotFound { model: "User", lookup: None }`.
- A snapshot of a validation error changes from `Err(Custom("{..}"))` to
  `Err(Validation(ValidationErrors { .. }))`. Review it and accept it
  (`cargo insta review`, or `INSTA_UPDATE=always cargo test` without that tool).
- The starter's `test_can_validate_model` leaves `password` unset, so 2.0 also
  reports `password can't be blank`. Add `.set(User::password, "12341234")`
  there before you accept its snapshot, which must still list only `email` and
  `name`.
- On PostgreSQL, tests run in parallel on one database. Two that insert the
  same unique value wait for each other, so they pass but take longer; give each
  its own email to avoid that. Two that take the same locks in another order can
  deadlock, and PostgreSQL then fails one of them: in a test that also clears
  the database cache, insert the unique value first and clear the cache after. The ids of new rows go on counting from one run to the next: find a row
  by another column, and filter ids out of snapshots.

Test data moves from a list, `src/fixtures/users.yaml` (now
`db/seeds/users.yaml`), to `tests/fixtures/users.yml`, where each row has a name.
Every test starts with it loaded, so delete the calls of `seed::<App>`:

```yaml
# before: db/seeds/users.yaml
---
- id: 1
  email: user1@example.com

# after: tests/fixtures/users.yml
user1:
  id: 1
  email: user1@example.com
```

For a list whose rows start with `- id:` and a number, this writes the new file. Name other rows, such as those with
a UUID or of a join table, by hand:

```sh
mkdir -p tests/fixtures
sed -E '/^---$/d; s/^- id: ([0-9]+)$/user\1:\n  id: \1/' db/seeds/users.yaml > tests/fixtures/users.yml
```

A fixture holds the stored text of an enum (`draft`), also where `rename_all` keeps `Draft` in `db/seeds/`: change it in
the copied file.

The old test database has 1.x's tables and records. Delete it once, so that it
is built from the new migrations: remove the `*_test.sqlite*` files, or run
`dropdb myapp_test && createdb myapp_test`.

On PostgreSQL, let development builds optimize the hash that checks the
password of every new connection: it runs thousands of times for each one, and a
test opens several:

```toml
# Cargo.toml
[profile.dev.package.sha2]
opt-level = 3
```

Then `cargo check`, `cargo loco routes` and `cargo test` must pass before you
touch a database with data in it.

The CI file of a 1.x app also runs clippy with `-W clippy::pedantic`, which
finds new things. Allow them where they occur:

- Handlers are now `pub`, so the lints for documentation apply to them: put
  `#![allow(clippy::missing_errors_doc, clippy::too_long_first_doc_paragraph)]`
  at the top of `src/controllers/mod.rs`.
- Without `#[async_trait]`, a `perform`, `run` or hook that awaits nothing gets
  `unused_async_trait_impl` from Rust 1.98 on: put
  `#[allow(unknown_lints, clippy::unused_async_trait_impl)]` on it. Older
  versions do not know the lint, which is what `unknown_lints` is for.

### Step 13: carry the migration records over

SeaORM recorded applied migrations in `seaql_migrations`; loco-orm uses
`schema_migrations`. Until the records are carried over, `cargo loco db
migrate`, the other `db` commands that change the schema or empty tables, and
`auto_migrate` at boot stop with an error that names this command, before they
change anything. `cargo loco db status`, `db seed`, `task` and `scheduler` stop with it
too, and so does the start of the app, with or without `auto_migrate`. Do not drop
`seaql_migrations` first: the import reads it, and without it `db migrate`
fails with `relation "users" already exists`.

```sh
cargo loco db migrations import --dry-run   # shows what it would record
cargo loco db migrations import             # in production, add --write
cargo loco db status                        # every old migration is `up`
```

It matches each record to the file of the same name in `src/migrations/` and
writes the versions to `schema_migrations`, in one transaction, with the current
environment in `ar_internal_metadata`. No other table is changed, `seaql_migrations` stays, and a second run does nothing. If a record
has no matching file, it lists it and records nothing: add the missing file, or
correct its name.

- A migration that is in the app and not in the records is listed as pending.
  `db migrate` runs it, as it does the one from step 3; `auto_migrate: true` runs it at
  the next start.
- If your 1.x migrator overrode `migration_table_name`, Loco cannot see its
  records, so nothing stops `db migrate` either. Rename that table to
  `seaql_migrations` first.
- Once the upgrade has settled you can drop `seaql_migrations`. That also ends
  the check for unconverted values. Rolling back
  every imported migration while it exists makes the commands ask for the
  import again.

### Step 14: configuration

A key Loco does not know now stops the app, in every environment. The error
names the key, where it is and the closest valid name, and says what to do about
a key that 1.x had and 2.0 dropped. Run this for each environment before you
deploy:

```sh
cargo loco config show --environment production
cargo loco doctor --environment production     # also checks the secrets and server.hosts
```

Your own values belong under `settings:`, which is free-form
([details](#unknown-keys-and-unsafe-secrets-stop-the-app)). Then check these,
whose meaning or default changed:

| Key | What to do |
|---|---|
| `server.hosts` | list every public host name: production answers `403` to others. An empty list no longer starts there; write `["*"]` to accept any host ([details](#hosts-log-filtering-and-the-starters-sign-in)) |
| `auth.session.secret`, `auth.jwt.secret` | production needs random ones of at least 32 characters. The session secret is required, also in an app that only uses JWT, and it turns on `forgery_protection`: posts from a front end on another origin, also those with a JWT, then get a `403` until that origin is in `server.middlewares.forgery_protection.trusted_origins` |
| `server.middlewares.cors.allow_origins` | required when `cors` is enabled; write `["*"]` to allow any site |
| `server.middlewares.limit_payload.enable` | delete it: nothing read it. `body_limit: disable` turns the limit off |
| `server.host` | set the public address: links in mails, OAuth callbacks and `url_for` use it |
| `logger.filter_parameters` | personal data and secrets are now filtered from the log; extend the list if you have more |
| `errors.validation_response` | `unprocessable_entity` (`422`) by default; `bad_request` keeps the answer of 1.x (step 7) |
| `queue.max_connections` | 10 by default on PostgreSQL, 20 in 1.x; set it to keep more |
| `errors.pages` | on by default; `false` keeps JSON errors for browsers when `assets/views/errors/` has templates |
| a PostgreSQL pooler | behind PgBouncer in transaction mode, set its `max_prepared_statements` above 0; in session mode, add `session_pooler: true` to `database`, and to `queue` if that goes through it. Otherwise 2.0 does not connect ([details](/docs/how-to/deploy#behind-pgbouncer)) |
| `.env` | read in development and test; production does not read it unless `LOCO_DOTENV=1` is set |

Commands that write in production need `--write`, in deploy scripts, cron and
CI too ([details](#production-writes-need---write)). `cargo loco app update
--pretend` shows the optional differences with a new app's files; the list is
long. It leaves `src/bin/main.rs` out until `src/app.rs` has the `main` function
the new one calls, and prints that function. `--yes` replaces your `config/` with
that of a new app, without your own settings, queue and `api_key` strategy: commit
first, and go through `git diff config/` after it.

The `frontend/` of a clientside app stays as it is, and `app update` doesn't look
at it: the `spa` middleware still serves `frontend/dist`, and the pages keep calling
`/api/auth/*` with the token in `localStorage`.

Outside `config/`:

- Add `/log/` to `.gitignore`: development now writes its request log to
  `log/development.jsonl`.
- Replace `.claude/skills/loco/`, `.agents/skills/loco/` and `AGENTS.md`, if the
  app has them; the old ones teach coding agents SeaORM. Generate an app with
  the 2.0 `loco new` in a temporary directory, copy the three from it, and run
  `cargo loco skills` to describe your own app in them.
- Look through the README and CI files for `migration/`, `src/workers` and
  commands that need `--write`.

### Step 15: deploy

1. Let the 1.x queue drain, or leave the jobs: they are kept, and run in 2.0 if
   step 10 kept their names.
2. Stop every 1.x process, web and worker. The two versions must not work on
   one SQLite file at the same time. On PostgreSQL and Redis a 1.x worker left
   over by mistake does no harm to the queue: it does not see the jobs of 2.0,
   and 2.0 runs the jobs of both. A unique job is the exception: 1.x does not
   see one waiting from 2.0, so the same key queued on both runs twice.
3. Back up the database. On SQLite, copy the file and its `-wal` file, if there is
   one.
4. `cargo loco db migrations import --write`, check `cargo loco db status`, then
   `cargo loco db migrate --write`. Both need `LOCO_ACTOR` and a `log/` they can write to
   ([details](#production-writes-need---write)).
5. If a 1.x worker was killed, its jobs are still `processing`: run
   `cargo loco jobs requeue --write` now, while no worker runs.
6. Start 2.0.

Going back to 1.4 after that, drain the queue first: 1.x does not run the jobs
2.0 queued.

Do this by hand for the first deployment: an entrypoint that runs
`db prepare --write`, or `auto_migrate: true`, stops with the error of step 13.

A queued job whose name no registered job has is marked failed, with
``no job named `X` is registered`` as its last error. Register a job with that
name, then run it again with `cargo loco jobs retry --write`.

To go back to 1.x:

1. Stop everything that queues jobs: the 2.0 web processes and the scheduler.
2. Let the 2.0 workers empty the queue. 1.x cannot run the jobs 2.0 queued and
   does not show them either; they would wait for 2.0. The queue is empty when
   this prints no job, delayed ones included:

   ```sh
   cargo loco jobs list --status queued,processing
   ```

   A job that waits for its next attempt can take an hour. Drop the ones you do not need with
   `cargo loco jobs cancel --name Report --write`.

   Also deal with `--status failed`: `jobs retry` of 1.x would run a job of 2.0
   without its arguments.
3. Stop the 2.0 workers.
4. **PostgreSQL**: start 1.x on the upgraded database. It reads what 2.0 wrote, and
   everyone can sign in. This works until a new migration drops or renames something
   that 1.x uses, or adds a `NOT NULL` column without a default. Then restore the
   backup, or undo an added column with `cargo loco db rollback --write`.

   **SQLite**: once the migration of step 3 has run, 1.x starts but cannot read the
   UUIDs, so nobody can sign in. Restore the backup, and delete the database's
   `-wal` and `-shm` files before you do: SQLite would mix them into the restored
   file. To keep what 2.0 wrote, convert each UUID and time column back instead:

   ```sql
   UPDATE users SET pid = unhex(replace(pid, '-', '')) WHERE typeof(pid) = 'text'; -- SQLite 3.41 or newer
   UPDATE shops SET opens_at = substr(opens_at, 12) WHERE opens_at LIKE '2000-01-01 %';
   ```

   1.x reads the converted timestamps as they are, but compares and sorts them
   wrongly beside its own. If a new migration of 2.0 removed or changed a column, or you rolled an added one back, 2.0
   rebuilt that table, and 1.x cannot read a row in it whose decimal is a whole number: restore the backup.

A restored backup lacks everything written since, and a job that was waiting in it runs
again.

To upgrade again, repeat the deployment. If 1.x has migrated the database since, 2.0 asks for the
import once more. Each version leaves the other's migration records alone. On an SQLite file that you converted back, first delete the record of the
migration of step 3, or it does not run again:
`DELETE FROM schema_migrations WHERE version = 20261223000001;`.

Tokens, session cookies and cache entries of one version are read by the other,
as long as the secrets stay the same, so nobody has to sign in again.

### Generating code afterwards

`cargo loco generate` works again, and adds to the files above. A scaffold needs
`--no-auth` in an app with the 1.x sign-in: without it the command looks for the sign-in of a
new app and stops. To put its routes behind yours, name your user model in
`src/app.rs` and draw the routes in a scope with the layer:

```rust
// src/app.rs
fn authentication() -> loco_rs::auth::Authentication {
    loco_rs::auth::Authentication::by::<User>()
}
```

```rust no-syntax-check="routes to the handlers that `generate scaffold` wrote"
// src/routes.rs
routes.scope("/api", |api| {
    api.layer(RequireAuthentication);
    api.resources(resources!(controllers::posts, except: [new, edit]));
});
```

In a clientside app the first scaffold also adds what its pages use: `frontend/src/pager.ts`, and
`errors` on `ApiClientError` in `frontend/src/api/client.ts`. If you changed that part of the
client, it writes nothing and says what to add.

### Extensions that do not work with 2.0

A crate built for Loco 1.x compiles against `loco-rs` 1.x, whose types are not
those of 2.0, so none of the published ones works until it is released for 2.0.
This is the state of crates.io in December 2026:

| Crate | Needs | Instead |
|---|---|---|
| `loco-oauth2` | loco-rs 0.16, SeaORM | the `oauth` feature: [OAuth sign-in](/docs/how-to/oauth-sign-in) |
| `loco-openapi` | loco-rs 0.16 | none built in |
| `loco-extras` | loco-rs 0.4 | none needed |
| `loco-keycloak-auth` | loco-rs 0.15 | the `oauth` feature to sign people in; it doesn't check bearer tokens that Keycloak issued |
| `loco-inertia` | loco-rs 1.2 | `Inertia` in the prelude |
| `activeadmin`, `activeadmin-loco`, `loco-admin`, `muy-loco-admin`, `vein-admin` | loco-rs 0.16 to 1.4, SeaORM | none built in |
| `loco_shrine` | loco-rs 1.4 | [Attach files](/docs/how-to/attach-files) |
| `rhai-loco` | loco-rs 1.1 | none built in for Tera scripts |
| `dynamic-config-loco`, `memdet-loco` | loco-rs 1.x | none built in |
| `fhir-loco`, `openehr-loco` | loco-rs 1.x | none built in |
| `opensearch-client`, `rustbasic-passport` | loco-rs 1.4 or older, only for their optional Loco support | use them without it |
| `loco_ransack`, `reefadmin`, `rust_llm_loco` | SeaORM entities | none built in |
| `rust_llm_cli` | an app on 1.x: it writes code with SeaORM, `Routes::new()` and `BackgroundWorker` | none built in |
| `loco-generate-via-sql` | the flags `--htmx`, `--html` and `--api` of `generate scaffold`, which are gone | run it with `--kind none`, which adds no flag |

A crate that neither depends on `loco-rs` or SeaORM nor writes Loco code (`loco_rqrcode`,
`vld-web`, `fluent-templates` 0.15, `axum-extra` 0.10) keeps working. An
extension can move to 2.0 with the steps on this page.

Of the example apps, [chat-rooms](https://github.com/loco-rs/chat-rooms) and
[todo-list](https://github.com/loco-rs/todo-list) are written for 1.x or older.
The starters are part of `loco new`, which writes 2.0 apps.

### Errors you meet on the way

| Error | Step |
|---|---|
| `unresolved import migration`, `loco_rs::schema` | 2 |
| `unresolved import sea_orm`; `cannot find trait ActiveModelBehavior`, `ConnectionTrait`; `cannot find type DbErr` | 4 |
| `unknown #[validate] rule`, or `min` / `max` refused in `length` | 4 |
| `#[model] needs exactly one key` on a join table | 4: `primary_key = (a, b)` |
| `duplicate definitions with name ..` (E0592), `multiple .. found` (E0034) on a model | 4: a method has the name of a column |
| `expected Vec<Post>, found Vec<LoadedPost<..>>` | 5: `post::With<(post::user,)>` |
| `unresolved import loco_rs::model::query`; `cannot find type DatabaseConnection` | 5 |
| `this function takes 1 argument but 2 arguments were supplied` (E0061); `no method named into_active_model` | 5: drop `db`, and the call |
| `method find_by_api_key has an incompatible type for trait` (E0053) | 5 |
| `cannot find type Routes`; `unresolved import loco_rs::controller::AppRoutes` | 6 |
| `cannot find function routes in module controllers::..` | 6 |
| `cannot find module or crate query`; `cannot find function Set` | 7 |
| `cannot find module or crate auth`; `cannot find type JsonValidate`, `SharedStore` | 7: `CurrentUser`, [`Valid` and `Service`](#removed-extractors) |
| `Page<..> cannot be sent as JSON` | 7: a struct of your own, or `Pager` |
| `expected i64, found Id<..>` | 8: `id.into_inner()` |
| `no method named unwrap` or `as_ref` on `EmailSender` | 9: `ctx.mailer` is no `Option` |
| `cannot find workers in the crate root`; `method connect_workers is not a member of trait Hooks` | 10, 11 |
| `column .. is Id<..> and NOT NULL; it cannot take i64` | 7 |
| `lifetime parameters or bounds on associated function .. do not match the trait declaration` (E0195) | 10 for a task, 11 for `Hooks` |
| `not all trait items implemented, missing: migrations`; `method register_tasks is not a member of trait Hooks` | 11 |
| `cannot move out of dereference of AppContext` (E0507) | 11: clone the field |
| `cannot find function seed`; `unresolved import serial_test`; `fixture is not a hash` | 12 |
| `Run<..> is not a future` at `app.scope` | 12: `app.scope(async { .. })` |
| `Orm(UnimportedMigrations { .. })` in a test | 12: delete the old test database |
| the same at boot or from a `db` command | 13 |
| `cannot decode User.pid: invalid utf-8 sequence` | 3 |
| `can't be blank` for a column with a database default | 4: `#[column(default)]` |
| `the statement returned no column of that name` from `raw::query::<Post>(..)` | 5: select every column of the struct |

`skills/loco/errors.md` has the fix for each one.

## Production writes need `--write`

In production, these now exit with status 3 unless given `--write`: `cargo loco db` commands that change the database, `jobs` commands that change the queue, `credentials edit`, `task <name>`, `runner`, `scheduler --config <file>` and `cargo playground` (`cargo playground -- --write`). Commands that only read, such as `db status` or `doctor`, start the app read-only there, and exit with status 3 when `Hooks::after_context` writes something. Change your deploy scripts, cron entries and CI:

- Add `--write`, including in `bin/docker-entrypoint` (`db prepare --write`).
- Set `LOCO_ACTOR` to the name of whoever or whatever runs the command. Without it the command exits with status 3 too. The scheduler and the generated entrypoint set their own.
- Let the command write `log/audit.jsonl`, or name another file in `LOCO_AUDIT_LOG`: a command that cannot be recorded does not run. This includes tasks and shell jobs the scheduler runs. To run a schedule from a file of its own without `--write`, name it in `SCHEDULER_CONFIG`. In a `Dockerfile` whose app does not run as root, create the folder:

```dockerfile
RUN mkdir -p storage log && chown app:app storage log
```

The rule goes by the database too: `cargo loco -e development db rollback` against a production database is refused in the same way. `db migrate` in production marks the database as one of production, in the table `ar_internal_metadata`. A database from 1.x has no mark until then, so do this step with `LOCO_ENV=production`, and before anybody points another environment at it. If you restore a copy of production for development, run `DISABLE_DATABASE_ENVIRONMENT_CHECK=1 cargo loco db migrate` on the copy once.

Mount a volume on `log/` if the file is to outlive the container. See [Run a write command in production](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production).

`console` and `eval` without `--write` now also refuse requests other than `GET`, `HEAD` and `OPTIONS`, and SQL functions that act outside the transaction. See [Use the console](/docs/how-to/use-the-console#what-a-read-only-session-does).

`cargo loco app update` compares your app's config, `bin/`, CI and tooling files with what `loco new` writes now, and asks about each difference, which it shows first. `--pretend` only reports.

## Jobs of dead workers come back, and jobs follow transactions

**Jobs of a killed worker are run again.** Nothing has to be configured any more. A job may therefore run twice, so check that a second run does no harm. See [when a worker dies](/docs/how-to/choose-queue-backend#when-a-worker-dies). Jobs that were already stuck in `processing` when you upgraded do not say which process had them, and are left alone: once every old worker has stopped and before you start one of 2.0, run `cargo loco jobs requeue` (with `--write` in production). It also takes the jobs that a live worker is running, and those then run twice. If workers of 2.0 are already up, stop them first, or add `--from-age` with more minutes than your longest job takes. If you had set `queue.reaper` for this alone, you can remove it.

**Finished jobs on Redis expire**: completed and cancelled ones after a day, failed ones after 180 days. 1.x kept them until you ran `jobs tidy` or `purge`. The first worker of 2.0 also has the ones 1.x left expire, counted from when they finished, and deletes those that are older. To keep them, set `queue.retention` before you upgrade; `null` keeps a status forever. See [automatic cleanup](/docs/how-to/choose-queue-backend#automatic-cleanup-retention). The Redis queue needs Redis 5 or later.

**A stopping worker waits 25 seconds for its jobs**, where it used to wait without limit. Jobs still running then go back to the queue. The limit is the top-level `shutdown_timeout`, which also holds for requests. `docker stop` waits only 10 seconds, so raise that time or lower the setting. See [stopping a worker](/docs/how-to/choose-queue-backend#stopping-a-worker).

**`BackgroundAsync` runs a limited number of jobs at once**: five for each processor, where it used to start every job right away. The others wait for their turn. A job that never ends, such as a loop that listens to something, holds its place for good, and one that waits for another job can wait forever once the places are taken. Set `workers.max_concurrent_jobs` to raise the limit.

**`perform_later` inside `transaction(..)` waits for the commit**, and a rollback drops the job. Code that queued a job in a transaction and waited for its result before the commit now waits forever; queue it before or after the block. See [inside a transaction](/docs/how-to/add-worker#inside-a-transaction).

**The queue table gets new columns** and a second table for the worker processes. `cargo loco db migrate`, the first enqueue or the first worker adds them. An old worker does not touch the jobs of a new one: a waiting job is stored as `ready` and a running one as `running`, where 1.x wrote `queued` and `processing`, and on Redis under `ready:<queue>` and `running:<queue>`. 2.0 still runs the jobs 1.x left, and `cargo loco jobs` shows both as `queued` and `processing`. Change SQL or a dashboard of your own that reads these values. The jobs of an old worker are not recovered if it is killed; run `cargo loco jobs requeue` for them once no old worker is left, and before one of 2.0 starts. `cargo loco jobs retry` of 2.0 stores a job where only 2.0 finds it, so retry a job that only 1.x knows with the 1.x app.

`PgQueue`, `SqliteQueue` and the queue config structs have new fields; build the queues with `create_provider`. A `QueueProvider` of your own needs no change: jobs queued in a transaction reach it after the commit. Implement `prepare` to give them their ids beforehand.

## Commands that empty a database check whose it is

`cargo loco db drop`, `reset`, `truncate`, `seed --reset` and `schema load` refuse a database that was last migrated in another environment, a production database, and one that has migrations but does not say where it belongs. `cargo loco db migrate` records the environment, in the table `ar_internal_metadata`; run it once on a database that lacks it. `cargo loco db migrations import` records it too. A start or a test run whose config says `dangerously_truncate` or `dangerously_recreate` refuses the same databases, so `cargo loco test` with a production `DATABASE_URL` empties nothing. Where a script has to empty a production database, set `DISABLE_DATABASE_ENVIRONMENT_CHECK=1` for that command.

## Rules on associations and shared tables

- `size(min = 1)` and `presence` on a `has_many` are checked when the owner is created and updated. Create the owner and its children together, in a [`Graph`](/docs/how-to/model-associations).
- `uniqueness` on a type of a shared table (`sti(..)`) looks among the rows of that type, unless its base model has the same rule: then it looks among all of the base's. `uniqueness(within = Model)` says otherwise.
- `post.assoc(Post::comments)` of a strict-loading record is refused where it would load the comments. Preload them with `with(..)`.

## Values that cannot be stored are refused

A write whose value would come back changed now fails with `Error::UnstorableValue`, before anything is sent. On SQLite that includes decimals with more digits than it holds exactly: keep those as text, or as an integer number of cents. A `decimal(p, s)` field is rounded to its scale on assignment, as in Rails.

## Associations with a scope keep the rows outside it

`clear`, `replace`, `set_ids` and `delete_all` on an association with a scope take out only the rows the association reads, and so does `dependent` when the owner is destroyed. Rows outside the scope stay, with their join rows and foreign keys. If destroying an owner has to remove all of its rows, put `dependent` on an association without a scope, or an `ON DELETE CASCADE` on the foreign key.

## `pluck` joins what the query includes

`Post::query().includes(Post::comments).pluck(Post::title)` answers a title for each comment, and one for a post without comments, as Rails does. It answered one for each post. For one row per post, leave out the `includes`, or write `preload(..)` or `select(..)`. `sum`, `average`, `minimum` and `maximum` join in the same way: a sum adds a post once for each comment.

## Filtered values are hidden in `{:?}` too

The `Debug` output of a model shows `[FILTERED]` for the columns that `logger.filter_parameters` names, `email`, `token` and `passw` among them by default, as `inspect` does in Rails. A snapshot test that prints a whole record changes: compare the fields it is about, or give the model `#[model(filter_attributes = [])]`.

## Hosts, log filtering and the starter's sign-in

**Production refuses unknown hosts.** Without `server.hosts`, an app in production now answers only for the host in `server.host`; any other `Host` gets `403` (the health checks excepted). If the app is reached by more than one name, list them:

```yaml
server:
  hosts: [example.com, www.example.com]
```

`hosts: ["*"]` turns the check off, and the app logs a warning at start. Without a list, `server.host` has to be a public host: production does not start with `hosts: []`, nor with no list (or a blank `hosts:`) and a `server.host` such as `http://localhost`.

**Development refuses unknown hosts too**, as Rails does. Without `server.hosts` it answers for `localhost`, names under `.localhost` and `.test`, every IP address, and the host in `server.host`. If you open the app by a container's name, through a tunnel or in a cloud IDE, you get a `403` page with the line to write in `config/development.yaml`:

```yaml
server:
  hosts: [".localhost", ".test", "0.0.0.0/0", "::/0", web]
```

A list replaces the defaults, so this one repeats them. When the name changes each time, write `hosts: ["*"]`. The test environment and environments of your own accept any host until you set a list.

**Every response has Rails' default security headers.** `X-Frame-Options: SAMEORIGIN`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: strict-origin-when-cross-origin`, `X-Permitted-Cross-Domain-Policies: none` and `X-XSS-Protection: 0` are sent in every environment. The one answer without them is the plain `403` for a host the app does not serve (`server.hosts`), as in Rails. If other sites embed your pages in a frame, change that one header:

```yaml
server:
  middlewares:
    secure_headers:
      preset: rails
      overrides:
        X-Frame-Options: ALLOWALL
```

HSTS and a Content-Security-Policy are not among them, as in Rails. The `config/production.yaml` of a new app sends HSTS; [Deploy](/docs/how-to/deploy#security-headers) has the lines to add to yours, and those for a policy.

`secure_headers: { enable: false }` sends none. A block without `enable` used to be off and is now on, with the `github` preset unless it names another.

**Cross-site posts are refused in an app with `auth.session`.** `forgery_protection` is on there without being configured, and a `forgery_protection` block is on unless it says `enable: false`. Webhooks and scripts are not affected, as they send no browser headers. If a front end on another origin posts to the app, list it in [`trusted_origins`](/docs/how-to/forgery-protection#2-exempt-what-is-not-a-browser-form). An `exempt` entry that is empty, is only `/`, or does not start with `/` is refused, and the app does not start.

**Route mistakes stop the boot.** A `.constraint(..)` on a parameter the path does not have, and a handler whose `Path<..>` or `Record<..>` the path cannot fill, were a warning or a `500` per request.

**A request goes on to the next route that matches.** The most specific path still wins. When it has no route for the verb, 1.x answered `405`; now the next route that matches runs, as in Rails: with `POST /v/search` and `GET /v/{id}`, `GET /v/search` shows `search`. `cargo loco routes` warns about two routes that Rails would try in the other order.

**`/posts/` answers as `/posts`.** If you merge your own axum route `/posts/` beside a drawn `/posts`, remove it: axum refuses the two together. `\d`, `\w` and `\s` in constraints match ASCII only.

**A multipart form over the body limit is a `413`.** `?` on `next_field()` and `bytes()` now works and keeps the status; drop a `.map_err(|e| Error::BadRequest(..))`, which turns it into a `400`.

**A missing static file is a `404`.** The `static` middleware sent its `fallback` page with `200`. An `index.html` fallback still answers `200` for paths without a file extension.

## Unknown keys and unsafe secrets stop the app

**An unknown configuration key is an error.** Before, a typo such as `forgery_protecton:` was ignored and left the protection off. Now the config does not load, in any environment:

```text
unknown key `server.middlewares.forgery_protecton`: did you mean `forgery_protection`? Valid keys: ...
```

Only what the app owns is free-form: `settings:`, the blocks of its own initializers, and maps whose names you choose, such as job names or HTTP headers. A key that needs a cargo feature the app does not enable is refused too, and the error names the feature; so is `auth.session.store: redis` without the `redis` feature. Among the names you choose, a name that looks like a known security header (`X-Frame-Option`, `Strict-Transport-Policy`) or a misspelled OAuth parameter (`promt`) is refused, and an OAuth provider that is not `github` or `google` needs a `strategy`.

**Production does not start with a secret that is not secret.** That is a missing, empty or short (under 32 characters) `auth.session.secret` or `auth.jwt.secret`, a common placeholder such as `changeme` or `TODO`, Loco's development secret, or a secret that `config/development.yaml` or `config/test.yaml` holds. A JWT secret that is not valid base64 is refused too, because no sign-in works with it; `openssl rand -base64 64`, which older docs named, prints two lines and so makes such a secret. Generate each with `openssl rand -hex 64` and set it from the environment. A webhook secret, an OAuth `client_secret` or `notifications.webhook.secret` that is a placeholder is refused as well. Changing the session secret signs everyone out, and changing the JWT secret ends the tokens that are in use.

An app that only uses JWT needs the session secret as well:

```yaml
auth:
  session:
    secret: <%= get_env(name="SESSION_SECRET") %>
```

`cargo loco doctor --environment production` reports all of these, and exits with an error.

**CORS has no default origin.** `cors: { enable: true }` without `allow_origins` allowed every site. It is now an error. List the origins, or write `allow_origins: ["*"]`.

**`config show` and `doctor --config` hide more.** Every value under `settings:` that came from an environment variable or a credential prints as `[secret]`. So does any other text from a variable, unless it is a setting known to be plain, such as `host`, `level` or `bucket`. Errors about the config no longer quote such values either.

**Production's request line has no SQL.** At level `info` outside development and tests, the line has the count and time of the statements, `queries` and `db_ms`, and no `sql` with their text and bound values. To log the statements there too, set `logger.level: debug` or start the app with `RUST_LOG=info,loco_rs::sql=debug`.

**A failed request is one log line.** With `format: json` or `rails`, neither a `4xx` nor a `5xx` writes a `controller_error` event any more, nor `server_panic` or tower-http's `response failed`. The reason is in the line of the request: `error` for a `4xx`, at level `info`; `error`, `error_details`, `error_causes`, `error_source` and `error_sql` for a `5xx`, at level `error`. An alert that counts `controller_error` must look at `status` in the lines whose `event` is `request` instead. `compact` and `pretty` logs keep the events.

**No banner in a JSON log.** With `format: json`, `start` writes `listening on http://..` and `worker is online` as log lines (target `loco_rs::cli`) in place of the banner, and `db prepare`, `db migrate` and the other `db` commands that change a database write their progress the same way. A script that looks for the banner or for a plain `== .. migrated` line must read `fields.message` instead.

**Log lines are filtered.** A value whose name contains `passw`, `email`, `secret`, `token`, `_key`, `crypt`, `salt`, `certificate`, `otp`, `ssn`, `cvv`, `cvc`, `card_number` or `apikey` is now written as `[FILTERED]`. To change the list, set `logger.filter_parameters`; it replaces the default. The list also applies to panic text, database errors and `cargo loco jobs`. Strings and numbers written into raw SQL are `[FILTERED]` too, and the `sqlx::query` target logs nothing any more, slow statements included; the `loco_orm::sql` lines take its place. See [Filter secrets out of the log](/docs/how-to/configure-logging#5-filter-secrets-out-of-the-log).

**A reset link is not queued.** A mail sent with `deliver_later` is queued as rendered text, link included. The generated authentication now queues `PasswordResetJob` with the address, and the token is made when the job runs. An app generated earlier keeps its code; to change it, copy the job from [Send an email](/docs/how-to/send-email#a-mail-with-a-secret-in-it).

**New apps get a different sign-in.** `loco new` now writes the output of `cargo loco generate authentication` (`User` and `Session` models, `/api/session` and `/api/passwords`, or HTML forms) in place of the `/api/auth/*` starter. An existing app keeps its own code and needs no change. Do not run the generator over it: it stops when the app has a `User` model.

## Background work is a `Job`

`BackgroundWorker`, `Hooks::connect_workers` and `cargo loco generate worker` are gone. Before:

```rust no-syntax-check="code for Loco 1.x"
pub struct DownloadWorker { pub ctx: AppContext }

#[async_trait]
impl BackgroundWorker<DownloadArgs> for DownloadWorker {
    fn build(ctx: &AppContext) -> Self { Self { ctx: ctx.clone() } }
    async fn perform(&self, args: DownloadArgs) -> Result<()> { /* .. */ }
}

// src/app.rs
async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
    queue.register(DownloadWorker::build(ctx)).await?;
    Ok(())
}

DownloadWorker::perform_later(&ctx, args).await?;
```

After (`cargo loco generate job download` writes and registers it):

```rust no-syntax-check="methods shown outside their impl block"
pub struct DownloadJob;

impl Job for DownloadJob {
    type Args = Json<DownloadArgs>; // or a model, queued as its id

    fn job_name() -> &'static str { "DownloadWorker" } // see below

    async fn perform(ctx: &AppContext, Json(args): Json<DownloadArgs>) -> Result<()> { /* .. */ }
}

// src/app.rs
fn jobs(jobs: &mut Jobs) {
    jobs.register::<DownloadJob>();
}

DownloadJob::perform_later(&ctx, &Json(args)).await?;
```

| Before | After |
|---|---|
| `perform_later_with_priority(&ctx, args, Some(50))` | `set().priority(50).perform_later(&ctx, &args)` |
| `perform_later_unique(&ctx, args, key)` | `set().unique(key)` |
| `perform_all_later_with_priority(&ctx, jobs)` | `set().priority_by(..).perform_all_later(&ctx, &args)` |
| `queue() -> Option<String>`, `tags() -> Vec<String>` | `queue() -> Option<&'static str>`, `tags() -> &'static [&'static str]` |

**Jobs already in the queue** carry the name of the worker that queued them. They still run if a registered job has that name, so return the old one from `job_name()` until the queue is empty, and keep the argument fields. A job whose name nobody registered, or whose arguments no longer decode, is marked failed with the reason in its last error; fix the job and run `cargo loco jobs retry`.

## Seed files moved to `db/seeds`

| Before | After |
|---|---|
| `src/fixtures/users.yaml` | `db/seeds/users.yaml` |

Run `mkdir -p db && git mv src/fixtures db/seeds`. While YAML files are left in `src/fixtures`, `cargo loco db seed` fails and names the new folder. Test data goes to `tests/fixtures/` ([step 12](#step-12-tests-and-fixtures)).

## Removed extractors

| Before | After |
|---|---|
| `JsonValidate<T>`, `JsonValidateWithMessage<T>` | `Valid<Json<T>>` |
| `FormValidate<T>`, `FormValidateWithMessage<T>` | `Valid<Form<T>>` |
| `QueryValidate<T>`, `QueryValidateWithMessage<T>` | `Valid<Query<T>>` |
| `SharedStore(svc): SharedStore<T>` in a handler | `Service(svc): Service<T>` |
| `extract_jwt_from_request_parts`, `extract_token`, `extract_token_from_header`, `extract_token_from_cookie`, `extract_token_from_query` in an extractor of your own | `MaybeCurrentUser<T>` |
| `auth::get_jwt_from_config(ctx)` | `ctx.config.auth.as_ref().and_then(\|auth\| auth.jwt.as_ref())` |

`Valid` always names the failing fields; the variants without `WithMessage` answered a bare `400`. `ctx.shared_store` is unchanged.

## Migrating from SeaORM to loco-orm

Loco no longer depends on SeaORM, `sea-orm-migration` or sea-query. Its only
ORM is **loco-orm**, re-exported as `loco_rs::orm` (`pub use loco_orm as orm`)
and globbed into `loco_rs::prelude`. `AppContext::db` is a `loco_rs::orm::Db`
instead of a `DatabaseConnection`, and `MultiDb::get("<name>")` returns a `&Db`
for the same reason. The `sqlite` and `postgres` features
turn the database on; `with-db` and `orm` do nothing by themselves and are
removed in 3.0.

The full guide to the ORM lives in the Loco repository under
`loco-orm/docs/guide/`, and `examples/orm_saas/src/models/` is a worked example
of every model shape below.

### Entities are gone: the `#[model]` struct is the model

There is no `src/models/_entities/` and no `cargo loco db entities`. For each
`_entities/<name>.rs` + `models/<name>.rs` pair, write one struct in
`src/models/<name>.rs`:

```rust
use super::user::User;
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    #[validate(presence)]
    pub title: String,
    pub content: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

- Fields are the columns; the primary key is `Id<Self>`; `created_at` /
  `updated_at` are `Timestamp`.
- Relations are `#[belongs_to(..)]` / `#[has_many(..)]` on the struct, not a
  `Relation` enum plus `Related` impls.
- Validations are `#[validate(..)]` on the fields, not a `Validator` struct and
  an `ActiveModelBehavior::before_save`.
- Methods you had on `impl Model` and `impl ActiveModel` both move to
  `impl Post`. Delete `_entities/`.

### Migrations move to `src/migrations/` and use the Schema DSL

The separate `migration/` crate is gone. Drop it from the workspace and from
your dependencies, along with `sea-orm` and `sea-orm-migration`.

1. Port each `migration/src/m*.rs` to `src/migrations/m*.rs`, written with the
   [Schema DSL](/docs/reference/schema-dsl) (`use loco_rs::orm::migrate::prelude::*;`,
   `impl Change for Migration { fn change(&self, s: &mut Schema) { .. } }`).
   `table_auto_tz`, `pk_auto`, `string_null` and the other
   `sea_orm_migration` helpers become `s.create_table(..)` with `t.id()`,
   `t.string(..).null()` and so on. The timestamps are the two lines of
   [step 2](#step-2-migrations), not `t.timestamps()`.
2. List them in `src/migrations/mod.rs`:

   ```rust no-syntax-check="declares the files of the migrations"
   loco_rs::orm::migrations!(crate = loco_rs::orm;
       m20220101_000001_users,
       // inject-above (do not remove this comment)
   );
   ```

3. Implement the new hook in `src/app.rs` (without it no migration runs), and
   drop the `Migrator` type parameter everywhere:

   ```rust
   fn migrations() -> loco_rs::orm::migrate::Migrations {
       crate::migrations::all()
   }
   ```

   - `create_app::<Self, Migrator>` → `create_app::<Self>`
   - `cli::main::<App, Migrator>()` → `cli::main::<App>()` in `src/bin/main.rs`

   Optional, for faster rebuilds: name `cli::main` in the library, so that a change to
   the app only links the binary. This is what `loco new` writes:

   ```rust no-syntax-check="two files"
   // src/app.rs
   pub fn main() -> loco_rs::cli::Main {
       Box::pin(loco_rs::cli::main::<App>())
   }
   ```

   ```rust
   // src/bin/main.rs
   #[tokio::main]
   async fn main() -> loco_rs::Result<()> {
       myapp::app::main().await
   }
   ```

4. **Existing databases.** SeaORM recorded applied versions in
   `seaql_migrations`; loco-orm records them in `schema_migrations`. Run
   `cargo loco db migrations import` to carry them over
   ([step 13](#step-13-carry-the-migration-records-over)).

`Hooks::truncate`, `Hooks::seed` and `tasks` (was
`register_tasks`) now have defaults, so delete bodies that did nothing. `db seed --dump-tables` is
gone: `db seed --dump` calls `Hooks::dump`, which you override.

### Query API mapping

Everything on the right comes with `loco_rs::prelude::*`. `Option` results take `.required()`
where `ok_or(ModelError::EntityNotFound)` stood.

**Reading**

| SeaORM | loco-orm |
|---|---|
| `posts::Entity::find()` | `Post::query()` (a `ModelQuery<Post>`) |
| `.filter(posts::Column::Title.eq(v))` | `Post::filter(Post::title.eq(v))`, the short form of `Post::query().filter(..)` |
| `.one(db)`, `.all(db)` | `.first()` (returns `Option`), `.all()` |
| `Entity::find().filter(c).one(db)` | `Post::find_by(c)` |
| `Entity::find_by_id(id).one(db)` | `Post::find_by(Post::id.eq(id))`; `Post::find(id)` is `orm::Error::NotFound` when missing |
| `Column::Views.gte(v)`, `.lte(v)`, `.is_in(vs)`, `.is_not_in(vs)`, `.in_subquery(q)` | `Post::views.ge(v)`, `.le(v)`, `.in_list(vs)`, `.not_in_list(vs)`, `.in_query(q)` |
| `eq`, `ne`, `gt`, `lt`, `between`, `like`, `ilike`, `is_null`, `is_not_null` | the same; `.not_between(a, b)` is `!Post::views.between(a, b)` |
| `contains`, `starts_with`, `ends_with` | the same names, but on SQLite they now tell upper from lower case, and `%` in the value is no wildcard; `ilike("%a%")` ignores case |
| `Condition::all().add(a).add(b)`, `Condition::any()`, `.not()` | `a & b`, `a \| b`, `!a`, or `Cond::all_of([..])`, `Cond::any_of([..])` |
| `.apply_if(v, ..)`, `.add_option(..)` | `.filter(v.map(\|v\| Post::views.eq(v)))`: `None` adds nothing |
| `.order_by_asc(C)`, `.order_by_desc(C)`, `.order_by(C, Order::Desc)` | `.order(Post::created_at)`, `.order(Post::created_at.desc())`; `.asc().nulls_last()` |
| `.limit(n)`, `.offset(n)`, `.distinct()`, `.having(c)`, `.group_by(C)` | the same, but `.group(Post::user_id)`, with `having` after it and before `select` |
| several columns in one of these | a tuple: `.order((Post::user_id, Post::id.desc()))`, `.group((Post::user_id, Post::title))`, and `.update((Post::title, Post::views))` of an upsert |
| `.select_only().column(C).into_tuple()` | `.select(Post::title)`, `.select((Post::id, Post::title))`; `.ids()` for the keys |
| `C.sum()`, `.max()`, `.count()`, `Func::..`, `Expr::cust(..)` | `sql::sum(Post::views)`, `sql::max(..)`, `sql::count_of(Post::id)`, `sql::lower(..)`; `sql::count()` is `COUNT(*)`, which counts 1 for a row that a left join found no match for; `raw::condition("..").bind(v)` |
| `DerivePartialModel` + `.into_partial_model()` | `#[projection(Post, crate = loco_rs::orm)]` + `.select_as::<PostLine>()` |
| `.count(db)` (`PaginatorTrait`), `.exists(db)` | `.count()`, `.exists()` |
| `.paginate(db, per_page).fetch_page(n)` | `.paginate(n + 1, per_page)` → `orm::Page<T>`: pages start at 1, not 0 |
| `.cursor_by(C).after(v).first(n)` | `.keyset(&Keyset::by((Post::id.asc(),))).after((v,)).limit(n)` |
| `.stream(db)` | `.stream()`, then `rows.next().await?`; `.find_each(async \|post\| ..)` reads in batches |
| `.lock_exclusive()`, `.lock_shared()` | `.lock()`, `.for_share()` |

**Relations**

| SeaORM | loco-orm |
|---|---|
| `Relation`, `impl Related`, `impl Linked` | `#[belongs_to(user: User)]`, `#[has_many(posts: Post)]`, `#[has_many(tags: Tag, through = taggings)]` |
| `.join(JoinType::InnerJoin, Relation::Users.def())`, `LeftJoin` | `.joins(Post::user)`, `.left_joins(Post::user)`; `.join_on::<User, _, _>(User::id.eq(Post::user_id))` |
| `m.find_related(users::Entity).one(db)` | `post.related(Post::user).first()` |
| `.find_also_related(..)`, `.find_with_related(..)` | `.includes(Post::user)` on the query, then `post.user()` |
| `rows.load_one(..)`, `rows.load_many(..)` | `.includes(..)`, or `Post::query().includes(Post::user).preload_onto(rows)` |

**Writing**

| SeaORM | loco-orm |
|---|---|
| `posts::ActiveModel { title: Set(t), ..Default::default() }.insert(db)` | `Post::new().set(Post::title, t).create()`; a column you leave out is `NotSet` |
| `let mut am = m.into_active_model(); am.title = Set(t); am.update(db)` | `m.change().set(Post::title, t).update()`, which writes only what changed |
| `am.save(db)` | `.create()` or `.update()`, whichever it is |
| `am.set_from_json(..)`, `from_json(..)`, `DeriveIntoActiveModel` | read a struct of your own with serde and `.set(..)` each field |
| `is_changed()`, `reset(C)`, `set_if_not_equals` | on `m.change()`: `.has_changes_to_save()`, `.will_change(Post::title)`; an equal value is never a change |
| `try_into_model()` | not needed: `create` and `update` return the `Post` |
| `m.delete(db)`, `Entity::delete_by_id(id)`, `delete_many().filter(c).exec(db)` | `m.destroy()`, `Post::filter(Post::id.eq(id)).delete_all()`, `Post::filter(c).delete_all()` |
| `update_many().col_expr(C, Expr::col(C).add(1)).filter(c).exec(db)` | `Post::filter(c).change().set(Post::views, Post::views + 1).update_all()`, which returns the number of rows |
| `Entity::insert(am).exec_without_returning(db)` | `Post::new().set(..).insert()` |
| `Entity::insert_many(ams).exec(db)` | `Post::insert_all(rows).run()`, or `.returning()` for the records |
| `.on_conflict(OnConflict::column(C).update_columns([..]))`, `do_nothing()` | `Post::upsert(row).on_conflict(Post::slug).update(Post::title).run()`, `.ignore()`; `upsert_all(rows)` for many |

**Connection, raw SQL and types**

| SeaORM | loco-orm |
|---|---|
| `db.transaction(\|txn\| Box::pin(async move { .. }))` | `transaction(async \|_tx\| { .. })`, or `db.transaction(..)` for another database |
| `db.begin_with_config(..)` | `transaction_with(TxOptions::new().isolation(..), async \|_tx\| { .. })` |
| `DatabaseConnection`, `DatabaseTransaction`, `C: ConnectionTrait` in a signature | drop it; a function for another database takes `db: &Db` |
| `db.query_all(Statement::from_sql_and_values(..))`, `find_by_statement`, `from_raw_sql` | `raw::query::<T>("SELECT ..").portable().bind(v).all()`; `T` is a tuple, a model or a `Row` |
| `db.execute(..)`, `execute_unprepared(..)` | `raw::execute("UPDATE ..").portable().bind(v).run()` |
| `FromQueryResult` | `#[derive(Row)]` with `#[row(crate = loco_rs::orm)]` |
| `db.get_database_backend()` | `db.dialect()`, an `orm::Dialect` |
| `DbErr`, `ModelError::DbErr(e)` | `orm::Error`, `ModelError::Orm(e)` (boxed) |
| `DbErr::RecordNotFound(_)`, `err.sql_err()` | `orm::Error::NotFound { .. }`, `UniqueViolation(_)`, `ForeignKeyViolation(_)` |
| `DateTimeWithTimeZone`, `Local::now().into()` | `Timestamp`, `Utc::now()` |
| `DeriveActiveEnum` | `#[db_enum(..)]` ([Step 4](#step-4-models)) |
| `FromJsonQueryResult` | a field of type `orm::Json<Options>`; `Json` of the prelude is the response type |
| `ActiveModelBehavior` | `#[column(generate = ..)]`, `#[validate(..)]` and [callbacks](/docs/how-to/model-validations-callbacks) |
| `MockDatabase` | `boot_test::<App>()` with a test database |

**Loco's own**

| 1.x | 2.0 |
|---|---|
| `query::condition().eq(C, v).build()` (`ConditionBuilder`), `query::with(..)` | the operators above, combined with `&`, `\|` and `!` |
| `date_range(C).from(&a).to(&b).build()` | `Post::created_at.between(a, b)`; with only one end, `.gt(a)` or `.lt(b)` |
| `query::paginate`, `query::fetch_page`, `PageResponse` | `.paginate(page, page_size)`, `orm::Page` ([Query DSL & pagination](/docs/reference/query-pagination)) |
| `query::PaginationQuery` | `PaginationQuery` |
| `SortDirection` | match on the parameter and call `.asc()` or `.desc()` |
| `TenantEntity` | `TenantModel`; the `multi-tenancy` feature is no longer needed |
| `am.set_tenant(id)?.insert(db)` | `Post::query().in_tenant(id).create(row)`; `ModelError::TenantMismatch` is gone |

Other API changes that come with it:

- **`Authenticable`** is gone: implement `SessionUser` and take
  `CurrentUser<User>` ([Step 5](#step-5-queries)).
- **Errors**: `Error::DB(DbErr)` becomes `Error::Orm(..)`. `NotFound` answers
  404, `UniqueViolation` / `Stale` 409, `Validation` / `Aborted` 422, a value that cannot be
  stored 400, a full password queue 503, nearly all the rest 500. `ModelError` converts
  `NotFound` → `EntityNotFound`, `UniqueViolation` → `EntityAlreadyExists`,
  and validation errors → `Validation`.
- **Tests**: use `boot_test::<App>()` instead of hand-written truncate/seed, and
  `app.scope(async { Post::count().await })` instead of SeaORM assertions.

### `sea-orm-cli` is no longer needed

`cargo loco db entities` no longer exists, so you can uninstall `sea-orm-cli`
and drop it from CI. `cargo loco doctor` no longer checks for it. The
database commands are `cargo loco db create | migrate | rollback | redo |
reset | status | truncate | seed | schema | migrations import` (see the [CLI reference](/docs/reference/cli)).

## Upgrade from 1.0.x to 1.1

1.1 moves the template engine to **Tera 2** and changes configuration files to
use YAML-safe `<%= ... %>` delimiters.

Most apps need **one line changed** — see below. Nothing here requires
rewriting your templates unless they use `{% macro %}`, `{% import %}`, or
`v.0` array access, none of which Loco's own generated templates use.

### The fast path: hand this to a coding agent

Paste the following into Claude Code (or any coding agent) with your project
open. It is the whole 1.0 → 1.1 change surface, written to be acted on. The
sections after it are the same changes explained for humans.

````text
You are upgrading a Rust web application from Loco 1.0.x to Loco 1.1.

Work through the checklist below in order. For each item: search the codebase
for the pattern, apply the change only where it actually appears, and tell me
what you changed or that the item did not apply. Do not change anything that
is not listed here. When you are done, run `cargo check`, then `cargo loco
doctor`, then the test suite.

1. Cargo.toml — REQUIRED for every app.
   Set `loco-rs` to "1.1".
   If `fluent-templates` appears, set it to:
       fluent-templates = { version = "0.15", features = ["tera"] }
   Version 0.13 pins Tera 1 and will not compile against Loco 1.1. For most
   apps this is the ONLY change needed.

2. Custom Tera filters and functions (Rust code).
   Look for `register_filter`, `register_function` and `register_tester`,
   usually in src/initializers/view_engine.rs or an `after_routes` hook.
   Tera 2 changed the signatures:
       // Tera 1
       fn f(value: &serde_json::Value, args: &HashMap<String, serde_json::Value>)
           -> tera::Result<serde_json::Value>
       // Tera 2
       fn f(value: &tera::Value, kwargs: tera::Kwargs, _: &tera::State)
           -> tera::TeraResult<tera::Value>
   Read named arguments with kwargs.get::<T>("name")? for optional ones and
   kwargs.must_get::<T>("name")? for required ones.
   `&State` cannot be constructed outside the engine, so a filter can no
   longer be unit-tested by calling it. Move the logic into a plain function
   and make the filter a thin wrapper over it, so that function stays testable.
   Do NOT touch `tera.register_function("t", FluentLoader::new(...))`. That
   keeps working unchanged.

3. View and mailer templates (assets/views/**, assets/mailers/**).
   Three Tera 2 changes. Apply each only where it actually appears:
   a. `{% macro %}` and `{% import %}` were removed in favour of components.
      Templates using them need rewriting.
   b. Array access is `v[0]`, not `v.0`.
   c. An undefined variable is now an ERROR where Tera 1 rendered it empty.
      This catches MAILER templates too, so a mail template referencing an
      optional field that is sometimes absent now fails at send time rather
      than rendering nothing. Add `| default(value="")` to those references.
   Templates that Loco generated do not use (a) or (b).

4. Scaffolded list endpoints — only if you generated a scaffold.
   The JSON envelope changed to the framework's own pagination vocabulary:
       per_page    -> page_size
       total       -> total_items
       total_pages -> NEW field, add it
   The query parameter is `page_size` as well. Update any frontend or API
   client reading those fields. If you have a Loco-generated TypeScript
   frontend, regenerate bindings/ with ts-rs.

5. Traits you implemented yourself — skip if you use only built-in drivers.
   - `QueueProvider` now requires `retry_failed`.
   - `StoreDriver` now requires `list` and `stat`.
   - `StorageStrategy` now requires `list`, `stat` and `exists`.
   Every built-in driver and strategy already implements these.

6. Exhaustive `match` expressions that will stop compiling.
   - `loco_rs::doctor::Resource` is now #[non_exhaustive] and gained a
     `ProductionSafety` variant. It sorts FIRST, so the doctor report's
     display order shifts by one; code sorting or comparing Resource sees it.
   - `loco_gen::DeploymentKind` gained a `Lambda` variant.
   - `loco_gen::Component::Scaffold` and ::Controller gained a required
     `auth: bool` field.
   - `loco_gen::AppInfo` gained a `working_dir` field — pass ".".into().
   The loco_gen items matter only if you drive the generator from code.

7. Function signatures you may be calling directly.
   - `bgworker::pg::get_jobs` now returns loco_rs::Result instead of
     Result<_, sqlx::Error>. Code using `?` in a Loco context is unaffected;
     code matching on sqlx::Error needs updating.
   - views::tera_builtins::filters::number::{number_with_delimiter,
     number_to_human_size, number_to_percentage} take (value, Kwargs, &State).
     Templates are unaffected — only direct Rust calls need updating.
   - `build_with_post_process` now runs BEFORE templates are loaded. The
     closure registers into an empty engine and can no longer inspect loaded
     templates, and anything a template calls must be registered by it.

8. `auth.jwt.location` in config is parsed strictly now.
   It accepts a map, or a list of maps, and nothing else. The documented
   shapes are unchanged, but config that used to slip through an untagged
   fallback is now rejected with an error naming the problem.

9. OPTIONAL, no deadline: config templating delimiters.
   `{{ get_env(...) }}` still renders, with a deprecation warning. The
   YAML-safe form is:
       port: <%= get_env(name="PORT", default="5150") %>
   `{` is a YAML flow-mapping indicator, so the old form was never valid YAML
   at rest and format-on-save would rewrite it into `{ { ... } }` and break
   startup. This is a find-and-replace across config/*.yaml.

Do NOT make production config secrets mandatory. That change applies only to
NEWLY generated apps; an existing app's config files are its own.
````

### The one required change: `fluent-templates`

Generated apps use `fluent-templates` for the i18n `t()` function, and it
pinned Tera 1. Bump it in your `Cargo.toml`:

```toml
fluent-templates = { version = "0.15", features = ["tera"] }
```

For most apps this is the **only** change needed. Your view-engine initializer —
including `tera.register_function("t", FluentLoader::new(arc.clone()))` — keeps
working as-is.

### If you register your own filters or functions

Tera 2 changed the signatures. Filters now receive `(Arg, Kwargs, &State)` over
Tera's own `Value` type, instead of `(&Value, &HashMap<String, Value>)` over
`serde_json::Value`:

```rust no-syntax-check="before/after signature comparison; the bodies are elided `{ ... }`"
// Tera 1
fn my_filter(value: &serde_json::Value, args: &HashMap<String, serde_json::Value>)
    -> tera::Result<serde_json::Value> { ... }

// Tera 2
fn my_filter(value: &tera::Value, kwargs: tera::Kwargs, _: &tera::State)
    -> tera::TeraResult<tera::Value> { ... }
```

Read named arguments with `kwargs.get::<T>("name")?` (optional) or
`kwargs.must_get::<T>("name")?` (required).

Note that `&State` cannot be constructed outside the engine, so filters can no
longer be unit-tested by calling them directly. Keep the formatting logic in a
plain function and make the filter a thin wrapper over it — that function stays
testable.

### If your view templates use macros or dotted array access

Tera 2 removed `{% macro %}` / `{% import %}` in favour of components, requires
`v[0]` instead of `v.0` for array access, and **errors on undefined variables**
rather than rendering them as empty. Templates relying on any of these need
editing. Generated Loco apps do not use these constructs.

### Configuration files: `<%= ... %>`

Config templating moved off Tera's `{{ ... }}` to `<%= ... %>`:

```yaml
port: <%= get_env(name="PORT", default="5150") %>
```

`{` is a YAML flow-mapping indicator, so the old form was never valid YAML at
rest — editors and formatters (prettier, yaml-language-server, format-on-save)
would restructure it into `{ { ... } }` and break startup. `<` is not an
indicator, so the new form is an ordinary string scalar and survives formatting
untouched.

This is **not** a required change: the old `{{ ... }}` form still renders, with
a deprecation warning. Converting is a find-and-replace when you get to it.

## Upgrade from 0.16.x to 1.0

1.0 is a large, intentionally-breaking release — the first stable Loco. Its
headline change is the move to **Sea-ORM 2.0**. This section is assembled per
area; start with the Sea-ORM steps, which affect every app that uses a database.
Cross-check the [1.0.0 CHANGELOG](https://github.com/loco-rs/loco/blob/master/CHANGELOG.md)
for anything specific to APIs you use directly.

### Toolchain: Rust 1.94+

Loco 1.0 uses Sea-ORM 2.0, whose MSRV is **Rust 1.94**. Update your toolchain:

```sh
rustup update
```

### Sea-ORM 2.0

Loco upgraded from Sea-ORM 1.1 to Sea-ORM 2.0. For most apps the migration is
mechanical — bump the pins and the CLI — because Loco's `schema` helpers and the
generated model/migration shapes absorb the API changes for you.

**1. Bump the dependency pins.** In your app `Cargo.toml`:

```toml
# before
sea-orm = { version = "1.1", features = ["sqlx-sqlite", "sqlx-postgres", "runtime-tokio-rustls", "macros"] }
# after
sea-orm = { version = "2.0", features = ["sqlx-sqlite", "sqlx-postgres", "runtime-tokio-rustls", "macros"] }
```

And in your `migration/Cargo.toml`:

```toml
# before
sea-orm-migration = { version = "1.1.0", features = [...] }
# after
sea-orm-migration = { version = "2.0", features = [...] }
```

If you depend on `sqlx` directly, bump it to `0.9`.

**2. Update the Sea-ORM CLI** (used by `cargo loco db entities`) to 2.0:

```sh
cargo install sea-orm-cli --version '^2.0'
```

`cargo loco doctor` will now flag a Sea-ORM or Sea-ORM CLI older than `2.0.0-rc`
(`src/doctor.rs:39,52`) — any 2.0 release candidate satisfies the check, so bump
to a 2.0 stable yourself rather than waiting for doctor to tell you.

**3. Regenerate entities (recommended).** Run `cargo loco db entities` so your
`src/models/_entities/` are produced by the 2.0 codegen.

**4. Hand-written queries / migrations.** If you wrote custom raw SQL or custom
migrations, apply these Sea-ORM 2.0 changes (the same ones Loco itself made):

- Raw-`Statement` calls gain a `_raw` suffix. `db.execute(stmt)` →
  `db.execute_raw(stmt)`; `db.query_one(stmt)` / `db.query_all(stmt)` →
  `query_one_raw` / `query_all_raw`. SeaQuery statements (e.g. from
  `Entity::find().into_query()`) are now passed **by reference** and need no
  manual `.build(...)`: `db.query_all(&select)`.
- `sqlx` 0.9 requires runtime-built SQL strings to be wrapped in
  `AssertSqlSafe(...)`: `sqlx::query(AssertSqlSafe(format!(...)))`.
- Bring `ExprTrait` into scope for expression methods: `use sea_orm::ExprTrait;`.
  Replace `Alias::new("col")` with the bare string `"col"`.
- Unsupported-backend branches should return `DbErr::BackendNotSupported { .. }`
  rather than panic; Sea-ORM 2.0 removed the internal panics (a new `DbErr`
  variant carries the case). If you `match` on `DbErr` exhaustively, add the arm.
- `insert_many` no longer needs `.on_empty_do_nothing()`, and
  `exec_with_returning_many` is now `exec_with_returning`.

**5. Note on Postgres auto-increment.** Sea-ORM 2.0 emits
`GENERATED BY DEFAULT AS IDENTITY` instead of `SERIAL` for new
`auto_increment()` columns. Existing tables are unaffected; only newly generated
migrations differ. See the Sea-ORM 2.0 migration guide for the
`option-postgres-use-serial` escape hatch if you need the old behavior.

For the full upstream detail see the
[Sea-ORM 2.0 migration guide](https://www.sea-ql.org/blog/2026-01-12-sea-orm-2.0/).

### Generated code now uses 64-bit primary keys

Newly **generated** models and scaffolds now use `i64` (BIGINT) primary keys and
foreign keys, and the `int`/`unsigned` field types generate 64-bit columns. This
is required by Sea-ORM 2.0 (its codegen maps SQLite integers to `i64`) and
matches the modern bigint-by-default convention.

This only affects code you generate *after* upgrading — your existing tables,
migrations, and entities are untouched. If you scaffold new resources and want
them to relate to older `i32`-keyed tables, make the key types match (either
widen the old ones with a migration, or hand-edit the new `id`/foreign-key
fields back to `i32`).

### Multi-database: `ExtraDbInitializer` → `MultiDbInitializer`

The single-extra-connection initializer (`initializers.extra_db`, which layered a
bare `Extension<DatabaseConnection>`) was removed. Use `MultiDbInitializer` with a
one-entry `initializers.multi_db` map instead, and extract the connection with
`Extension<MultiDb>`:

```rust
// before: Extension<DatabaseConnection>
// after:
use loco_rs::{db::MultiDb, prelude::*};

pub async fn count(axum::Extension(multi_db): axum::Extension<MultiDb>) -> Result<Response> {
    let conn = multi_db.get("<name>")?;
    format::json(Post::count().on(conn).await?)
}
```

Move whatever you configured under `extra_db` into a one-entry `multi_db` map.

### `AppContext` is now `#[non_exhaustive]` — construct with the builder

Field access (`ctx.db`, `ctx.config`, `State`/`FromRef` extraction) is unchanged,
so most apps need no change. But direct struct-literal construction and exhaustive
pattern matches on `AppContext` from outside the framework no longer compile (this
makes future context fields non-breaking to add). If you built an `AppContext` by
hand — e.g. in a custom boot or test harness — use the builder:

```rust
use loco_rs::{config::Config, environment::Environment, prelude::*, storage::Storage};

fn build(environment: Environment, db: Db, config: Config) -> AppContext {
    AppContext::builder(environment, db, config)   // builder(environment, config) without a database
        .storage(Storage::single(loco_rs::storage::drivers::mem::new()).into())
        .build()                                   // `queue_provider`, `mailer` and the rest are setters too
}
```

### `loco_rs::Error` is now `#[non_exhaustive]`

The framework's `Error` enum is marked `#[non_exhaustive]` so new variants can be
added in the future without a breaking change. If you `match` on `loco_rs::Error`
(or `loco_rs::prelude::Error`) exhaustively, add a wildcard arm:

```rust
fn describe(err: &loco_rs::Error) -> &'static str {
    match err {
        loco_rs::Error::NotFound => "not found",
        // ...handle the variants you care about...
        _ => "something else",
    }
}
```

Most apps use `Result<T>` / `?` and never match on `Error` directly, so no change
is needed.

### More accurate HTTP status codes for errors

`IntoResponse for Error` previously collapsed most variants to `500`. Now
`Model(EntityNotFound)` → `404`, `Model(EntityAlreadyExists)` → `409`, and model
validation / form-body rejections → `4xx` (matching JSON rejections); genuinely
internal errors still return `500`. This is behavior-only — no API changed — but
if your tests asserted the old `500`s, update them to the corrected codes.

### Background job priorities (Redis backend is breaking)

Background jobs now support a **priority** (higher numbers run first). You can
enqueue with an explicit priority:

```rust no-syntax-check="code for Loco 1.0"
DownloadWorker::perform_later_with_priority(&ctx, args, Some(42)).await?;
```

- **Postgres / SQLite: no action needed.** A `priority` column is added to the
  queue table automatically on startup; existing jobs default to priority `0`.
- **Redis: breaking.** To order by priority, the Redis backend now stores the
  queue as a **Sorted Set (ZSET)** instead of a List. Jobs already sitting in the
  old List-based queue keys will not be picked up after upgrading. **Drain your
  Redis queues before deploying 1.0** (let workers finish in-flight jobs on
  the old version, or clear the queue if you can re-enqueue). Newly enqueued jobs
  use the ZSET format automatically.

Mailer jobs enqueue at priority `100` by default; override per mailer via
`MailerOpts { priority, .. }`.

### `perform_later` returns the job id

`Worker::perform_later` now returns the enqueued job's id
(`Result<String>` instead of `Result<()>`), and `Queue::enqueue` returns
`Result<Option<String>>`. Existing call sites keep working — `perform_later(..)
.await?;` simply ignores the returned id. Capture it when you want to track
status:

```rust no-syntax-check="code for Loco 1.0"
let job_id = DownloadWorker::perform_later(&ctx, args).await?;
```

### Background queue is now a `QueueProvider` adapter

`bgworker::Queue` is now a newtype over `Arc<dyn QueueProvider>`, so backends are
pluggable. All queue methods keep the same signatures and behavior. Only two
source-level changes affect callers:

- Construct a no-op queue with `Queue::empty()` instead of `Queue::None`.
- Code that pattern-matched the enum variants (e.g. `Queue::Postgres(pool, ..)` to
  reach the raw pool) no longer compiles — use the provider methods instead.

### `PageResponse` carries a `meta: PagerMeta`

Pagination results moved the flat `total_pages` / `total_items` fields into a
`meta: PagerMeta` (which also carries `page` and `page_size`):

```rust no-syntax-check="code for Loco 1.x"
// before
let total = page.total_pages;
// after
let total = page.meta.total_pages;   // also: page.meta.page, page.meta.page_size, page.meta.total_items
```

In 2.0 the page a query answers has them flat again, and `Pager`, the envelope of the JSON answer, has them in `info`:

```rust
let page = Post::query().paginate(1, 25).await?;
let total = page.total_pages;        // also: page.page, page.page_size, page.total_items
let pager = Pager::from(page);
let same = pager.info.total_pages;
```

### Storage: `MirrorStrategy` / `BackupStrategy` → `ReplicatedStrategy`

The two strategies were the same primary-plus-secondaries replication engine and
are now one `storage::strategies::replicated::ReplicatedStrategy` with a single
`FailurePolicy` enum:

```rust
use loco_rs::storage::strategies::replicated::{FailurePolicy, ReplicatedStrategy};

let secondaries = Some(vec!["secondary".to_string()]);

// MirrorStrategy::new("primary", secondaries, MirrorAll)  ->
let mirror = ReplicatedStrategy::mirror("primary", secondaries.clone(), FailurePolicy::FailIfAny);

// BackupStrategy::new("primary", secondaries, BackupAll)  ->
let backup = ReplicatedStrategy::backup("primary", secondaries, FailurePolicy::FailIfAny);
```

Old `FailureMode` maps: `AllowMirrorFailure` / `AllowBackupFailure` → `AllowAll`,
`AtLeastOneFailure` → `AllowSingleFailure`, `CountFailure(n)` → `FailAtFailures(n)`.
Former-backup secondary writes now run concurrently (were sequential); the
collected errors and failure decision are unchanged.

### Storage: local driver no longer roots at `/` (security)

`storage::drivers::local::new()` previously rooted the store at `/`, so a key
derived from user input could escape to the whole disk (key `etc/passwd` read
`/etc/passwd`). It now roots at the current working directory. If you relied on
absolute-path keys, opt back in explicitly:

```rust
use loco_rs::storage::drivers::local;

let driver = local::new_with_prefix("/your/root")?;
```

### Config: `{env}.local.yaml` now deep-merges over `{env}.yaml`

Previously the first existing file won and the other was ignored, so a
`.local.yaml` had to restate the whole config. Both files now layer with local
precedence: mappings merge recursively; scalars and sequences in local replace the
base value (sequences are **not** concatenated). If you kept a full-config
`.local.yaml`, trim it to just the keys you override — base keys now persist
unless explicitly overridden.

### Fallback middleware defaults to `404`

When the built-in fallback is enabled without an explicit `code`, it now returns
`404 Not Found` (matching its docs and the bundled not-found page) instead of
`200 OK`. If you relied on the enabled fallback returning `200`, set `code: 200`
explicitly. The file-based fallback (`ServeFile`) is unaffected.

### `remote_ip` rebuilt on `axum-client-ip`; `trusted_proxies` removed (security)

**This is a security-relevant change.** In 1.x an old config's `trusted_proxies:`
key is **ignored without error**, so review your `remote_ip` config before
upgrading. From 2.0 on it is an error that says what to do.

Previously the middleware walked `X-Forwarded-For` right-to-left, skipping any
address in a `trusted_proxies` CIDR list (or a built-in RFC-1918 + loopback list).
It now trusts exactly **one** configured source (`source: ClientIpSource`, default
`RightmostXForwardedFor`) and does **no** CIDR filtering.

- **Single reverse-proxy deployments:** unaffected.
- **Multi-hop topologies (CDN → LB → ingress):** configure your innermost hop to
  set the client IP (e.g. nginx `set_real_ip_from` / `real_ip_recursive`), or
  point `source` at a provider header (`CfConnectingIp`, `CloudFrontViewerAddress`,
  `XRealIp`, `ConnectInfo`, …).

The `RemoteIP` extractor and its `Display` output are unchanged.

### JWT: `algorithm()` restricted to the HMAC family

`JWT::algorithm()` now takes `loco_rs::auth::jwt::JWTAlgorithm`
(`HS256` / `HS384` / `HS512`) instead of `jsonwebtoken::Algorithm`. Asymmetric
algorithms — which could never work with Loco's shared base64 secret and silently
produced broken tokens — are no longer representable. If you passed a
`jsonwebtoken::Algorithm`, switch to the matching `JWTAlgorithm` variant.

### View engine: use `TeraView::build_with_post_process`

In `after_routes`, replace `TeraView::build()?.post_process(...)` with the
combined constructor:

```rust no-syntax-check="before/after expression fragments, not a whole item"
// before
engines::TeraView::build()?.post_process(move |tera| {
    tera.register_function("t", FluentLoader::new(arc.clone()));
    Ok(())
})?
// after
engines::TeraView::build_with_post_process(move |tera| {
    tera.register_function("t", FluentLoader::new(arc.clone()));
    Ok(())
})?
```

### Mailer: `Template::new(dir)` now returns `Result`

Email templates render through a full Tera instance (so they support inheritance
and shared templates). Standard usage via `Mailer::mail_template` is unchanged; if
you called `Template::new(dir)` directly, add `?`:

```rust no-syntax-check="code for Loco 1.0"
let tpl = Template::new(dir)?;
```

### Tasks: `Vars::cli_arg` returns `Result<&str>`

`Vars::cli_arg` now returns `Result<&str>` (was `Result<&String>`). Callers that
relied on `&String` (e.g. `.clone()` into a `String`) should use `.to_owned()`.

### Dependency majors

1.0 bumps several dependency majors. These are transitive for most apps — you
only need to act if you use one of these crates **directly** through Loco's
public API: `thiserror` 1→2, `tower` 0.4→0.5, `heck`→0.5, `byte-unit` 4→5,
`ipnetwork` 0.20→0.21, `strum`→0.27, `redis` 0.31→1, `bb8-redis`→0.26,
`opendal` 0.54→0.57. `serde_yaml` (archived) was replaced by the maintained
`serde_yaml_ng` fork.

### Feature-flag changes (1.0)

- `auth_jwt` → `auth`.
- `bg_redis` → `worker_redis`; `bg_pg`/`bg_sqlt` → `worker`. `default` now includes
  `worker` (Postgres+SQLite queues); add `worker_redis` for a Redis queue.
- `integration_test` removed (was dead).
- `loco new` now offers Redis/Postgres/SQLite queue backends and (serverside)
  embedded assets.

## Upgrade from 0.15.x to 0.16.x

### Use `AppContext` instead of `Config` in `init_logger` in the `Hooks` trait

PR: [#1418](https://github.com/loco-rs/loco/pull/1418)

If you are supplying an implementation of `init_logger` in your `impl` of the `Hooks` trait in order to set up your own logging, you will need to make the following change:

```diff
- fn init_logger(config: &config::Config, env: &Environment) -> Result<bool> {
+ fn init_logger(ctx: &AppContext) -> Result<bool> {
```

Any code in your `init_logger` implementation that makes use of the `config` can access it through `ctx.config`. In addition, you will also be able to access anything else in the `AppContext`, such as the new `shared_store`. The `env` parameter is also removed, as that is accessible from the `AppContext` as `ctx.environment`.

### Swap to validators builtin email validation

PR: [#1359](https://github.com/loco-rs/loco/pull/1359)

Swap from using the loco custom email validator, to the builtin email validator from `validator`.

```diff
- #[validate(custom (function = "validation::is_valid_email"))]
+ #[validate(email(message = "invalid email"))]
  pub email: String,
```

### Job system

PR: [#1384](https://github.com/loco-rs/loco/pull/1384)
PR: [#1396](https://github.com/loco-rs/loco/pull/1396)

Two major changes have been made to the background job system:

1. The Redis provider is no longer Sidekiq-compatible and uses a custom implementation
2. All providers (Redis, PostgreSQL, SQLite) now support tag-based job filtering

#### What Changed

##### Removing Sidekiq Compatibility

The Redis background job system has been completely refactored, replacing the Sidekiq-compatible implementation with a new custom implementation. This provides greater flexibility and improved performance, but means:

- Jobs pushed from older Loco versions (pre-0.16) will not be recognized or processed
- The Redis data structures have changed entirely
- There is no automatic migration path for existing queued jobs

##### Adding Job Filtering

A new tag-based job filtering system has been added to all background worker providers:

- Workers can now specify which tags they're interested in processing
- Jobs can be tagged when enqueued
- Workers with no tags only process untagged jobs, while tagged workers process jobs with matching tags
- The same API is used across all providers

#### How to Upgrade

To upgrade to the new job system:

1. **Process existing jobs**:

   - Make sure all jobs in your queue are processed/completed before upgrading

2. **Clean up old data**:

   - For Redis: Flush the Redis database used for jobs (`FLUSHDB` command)
   - For PostgreSQL: Drop the job queue tables
   - For SQLite: Delete the job queue tables

3. **Update Loco**:
   - Update to Loco 0.16+
   - Loco will automatically create new job tables with the correct schema on first run

### Generic Cache

PR: [#1385](https://github.com/loco-rs/loco/pull/1385)

The cache API has been refactored to support storing and retrieving any serializable type, not just strings. This is a breaking change that requires updates to your code:

#### Breaking Changes:

1. **Type Parameters Required**: All cache methods now require explicit type parameters
2. **Method Signatures**: Some method signatures have changed to support generics
3. **Object Serialization**: Any type you store must implement `Serialize` and `Deserialize` from serde

#### Migration Guide:

**Before:**

```rust no-syntax-check="code for Loco 0.15"
// Get a string value from cache
let value = cache.get("key").await?;

// Insert or get with callback
let value = app_ctx.cache.get_or_insert("key", async {
    Ok("value".to_string())
}).await.unwrap();

// Insert or get with expiry
let value = app_ctx.cache.get_or_insert_with_expiry("key", Duration::from_secs(300), async {
    Ok("value".to_string())
}).await.unwrap();
```

**After:**

```rust
use std::time::Duration;

use serde::{Deserialize, Serialize};

let app_ctx = &ctx; // the `AppContext` of the handler, job or task
let cache = &app_ctx.cache;

// Get a string value from cache - specify the type
let value = cache.get::<String>("key").await?;

// Direct insert with any serializable type
cache.insert("key", &"value".to_string()).await?;

// Insert or get with callback - specify return type
let value = app_ctx.cache.get_or_insert::<String, _>("key", async {
    Ok("value".to_string())
}).await.unwrap();

// Store complex types
#[derive(Serialize, Deserialize)]
struct User {
    name: String,
    age: u32,
}

let user = app_ctx.cache.get_or_insert_with_expiry::<User, _>(
    "user:1",
    Duration::from_secs(300),
    async {
        Ok(User { name: "Alice".to_string(), age: 30 })
    }
).await.unwrap();
```

#### Implementing for Custom Types:

For your custom types to work with the cache, ensure they implement `Serialize` and `Deserialize`:

```rust
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize)]
struct MyType {
    // fields...
}
```

### Authentication Error Handling

Authentication error handling has been improved to better distinguish between actual authorization failures and system errors:

1. **System errors now return 500**: Database errors during authentication now return Internal Server Error (500) instead of Unauthorized (401)
2. **Improved error logging**: Authentication errors are now logged with detailed messages using `tracing::error`
3. **Message changes**: Generic error messages have been updated from "other error: '{e}'" to "could not authorize"

#### Migration Guide:

If you have code that relies on database errors during authentication returning 401 status codes, you'll need to update your error handling. Any code expecting a 401 for database connectivity issues should now handle 500 responses as well.

Client applications should be prepared to handle both 401 and 500 status codes during authentication failures, with 401 indicating authorization problems and 500 indicating system errors.

### Server side rendering
We had some changes in Tera template. go to `src/initializers/view_engine.rs` and replace the `after_routes` function with:
```rust no-syntax-check="code for Loco 0.16"
async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
        let tera_engine = if std::path::Path::new(I18N_DIR).exists() {
            let arc = std::sync::Arc::new(
                ArcLoader::builder(&I18N_DIR, unic_langid::langid!("en-US"))
                    .shared_resources(Some(&[I18N_SHARED.into()]))
                    .customize(|bundle| bundle.set_use_isolating(false))
                    .build()
                    .map_err(|e| Error::string(&e.to_string()))?,
            );
            info!("locales loaded");

            engines::TeraView::build()?.post_process(move |tera| {
                tera.register_function("t", FluentLoader::new(arc.clone()));
                Ok(())
            })?
        } else {
            engines::TeraView::build()?
        };

        Ok(router.layer(Extension(ViewEngine::from(tera_engine))))
    }
```

## Upgrade from 0.14.x to 0.15.x

### Upgrade validator crate

PR: [#1199](https://github.com/loco-rs/loco/pull/1199)

Update the `validator` crate version in your `Cargo.toml`:

From

```
validator = { version = "0.19" }
```

To

```
validator = { version = "0.20" }
```

### User claims

PR: [#1159](https://github.com/loco-rs/loco/pull/1159)

- Flattened (De)Serialization of Custom User Claims:
  The `claims` field in `UserClaims` has changed from `Option<Value>` to `Map<String, Value>`.

- Mandatory Map Value in `generate_token` function:
  When calling `generate_token`, the `Map<String, Value>` argument is now required. If you are not using custom claims, pass an empty map (`serde_json::Map::new()`).

- Updated generate_token Signature:
  The `generate_token` function now takes `expiration` as a value instead of a reference.

### Pagination Response

PR: [#1197](https://github.com/loco-rs/loco/pull/1197)

The pagination response now includes the `total_items` field, providing the total number of items available.

```JSON
{"results":[],"pagination":{"page":0,"page_size":0,"total_pages":0,"total_items":0}}
```

### Explicit id in migrations

PR: [#1268](https://github.com/loco-rs/loco/pull/1268)

Migrations using `create_table` now require `("id", ColType::PkAuto)`, new migrations will have this field automatically added.

```diff
  async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(m, "movies",
            &[
+           ("id", ColType::PkAuto),
            ("title", ColType::StringNull),
            ],
            &[
            ("user", ""),
            ]
        ).await
    }
```

## Upgrade from 0.13.x to 0.14.x

### Upgrading from Axum 0.7 to 0.8

PR: [#1130](https://github.com/loco-rs/loco/pull/1130)
The upgrade to Axum 0.8 introduces a breaking change. For more details, refer to the [announcement](https://tokio.rs/blog/2025-01-01-announcing-axum-0-8-0).

#### Steps to Upgrade

- In your `Cargo.toml`, update the Axum version from `0.7.5` to `0.8.1`.
- Replace use `axum::async_trait`; with use `async_trait::async_trait;`. For more information, see [here](https://tokio.rs/blog/2025-01-01-announcing-axum-0-8-0#async_trait-removal).
- The URL parameter syntax has changed. Refer to [this section](https://tokio.rs/blog/2025-01-01-announcing-axum-0-8-0#path-parameter-syntax-changes) for the updated syntax. The new path parameter format is:
  The path parameter syntax has changed from `/:single` and `/*many` to `/{single}` and `/{*many}`.

### Extending the `boot` Function Hook

PR: [#1143](https://github.com/loco-rs/loco/pull/1143)

The `boot` hook function now accepts an additional Config parameter. The function signature has changed from:

From

```rust no-syntax-check="code for Loco 0.13"
async fn boot(mode: StartMode, environment: &Environment) -> Result<BootResult> {
     create_app::<Self, Migrator>(mode, environment).await
}
```

To:

```rust no-syntax-check="code for Loco 0.14"
async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult> {
     create_app::<Self, Migrator>(mode, environment, config).await
}
```

Make sure to import the `Config` type as needed.

### Upgrade validator crate

PR: [#993](https://github.com/loco-rs/loco/pull/993)

Update the `validator` crate version in your `Cargo.toml`:

From

```
validator = { version = "0.18" }
```

To

```
validator = { version = "0.19" }
```

### Extend truncate and seed hooks

PR: [#1158](https://github.com/loco-rs/loco/pull/1158)

The `truncate` and `seed` functions now receive `AppContext` instead of `DatabaseConnection` as their argument.

From

```rust no-syntax-check="code for Loco 0.13"
async fn truncate(db: &DatabaseConnection) -> Result<()> {}
async fn seed(db: &DatabaseConnection, base: &Path) -> Result<()> {}
```

To

```rust no-syntax-check="code for Loco 0.14"
async fn truncate(ctx: &AppContext) -> Result<()> {}
async fn seed(_ctx: &AppContext, base: &Path) -> Result<()> {}
```

Impact on Testing:

Testing code involving the seed function must also be updated accordingly.

from:

```rust no-syntax-check="`...` elides the rest of the closure body"
async fn load_page() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx.db).await.unwrap();
        ...
    })
    .await;
}
```

to

```rust no-syntax-check="`...` elides the rest of the closure body"
async fn load_page() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        ...
    })
    .await;
}
```

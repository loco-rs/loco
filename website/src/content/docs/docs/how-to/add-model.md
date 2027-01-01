---
title: Add a model
description: Generate a model with a migration, add fields to it, and run the migration to get a working loco-orm model.
sidebar:
  order: 1
---

**Goal:** add a new database-backed model to a Loco app — a migration and a `#[model]` struct you extend with your own methods — using the model generator.

This assumes a working Loco app with a database (the `sqlite` or `postgres` feature). For the full field-type mini-language and every generator kind, see [Generators & field types](/docs/reference/generators). For the migration DSL used under the hood, see [Schema & ColType DSL](/docs/reference/schema-dsl).

## 1. Generate the model

Run the model generator with a name and a list of `field:type` pairs:

```sh
$ cargo loco generate model post title:string! content:text user:references
```

This writes source files and wires them in — nothing else:

1. A migration under `src/migrations/` that creates a `posts` table, registered in `src/migrations/mod.rs`.
2. `src/models/post.rs` with a `#[model(crate = loco_rs::orm)]` struct `Post` — the model *is* that struct; there is no separate generated entity to keep in sync. The `user:references` column also adds `#[belongs_to(user: User)]` here and the matching `#[has_many(posts: ...)]` on `User`.
3. A model test in `tests/models/post.rs`.
4. Two rows every test starts with, `one` and `two`, in [`tests/fixtures/posts.yml`](/docs/how-to/model-tests#2-write-fixtures).

It also lists the model in `Hooks::models` in `src/app.rs`, and notes in `.loco/generated/` what it wrote, for `cargo loco destroy`.

You end up with:

```
src/
  models/
    post.rs      <-- the model: #[model] struct + your own methods
  migrations/
    m20240101_000002_create_posts.rs
    mod.rs       <-- lists every migration in order
tests/
  fixtures/
    posts.yml
  models/
    post.rs
```

The generator does not touch the database. Apply the migration yourself:

```sh
$ cargo loco db migrate
```

The model file looks like this — the struct is the schema as Rust sees it, so add methods to an `impl Post` block below it:

```rust
use super::user::User;
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(user: User)] // adds `pub user_id: Id<User>`
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
    pub content: Option<String>,
}
```

`timestamps` stands for the `created_at` and `updated_at` columns the migration made: the model fills them in on create and update, and you read them as `post.created_at`.

## 2. Read the field syntax

Each `field:type` pair follows a small suffix convention:

- no suffix → nullable column (`Option<T>`)
- `!` → required column (`NOT NULL`)
- `^` → unique column (implies `NOT NULL`)

So `title:string!` is a required `String`, and `content:text` is a nullable `Option<String>`.

`user:references` is special: it doesn't name a column type, it declares a belongs-to foreign key. It adds a required `user_id` column referencing the `users` table (`user:references?` makes it nullable; `user:references:author_id` picks a custom column name). See [Generators & field types § References](/docs/reference/generators#references-belongs-to-foreign-keys) for the full syntax.

<div class="infobox">
The field type <code>int</code> is a 64-bit column (<code>bigint</code>, <b>i64</b>), like the primary keys. Use <code>small_int</code> for a 16-bit column.
</div>

## 3. Add more fields to an existing model

To add columns to a table you already created, generate a plain migration instead of a new model — name it `Add<Columns>To<Table>` so Loco infers an "add columns" migration:

```sh
$ cargo loco generate migration AddViewsToPosts views:int
```

Apply it, then add the matching field to the struct in `src/models/post.rs` yourself — nothing regenerates the model:

```sh
$ cargo loco db migrate
```

```rust no-syntax-check="a struct field to paste, not a whole item"
pub views: Option<i64>,
```

Removing columns follows the mirror-image naming convention, `Remove<Columns>From<Table>`:

```sh
$ cargo loco generate migration RemoveViewsFromPosts views:int
```

A test that snapshots a whole model (`assert_debug_snapshot!(user)`) changes its output when a column is added; the generated tests snapshot only the fields they check for that reason. If one of your own does, re-accept it in the same commit as the migration — see [Fixtures & snapshots](/docs/how-to/fixtures-snapshots#verify-it).

## 4. Link two models many-to-many

A post has many tags and a tag has many posts. Generate the second model and a join table (the migration name `CreateJoinTable<A>And<B>` makes the generator write it):

```sh
$ cargo loco generate model tag name:string^
$ cargo loco generate migration CreateJoinTablePostsAndTags
$ cargo loco db migrate
```

The join table is `posts_tags` (both table names, sorted), with `post_id` and `tag_id` columns and no model of its own. Declare the relation on both models:

```rust
// src/models/post.rs, with `use super::tag::Tag;`
#[model(crate = loco_rs::orm, timestamps)]
#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    // ..
}

// src/models/tag.rs, with `use super::post::Post;`
#[model(crate = loco_rs::orm, timestamps)]
#[has_and_belongs_to_many(posts: Post, join_table = "posts_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}
```

Then link, read and unlink through the post:

```rust
let tag = Tag::new().set(Tag::name, "rust").create().await?;
post.assoc(Post::tags).push(&tag).await?;      // one join row
let tags = post.related(Post::tags).order(Tag::name).all().await?;
let tagged = Post::query()
    .joins(Post::tags)
    .filter(Tag::name.eq("rust"))
    .all()
    .await?;
post.assoc(Post::tags).delete(&tag).await?;    // removes the join row only
```

Destroying a post or a tag deletes its own join rows. `has_many .. through`, preloading and counter caches are in [Relate models](/docs/how-to/model-associations); the loco-orm guide (`loco-orm/docs/guide/associations-loading.md`) covers the rest.

## 5. Store an enum column

A column that holds one of a fixed set of values (a post's status) is a Rust enum, declared with `#[db_enum]` next to the model. It is stored as text (`draft`, `published`, ...), and `#[column(default)]` lets the database default fill it in on create:

```rust
#[db_enum(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
pub enum PostStatus {
    Draft,
    Published,
    Archived,
}

#[model(crate = loco_rs::orm, timestamps)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    // ..
    #[column(default)]
    pub status: PostStatus,
}
```

Generate the migration with the `string!` type, then add the default by hand — the generator writes a `NOT NULL` column with no default, which fails on a table that already has rows:

```sh
$ cargo loco generate migration AddStatusToPosts status:string!
```

```rust
s.add_column("posts", "status", |c| {
    c.string().default("draft");
});
```

Values are typed in queries and writes, so a misspelled status is a compile error:

```rust
let post = Post::new().set(Post::title, "p").create().await?;
assert_eq!(post.status, PostStatus::Draft);

let post = post
    .change()
    .set(Post::status, PostStatus::Published)
    .update()
    .await?;

let live = Post::filter(Post::status.eq(PostStatus::Published))
    .count()
    .await?;
let not_archived = Post::filter(Post::status.ne(PostStatus::Archived))
    .count()
    .await?;

assert_eq!(post.status.as_db(), "published"); // the stored text
assert_eq!(PostStatus::from_db("archived"), Some(PostStatus::Archived));
```

Integer-backed enums, enums with custom stored names and PostgreSQL native enums are in `loco-orm/docs/guide/models-and-types.md` §17 and §93. For [named queries over a status](/docs/how-to/query-data#6-name-a-query-with-a-scope), use a scope.

## 6. Generate without timestamps (optional)

By default every table generated through the DSL gets `created_at`/`updated_at` columns. To opt out, pass `--without-tz` to `model`, `migration`, or `scaffold`:

```sh
$ cargo loco generate model post title:string! content:text --without-tz
```

## 7. Verify

Confirm the migration applied:

```sh
$ cargo loco db status
```

Then write against the model directly — e.g. in a `cargo playground` script (which [asks for `--write` in production](/docs/how-to/see-what-a-request-did#8-run-a-write-command-in-production)) or a test:

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App;
use myapp::models::post::Post;

let app = boot_test::<App>().await?;
let post = app
    .scope(async {
        Post::new()
            .set(Post::user_id, Id::new(1))
            .set(Post::title, "hello")
            .create()
            .await
    })
    .await?;

assert_eq!(post.title, "hello");
```

**Result:** a `posts` table exists in your database, the `Post` model compiles against it, and `src/models/post.rs` is where you add custom methods (e.g. `Post::find_by_title`) the same way `src/models/user.rs` in a generated app adds `User::find_by_email`.

## 8. Encrypt a column

For a value you must read back but that should not be readable in the database, put `#[encrypts]` on a `String` or `Option<String>` field over a `text` column (Rails' `encrypts`):

```rust no-syntax-check="fields of a model"
#[encrypts]
pub ssn: Option<String>,
#[encrypts(deterministic, downcase)]
pub phone: Option<String>,
```

The record reads and writes plain text; the row holds ciphertext. A `deterministic` column can be queried by equality (`User::find_by(User::phone.eq("555-abc"))`); the default encrypts the same text differently each time. `downcase` lowercases the value.

The macro changes the field's type, from `String` to an encrypted string, so code that used the field needs a small change:

- Its text is `.0`, and it derefs to `&str`: `user.ssn.as_deref()` is an `Option<&str>`.
- In a view, copy the text out of it: `ssn: user.ssn.as_deref().map(str::to_owned)`. A scaffolded view does not compile until you do. The field itself serializes as ciphertext.
- `set` takes a `&str` or a `String`, as before.

As in Rails, a stored value is not tied to its row or column. Someone who can write to the database, without having the key, can copy one user's encrypted value into another row, and it decrypts there. Changing a byte of it is detected. Encryption protects what is read from the database, not what is written to it.

The keys are read from the encrypted credentials (`cargo loco credentials edit`), as in Rails:

```yaml
active_record_encryption:
  primary_key: <openssl rand -hex 32>
  deterministic_key: <openssl rand -hex 32>
  key_derivation_salt: <openssl rand -hex 32>
```

Without them the keys are made from the `LOCO_MASTER_KEY` environment variable. Adding other keys to the credentials later makes values stored before unreadable; to change a key, follow [Rotate encryption keys](/docs/how-to/rotate-encryption-keys). With neither, the app boots, and reading or writing an encrypted column is an error.

When the keys are wrong or were changed, a lookup by equality finds nothing, because the same text encrypts to something else. So the app checks at boot: for each model in `Hooks::models` it decrypts the encrypted text columns of the first and the last 20 rows, and logs an error that names the table and the column when a value does not decrypt. The app still starts.

`.set(User::ssn, value)` takes text, an `Option<String>` or `None`. The column's name is also added to the [log filter](/docs/how-to/configure-logging#5-filter-secrets-out-of-the-log). Passwords are not encrypted: see [Hash and verify passwords](/docs/how-to/hash-passwords).

## Next

- [Query data](/docs/how-to/query-data) with typed column conditions.
- [Relate models](/docs/how-to/model-associations), [add validations and callbacks](/docs/how-to/model-validations-callbacks) and [use transactions and locks](/docs/how-to/transactions-locking).
- [Foreign-key relationships](/docs/reference/schema-dsl#table-level-operations) and [request/model validation](/docs/how-to/validate-requests) beyond a single table.

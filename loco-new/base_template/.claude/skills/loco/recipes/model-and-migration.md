# Recipe: models and migrations

Loco uses loco-orm (`loco_rs::orm`). The schema is owned by migrations; the model
is the `#[model]` struct you write in `src/models/<name>.rs`. Nothing is
generated from the database.

## Add a model

```sh
cargo loco generate model post title:string! slug:string^ content:text published:bool published_at:tstz user:references
cargo loco db migrate
```

That writes `src/migrations/m<ts>_create_posts.rs` (and registers it in
`src/migrations/mod.rs`), creates `src/models/post.rs` with the `#[model]`
struct `Post`, adds `#[has_many(posts: ..)]` to `User`, and runs the migration.

### Column DSL

`field:spec`. Suffixes are orthogonal flags:

| Suffix | Meaning |
|---|---|
| *(none)* | nullable |
| `!` | `NOT NULL` |
| `^` | unique **and** required |

Base types: `string` `text` `int` `small_int` `big_int` `unsigned`
`small_unsigned` `big_unsigned` `float` `double` `decimal` `money` `bool`
`date` `date_time` `tstz` `time` `uuid` `json` `jsonb` `blob` `binary_len:N`
`var_binary:N` `decimal_len:P:S` `enum:a,b,c` `array:inner`.

Foreign keys use `references`, and **invert the convention on purpose**:

| Spec | Meaning |
|---|---|
| `user:references` | FK to `users`, `NOT NULL` |
| `user:references?` | FK to `users`, nullable |
| `author:references{to_table=users}` | FK to `users`, column `author_id` |
| `parent:references?{to_table=categories}` | a category's parent: FK to the model's own table, column `parent_id` |
| `'attachable:morph{Post,Comment}'` | polymorphic, `NOT NULL` (`attachable_type`, `attachable_id`) |

```sh
cargo loco generate model comment content:text! post:references user:references?
```

A model that refers to itself gets `#[belongs_to(parent: Category, foreign_key = parent_id, optional)]`; add
`#[has_many(children: Category, foreign_key = parent_id)]` yourself for the other direction.

The table is the plural by Rails' rules (`taxon` → `taxons`), and no option changes it. For another name, edit
before migrating: the table in the migration, `#[model(table_name = "taxa")]`, and the fixture file's name.

## The two files, and which one you touch

| File | Owner | Rule |
|---|---|---|
| `src/migrations/m<ts>_create_posts.rs` | the generator, then history | **never edit once it has run** — write a new migration |
| `src/models/post.rs` | you | the struct *and* all domain logic; its fields must match the columns |

`src/models/post.rs` starts as:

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
    #[validate(presence, uniqueness)]
    pub slug: String,
    pub content: Option<String>,
    pub published: Option<bool>,
    pub published_at: Option<Timestamp>,
}
```

The migration is the Rails DSL in Rust:

```rust
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title");
            t.text("content").null();
            t.boolean("published").null();
            t.references("user_id", "users").foreign_key(true);
            t.timestamps();
        });
    }
}
```

`change` is reversible, as in Rails: `cargo loco db rollback` runs it backwards.
A many-to-many join table is `s.create_join_table("posts", "tags", |t| ..)`.

## Where your code goes

**Finders, creation and state transitions → `impl Post`.** Rails synthesizes
`find_by_email`; Rust makes you write it, but the doctrine is the same — a
named finder on the model, not a raw query in a controller.

```rust
impl Post {
    pub async fn find_by_slug(slug: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::slug.eq(slug)).await
    }
}
```

`Post::find(id)` is the by-key finder and is already a `NotFound` (404) on a
miss; append `.required()` to an `Option` finder for the same.

**Named query conditions → scopes** (Rails `scope :published, -> { .. }`). Mark
the functions `#[scope]` in a `#[scopes]` block and they chain:

```rust
#[scopes(crate = loco_rs::orm)]
impl Post {
    #[scope]
    pub fn visible(q: ModelQuery<Post>) -> ModelQuery<Post> {
        q.filter(Post::published.eq(true))
    }
    #[scope]
    pub fn newest(q: ModelQuery<Post>) -> ModelQuery<Post> {
        q.order(Post::created_at.desc())
    }
}
// Post::visible().newest().limit(5).all().await?
```

A scope cannot reuse a column's name (`Post::published` is the column). Outside
the model's module, `use crate::models::post::PostScopes;` to chain.
`ModelQuery` is the prelude's name for the ORM's `Query`, because `Query` is
the axum extractor there.

**State transitions consume `self`** and return the persisted record. A record
is a value: `change()` says what changes, `update` writes it.

```rust
impl Post {
    pub async fn publish(self) -> orm::Result<Self> {
        self.change()
            .set(Post::published, Some(true))
            .set(Post::published_at, Some(loco_rs::clock::now()))
            .update()
            .await
    }
}
```

Call it as `post.publish().await?`. Creation is
`Post::new().set(Post::title, ..).set(Post::slug, ..).set(Post::user_id, user.id).create().await?`.
Set every required column: one left out fails `create`, by its `presence`
validation or the database's `NOT NULL`. `created_at` and
`updated_at` are not set by hand: `create` fills both, and every `update`
moves `updated_at`.

`#[model]` also generates two plain structs for when the values arrive together
(from params, a seed file, a test): `NewPost` has one field per insertable
column (required ones as `T`, the rest as `Option<T>`), and `PostChanges` has
one `Option` per settable column, where `None`
leaves the column alone (a nullable column is `Option<Option<T>>`, so
`Some(None)` writes NULL). Both derive `Deserialize`, and both run the same
validations and callbacks as the builder:

```rust
use crate::models::post::{NewPost, PostChanges};

let post = Post::create(
    NewPost {
        user_id: user.id,
        title: "Hello".into(),
        slug: "hello".into(),
        content: None,
        published: None,
        published_at: None,
    },
)
.await?;
let post = post
    .update(PostChanges { title: Some("Hello again".into()), ..Default::default() })
    .await?;
```

**Writes that belong together go in a transaction.** All of them land, or none:

```rust
impl Post {
    pub async fn publish_with_comment(self, text: &str) -> orm::Result<Self> {
        transaction(async |_tx| {
            let post = self
                .change()
                .set(Self::published_at, Some(loco_rs::clock::now()))
                .update()
                .await?;
            Comment::new()
                .set(Comment::post_id, post.id)
                .set(Comment::body, text)
                .create()
                .await?;
            Ok(post)
        })
        .await
    }
}
```

A look before an insert is not safe in a transaction either: two requests can both
find nothing. `#[validate(uniqueness)]` gives the message, a unique index the
guarantee; the loser of a race gets `orm::Error::UniqueViolation`, a `409`.

`transaction(..)` (in the prelude) opens it on the database of the request,
task or job that calls it. It scopes itself: every statement inside that names
no database runs in the transaction. `Ok` commits, `Err` rolls back. See
[how a query finds its database](https://loco.rs/docs/explanation/finding-the-database).

## Validation

Rules go on the fields as `#[validate(..)]`; every `create` and `update` runs
them. Do not duplicate a rule inline in a handler.

```rust
#[model(crate = loco_rs::orm)]
pub struct User {
    pub id: Id<User>,
    #[validate(email, uniqueness)]
    pub email: String,
    #[validate(length(minimum = 2, message = "Name must be at least 2 characters long."))]
    pub name: String,
    // ...
}
```

`uniqueness` queries the database inside the write. `record.validate()` runs the
other rules without a database; `validate_with(&db)` includes `uniqueness`. The rule
gives the message; only a unique index (`email:string^`) stops two requests at once
from storing the same value, and the second one is then a **409**. Always add both.
`find_or_create_by` needs the index too. Derived
fields that Rails fills in `before_create` are `#[column(generate = Uuid::new_v4)]`
(called on create when the field is not set) or, for logic, 
`#[model(crate = loco_rs::orm, callbacks)]` plus `impl Callbacks for Post`. A callback that queues a job or sends mail gets its
`ctx` from `AppContext::current()` (`background-job.md`).

A failed validation becomes a validation error, which the framework already
renders as a **422** carrying the per-field messages (`400` with
`errors.validation_response: bad_request`). There is nothing to catch in the
handler — see `endpoint.md`.

`src/models/user.rs` in the starter app is a working instance.

## Secrets in columns

```rust
#[model(crate = loco_rs::orm)]
pub struct User {
    pub id: Id<User>,
    #[encrypts]
    pub ssn: Option<String>,
    #[encrypts(deterministic, downcase)]
    pub phone: Option<String>,
}
```

`#[encrypts]` (Rails `encrypts`) goes on a `String` or `Option<String>` field
over a `text` column. `deterministic` allows `filter`/`find_by` by equality;
`downcase` lowercases the value. The keys are the credentials
`active_record_encryption.{primary_key, deterministic_key, key_derivation_salt}`
(all three), else made from `LOCO_MASTER_KEY` (`openssl rand -hex 32`). Changing
a key makes stored values unreadable: an equality lookup then finds nothing, and the
app logs an error at boot that names the column (models in `Hooks::models`). To
rotate, append the new key to `primary_key: [old, new]` (the last encrypts, every one
decrypts), call `record.encrypt()` on every row in a task, then remove the old key
(how-to `rotate-encryption-keys`). `deterministic_key` cannot be rotated. `.set` takes
text or `Option<String>`. With neither the app
boots, and reading or writing such a column is an error. Passwords are not encrypted: use
`#[has_secure_password]` (`auth.md`).

## Relations, enums and locks

`post:references` writes both sides, `#[belongs_to(..)]` and `#[has_many(..)]`; add the
options and the other kinds by hand. Read through `related` / `includes` / `joins`;
nothing loads lazily:

```rust
use crate::models::{comment::Comment, user::User};
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
#[belongs_to(user: User)]
#[has_many(comments: Comment, dependent = delete, counter_cache = comments_count)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub comments_count: i64,
}
```

Two more kinds: `#[has_many(attachments: Attachment, as = attachable)]` (polymorphic) and
`#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]`.

```rust
async fn read(post: &Post) -> orm::Result<()> {
    let comments = post.related(Post::comments).order(Comment::created_at.desc()).all().await?;
    let posts = Post::query().includes(Post::comments).all().await?; // then post.comments()
    let commented =
        Post::query().joins(Post::comments).filter(Comment::body.contains("x")).distinct().all().await?;
    Ok(())
}
```

With `database.strict_loading_by_default: true` the first line is an error on a
loaded `post`: read the rows with `includes`, or from `Comment::query()`.
`count`, `sum`, `exists` and `find` through `related` still run.

- A polymorphic column (`#[polymorphic(Post, Comment)] attachable: Attachable`)
  is `t.morph("attachable")` in the migration; `'attachable:morph{Post,Comment}'`
  writes both. The `Attachable` enum is not `Deserialize`, so a model with one
  cannot derive it. In `has_many(.., as = attachable)` name the model by its
  full path, `crate::models::attachment::Attachment`.
- An enum column needs `.default(..)` in its migration: `status:string!` writes
  `NOT NULL` with no default. Edit it before it first runs
  (`c.string().default("draft")`). An integer `lock_version` or `*_count`
  column gets `.default(0)` by itself.
- An enum is `#[db_enum(crate = loco_rs::orm)] enum PostStatus { Draft, .. }`
  stored as text; the field is `#[column(default)] pub status: PostStatus`, and
  queries are typed: `Post::status.eq(PostStatus::Published)`.
- `#[lock_version] pub lock_version: i64` makes a stale update fail with
  `orm::Error::Stale` (a 409). `Post::filter(..).lock().one()` inside
  `transaction(..)` is `FOR UPDATE`. SQLite has no row locks: a transaction
  there holds the database's write lock from its start. A
  transaction block returning `loco_rs::Result` infers its error type. A
  `transaction(..)` inside a
  transaction joins it (no savepoint); `tx.transaction(..)` on the
  `transaction(async |tx| ..)` handle, or `tx.savepoint("name")`, opens
  one, as in Rails (`requires_new: true`).
- `Error::Validation` and `Error::Aborted` (a `before_*` callback returned
  `Err(orm::Error::aborted::<Self>(Op::Create))`) answer 422; `Stale` and
  `UniqueViolation` answer 409.

The docs site has a how-to for each: `model-associations`,
`model-validations-callbacks` and `transactions-locking`. Scopes and batches
(`find_each`, `find_in_batches`) are in `query-data`, label fixtures in
`model-tests`. Niche features (encryption, STI, composite keys, soft delete,
upsert, JSON stores, PostgreSQL types) are in the
[ORM guide](https://github.com/loco-rs/loco/tree/master/loco-orm/docs/guide).

## Changing an existing schema

Never edit a migration that has already run. Generate a new one:

```sh
cargo loco generate migration AddViewsToPosts views:int!
# give the new column a default when the table has rows: c.bigint().default(0)
cargo loco db migrate
```

`generate migration` writes only the migration: add `pub views: i64` to `Post`
yourself. Until you do, the column exists but `Post` cannot read or write it.

Several columns at once: `s.remove_columns_with("posts", ["likes", "shares"], |c| { c.integer().default(0); })`.
Progress lines: `s.say("..")`, `s.say_with_time("..", |s| ..)`. A native enum grows
with `s.add_enum_value_with("status", "review", |v| { v.before("published"); })`.

## Commands

```sh
cargo loco db migrate      # apply pending migrations
cargo loco db rollback     # roll back the last migration (`rollback 3` for three)
cargo loco db migrate --to 20240101000001   # up or down to a version; --up/--down run one
cargo loco db reset        # drop, recreate, migrate, seed (destructive)
cargo loco db seed         # load seeds
cargo loco db status
cargo loco db prepare      # first set-up or deploy: create, load the schema or migrate, seed
cargo loco db schema       # write db/schema.rs
```

`db prepare` drops nothing. A database that has tables but no recorded migration stops
it with an error that says what to do. `db migrate` and `db prepare` print a warning
that names each migration the database has and the code does not.

A migration that fails is undone and named in the error. Correct it and run `db migrate`
again; do not run `db rollback`, there is nothing of it to roll back. One that is not in a
transaction (`.concurrently()` on PostgreSQL, `transactional() = false`) can stop half way:
`db status` shows it, no migration runs until `cargo loco db migrations repair` clears it,
and that command also drops the invalid index a failed `.concurrently()` left.

`db/schema.rs` is Rails' `schema.rb`: return it from `Hooks::schema` and `db prepare`
builds a new database from it, then runs the migrations it does not hold. Objects made with
`s.execute` (functions, triggers, sequences, types) are in it as SQL; `db schema` prints
the name of any it cannot write. It holds no data: rows a migration inserts are not in a
database built from it, as in Rails. Put rows every database needs in the `seed` hook.

`db migrate`, `rollback`, `redo` and `reset` print one line per migration and no SQL;
add `--verbose` (`cargo loco db migrate --verbose`) to also log every statement.

## Files on a record (Active Storage)

`cargo loco generate attachments` once (two tables and the serving route), then
declare on the model:

```rust
#[model(crate = loco_rs::orm, timestamps)]
#[has_one_attached(avatar)]
#[has_many_attached(photos)]
pub struct User {
    pub id: Id<User>,
    // ...
}
```

```rust
use loco_rs::attachments::Upload;

user.avatar().attach(Upload::from_field(field).await?).await?; // or Upload::new(name, bytes)
user.avatar().attached().await?;
user.avatar().url(&ctx)?;                 // signed path, no query
for photo in user.photos().blobs().await? {
    photo.url(&ctx)?;
}
user.avatar().purge().await?;
```

Files go to `ctx.storage`. A new app has none, and every upload fails until
`config/<env>.yaml` has one: `storage: { kind: Local, path: storage/uploads }`
(the test config too). `destroy` purges a record's attachments; `delete`
does not. Do not add `avatar_path` columns or write your own upload tables.
Browser-to-storage uploads: `loco_rs::attachments::direct_upload_routes(..)`.
Anyone who reaches it can store files, so draw it inside a scope that requires
sign-in.

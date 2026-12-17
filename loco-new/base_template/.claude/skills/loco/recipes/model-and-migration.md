# Recipe: models and migrations

Loco uses loco-orm (`loco_rs::orm`). The schema is owned by migrations; the model
is the `#[model]` struct you write in `src/models/<name>.rs`. Nothing is
generated from the database.

## Add a model

```sh
cargo loco generate model posts title:string! content:text published:bool user:references
cargo loco db migrate
```

That writes `src/migrations/m<ts>_posts.rs` (and registers it in
`src/migrations/mod.rs`), creates `src/models/posts.rs` with the `#[model]`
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
| `author:references:users` | FK to `users` via a custom column name |

```sh
cargo loco generate model comments content:text! post:references user:references?
```

## The two files, and which one you touch

| File | Owner | Rule |
|---|---|---|
| `src/migrations/m<ts>_posts.rs` | the generator, then history | **never edit once it has run** — write a new migration |
| `src/models/posts.rs` | you | the struct *and* all domain logic; its fields must match the columns |

`src/models/posts.rs` starts as:

```rust
use super::users::User;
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
    pub published: Option<bool>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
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

`change` is reversible, as in Rails: `cargo loco db down` runs it backwards.
A many-to-many join table is `s.create_join_table("posts", "tags", |t| ..)`.

## Where your code goes

**Finders, creation and state transitions → `impl Post`.** Rails synthesizes
`find_by_email`; Rust makes you write it, but the doctrine is the same — a
named finder on the model, not a raw query in a controller.

```rust
impl Post {
    pub async fn find_by_slug(slug: &str, db: &Db) -> orm::Result<Option<Self>> {
        Self::find_by(Self::slug.eq(slug), db).await
    }
}
```

`Post::find(id, db)` is the by-key finder and is already a `NotFound` (404) on a
miss; append `.required()` to an `Option` finder for the same.

**Named query conditions → scopes** (Rails `scope :published, -> { .. }`). Mark
the functions `#[scope]` in a `#[scopes]` block and they chain:

```rust
#[scopes(crate = loco_rs::orm)]
impl Post {
    #[scope]
    pub fn visible(q: Query<Post>) -> Query<Post> {
        q.filter(Post::published.eq(true))
    }
    #[scope]
    pub fn newest(q: Query<Post>) -> Query<Post> {
        q.order(Post::created_at.desc())
    }
}
// Post::visible().newest().limit(5).all(&ctx.db).await?
```

A scope cannot reuse a column's name (`Post::published` is the column). Outside
the model's module, `use crate::models::post::PostScopes;` to chain.

**State transitions consume `self`** and return the persisted record. A record
is a value: `change()` says what changes, `update` writes it.

```rust
impl Post {
    pub async fn publish(self, db: &Db) -> orm::Result<Self> {
        self.change()
            .set(Post::published, Some(true))
            .set(Post::published_at, Some(db.now()))
            .update(db)
            .await
    }
}
```

Call it as `post.publish(&ctx.db).await?`. Creation is
`Post::new().set(Post::title, ..).set(Post::user_id, user.id).create(db).await?`.

**Multi-statement invariants need a transaction.** A check-then-insert without
one is a race, not a validation:

```rust
impl Post {
    pub async fn create_unique(slug: &str, db: &Db) -> ModelResult<Self> {
        db.transaction(async |tx| {
            if Self::find_by(Self::slug.eq(slug), tx).await?.is_some() {
                return Err(ModelError::EntityAlreadyExists);
            }
            Ok(Self::new().set(Self::slug, slug).create(tx).await?)
        })
        .await
    }
}
```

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
other rules without a database; `validate_with(&db)` includes `uniqueness`. Derived
fields that Rails fills in `before_create` are `#[column(generate = Uuid::new_v4)]`
(called on create when the field is not set) or, for logic, `#[model(callbacks)]`
plus `impl Callbacks for Post`.

A failed validation becomes a validation error, which the framework already
renders as a **422** carrying the per-field messages (`400` with
`errors.validation_response: bad_request`). There is nothing to catch in the
handler — see `endpoint.md`.

`src/models/users.rs` in the starter app is a working instance.

## Changing an existing schema

Never edit a migration that has already run. Generate a new one:

```sh
cargo loco generate migration AddViewsToPosts views:int!
cargo loco db migrate
```

`generate migration` writes only the migration: add `pub views: i64` to `Post`
yourself. Until you do, the column exists but `Post` cannot read or write it.

## Commands

```sh
cargo loco db migrate      # apply pending migrations
cargo loco db down         # roll back the last migration
cargo loco db reset        # drop, recreate, migrate (destructive)
cargo loco db seed         # load seeds
cargo loco db status
```

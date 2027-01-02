---
title: Relate models to each other
description: Declare belongs_to, has_many, through, counter-cache, dependent and polymorphic associations, then read, preload and filter across them.
sidebar:
  order: 3
---

**Goal:** connect models — a post has many comments, a user has many posts, an attachment belongs to a post *or* a comment — and read across the connection without writing a join by hand.

This assumes the models from [Add a model](/docs/how-to/add-model). The many-to-many case (`has_and_belongs_to_many`) is [section 4 of that page](/docs/how-to/add-model#4-link-two-models-many-to-many). The examples run in a handler, task or job, where a query finds the app's database on its own; see [How a query finds its database](/docs/explanation/finding-the-database) for `.on(&db)` and the other cases.

## 1. Declare the relation on both sides

`user:references` in the generator writes both halves: `#[belongs_to(user: User)]` on the child and `#[has_many(posts: ..)]` on the parent. By hand, name the other model by its path or import it:

```rust
// src/models/post.rs
use super::comment::Comment;
use super::user::User;
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(user: User)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}
```

```rust
// src/models/user.rs
use super::{comment::Comment, post::Post};
use loco_rs::prelude::*;
use serde::Deserialize;

#[model(crate = loco_rs::orm)]
#[has_many(posts: Post)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[derive(Deserialize)]
pub struct User {
    pub id: Id<User>,
    // ..
}
```

The second line on `User` is `has_many .. through`: a user's comments are the comments of the user's posts. `has_one` is declared the same way (`#[has_one(profile: Profile)]`); see `loco-orm/docs/guide/associations.md` §2.2.

## 2. Read across a relation

`related(..)` starts a query scoped to one record's relation. It takes every query method (`order`, `filter`, `limit`, `count`, `all`):

```rust
let comments = post
    .related(Post::comments)
    .order(Comment::created_at.desc())
    .all()
    .await?;
let count = post.related(Post::comments).count().await?;
let author: User = post.related(Post::user).sole().await?;
let all_by_user = user.related(User::comments).all().await?;
```

`sole` returns the one row a `belongs_to` points at. To go from the child's key, use the parent's finder: `Post::find(comment.post_id).await?`.

## 3. Preload to avoid N+1 queries

Nothing loads lazily. Ask for the relation up front with `includes`, and read it from the record afterwards — a method named after the relation:

```rust
let posts = Post::query()
    .includes(Post::comments)
    .order(Post::id)
    .all()
    .await?;
for post in &posts {
    println!("{} has {} comments", post.title, post.comments().len());
}

// nested: users -> posts -> comments, three queries in total
let users = User::query()
    .includes(User::posts.includes(Post::comments))
    .all()
    .await?;
```

To filter *by* a relation instead of loading it, join it, and add `distinct()` so a parent with several matching children is returned once:

```rust
let commented = Post::query()
    .joins(Post::comments)
    .filter(Comment::body.contains("Nice"))
    .distinct()
    .all()
    .await?;
```

To have a forgotten `includes` reported, turn on strict loading: `strict_loading()` on a query, `strict_loading` on a relation, or `database.strict_loading_by_default: true` for every loaded record. As in Rails it is off by default. On a strict record `post.related(Post::comments).all()` is refused; `count`, `sum`, `exists` and `find` load no collection and run, and so does a query built on the association, such as `post.related(Post::comments).order(Comment::id).limit(5).all()`. Use the same setting in development and test, so that a test finds what development refuses.

More loading options (eager loading in one joined statement, strict loading, preloading rows you already hold) are in `loco-orm/docs/guide/associations-loading.md`.

## 4. Keep a counter cache

A `comments_count` column on `posts` saves a `COUNT(*)` per row. Name it on both sides and the ORM keeps it in step when a comment is created or destroyed:

```rust
// src/models/post.rs
#[model(crate = loco_rs::orm)]
#[has_many(comments: Comment, counter_cache = comments_count)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    #[column(default)]
    pub comments_count: i64,
}

// src/models/comment.rs
#[model(crate = loco_rs::orm)]
#[belongs_to(post: Post, counter_cache = comments_count)]
pub struct Comment {
    pub id: Id<Comment>,
    // ..
}
```

Add the column with a migration. It must be `NOT NULL DEFAULT 0`, which the generator writes for an integer column whose name ends in `_count`:

```sh
$ cargo loco generate migration AddCommentsCountToPosts comments_count:int!
$ cargo loco db migrate
```

```rust
let reloaded = post.reload().await?;
assert_eq!(reloaded.comments_count, 1); // after one Comment was created for it
```

If rows were written around the ORM (raw SQL, `insert_all`), recount them:

```rust
Post::counters([post.id])
    .reset(Post::comments)
    .update()
    .await?;
```

## 5. Decide what happens to the children

`dependent` on the `has_many` says what destroying the parent does to its children:

```rust no-syntax-check="an attribute line to paste on the struct"
#[has_many(comments: Comment, dependent = delete, counter_cache = comments_count)]
```

With `dependent = delete`, `post.destroy()` loads each comment and destroys it (so the comment's own callbacks and counter caches run) and then the post. `delete_all` is one `DELETE` statement and runs no callbacks, `nullify` sets the foreign key to `NULL`, and `restrict_with_error` refuses to destroy a parent that still has children. The full list and the rules for choosing between `dependent` and a database foreign-key constraint are in `loco-orm/docs/guide/associations.md` §3.3 and §8.1.

## 6. Point at more than one parent (polymorphic)

An attachment can belong to a post *or* a comment. Generate the model with the possible parents:

```sh
$ cargo loco generate model attachment name:string! 'attachable:morph{Post,Comment}'
```

Its migration has the column pair:

```rust
s.create_table("attachments", |t| {
    t.id();
    t.string("name");
    t.morph("attachable"); // attachable_type + attachable_id, and an index on both
    t.timestamps();
});
```

The model has `#[polymorphic(..)]` with the possible parents. Add the other side yourself, with `as = ..`:

```rust
// src/models/attachment.rs, with `use super::{comment::Comment, post::Post};`
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm, timestamps)]
pub struct Attachment {
    pub id: Id<Attachment>,
    #[validate(presence)]
    pub name: String,
    #[polymorphic(Post, Comment)]
    pub attachable: Attachable,
}

// src/models/post.rs, with `use super::attachment::{attachment, Attachment};`
#[model(crate = loco_rs::orm)]
#[has_many(attachments: Attachment, as = attachable)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

// src/models/comment.rs, with `use super::attachment::{attachment, Attachment};`
#[model(crate = loco_rs::orm)]
#[has_many(attachments: Attachment, as = attachable)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}
```

`as = ..` needs two imports from the other file: the struct `Attachment` and the module `attachment`, which `#[model]` makes next to it. Without the module the compiler says ``cannot find `attachment` in `super` ``.

<div class="infobox">
The <code>Attachable</code> enum that <code>#[polymorphic]</code> generates does not implement <code>Deserialize</code>, so a model with a polymorphic column cannot have <code>#[derive(serde::Deserialize)]</code>, and the generator leaves it out. When you add such a column to an existing model, remove the derive.
</div>

Create with an id (when the type is unambiguous) or the enum, and read in both directions:

```rust
Attachment::new()
    .set(Attachment::name, "cover.png")
    .set(Attachment::attachable, post.id)
    .create()
    .await?;
Attachment::new()
    .set(Attachment::name, "screenshot.png")
    .set(Attachment::attachable, Attachable::Comment(comment.id))
    .create()
    .await?;

let on_posts = Attachment::filter(Attachment::attachable.is_a::<Post>())
    .count()
    .await?;
let files = post.related(Post::attachments).all().await?;

let loaded = Attachment::query()
    .includes(Attachment::attachable)
    .order(Attachment::id)
    .all()
    .await?;
for file in &loaded {
    match file.attachable() {
        AttachableRecord::Post(p) => println!("{} on post {}", file.name, p.title),
        AttachableRecord::Comment(c) => println!("{} on comment {}", file.name, c.body),
    }
}
```

`Attachable` holds the id and `AttachableRecord` the loaded record; both are generated next to the model.

## 7. Where the rest is

Less common shapes are documented in the ORM guide, in `loco-orm/docs/guide/`:

| Shape | Where |
|---|---|
| single-table inheritance, delegated types | `associations.md` §5–6, `models-and-types.md` |
| composite primary and foreign keys | `associations.md` §4.2, `models-and-types.md` |
| `has_one .. through`, join models with columns of their own | `associations.md` §2.5, `associations-loading.md` §43 |
| nested attributes, saving a graph of records | `writes.md` |

## Verify

```sh
$ cargo test
```

**Result:** relations are declared once on the model, and every read goes through `related`, `includes` or `joins`, which the compiler checks against the declared names.

## Next

- [Validations and callbacks](/docs/how-to/model-validations-callbacks) on the models you just related.
- [Transactions and locking](/docs/how-to/transactions-locking) for writes that must succeed together.

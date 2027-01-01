---
title: Query data with typed conditions
description: Filter models with typed column conditions, combine them with & and |, build date ranges, and sort results with loco-orm.
sidebar:
  order: 2
---

**Goal:** filter rows from a model with loco-orm's typed conditions — `Post::title.eq(..)`, combined with `&` and `|` — instead of writing SQL by hand.

This assumes a working model (see [Add a model](/docs/how-to/add-model)). For the exhaustive operator list and exact signatures, see [Query DSL & pagination](/docs/reference/query-pagination).

## 1. Import the prelude

Every `#[model]` struct gets one typed constant per column (`Post::title`, `Post::created_at`, ...) and the query methods (`filter`, `find_by`, `order`, `all`, ...). The prelude brings in everything they need:

```rust
use loco_rs::prelude::*;
```

Calling a comparison on a column constant gives a `Cond<Post>`, which you pass to `.filter(..)` or `find_by(..)`. The value must have the column's type, so `Post::views.ge("10")` is a compile error, not a runtime one.

For tenant-owned data, declare `TenantModel` and add `.in_tenant(tenant_id)` to selects and bulk mutations. See [Row-level multi-tenancy](/docs/how-to/multi-tenancy).

## 2. Build a simple filter

```rust
use crate::models::user::User;

async fn first_user(db: &Db) -> orm::Result<Option<User>> {
    User::find_by(User::email.eq("user1@example.com")).on(db).await
}
```

The other samples on this page are the lines inside such a function. They run outside a request, so they name the database with `.on(&db)`. In a handler, a worker or a task, leave `.on(..)` out: the statement runs on the database in scope (see [how a query finds its database](/docs/explanation/finding-the-database)).

`find_by` returns `Option<User>`: not finding a row is an ordinary outcome. Add `.required()` after the `.await` to turn `None` into a not-found error (a 404 in a handler). A lookup you use often belongs on the model, like `User::find_by_email` in the starter's `src/models/user.rs`:

```rust
impl User {
    pub async fn find_by_email(email: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email.eq(email)).await
    }
}
```

## 3. Chain multiple conditions

Conditions combine with Rust's own operators — `&` (AND), `|` (OR), `!` (NOT) — and several `.filter(..)` calls AND together:

```rust
let published = Post::filter(Post::title.contains("loco") | Post::title.contains("Loco"))
    .filter(Post::views.gt(10))
    .filter(Post::published_at.is_not_null())
    .all()
    .on(&db)
    .await?;
```

Available operators (see the [reference](/docs/reference/query-pagination#operators) for the full table): `eq`/`ne`, `gt`/`ge`/`lt`/`le`, `between`, `in_list`/`not_in_list`, `is_null`/`is_not_null`, and on text columns `like`/`not_like`, `ilike`/`not_ilike`, `starts_with`/`ends_with`/`contains`. Note the spelling: `ge` and `le`, not `gte`/`lte`.

`contains`, `starts_with` and `ends_with` take the value literally, `%` and `_` included, and are **case-sensitive** on every database. For a case-insensitive search on user input, escape it yourself and use `ilike`:

```rust
let term = "100%"; // what the user typed
let pattern = format!("%{}%", orm::sanitize_like(term, '!'));
let found = Post::filter(Post::title.ilike(orm::LikePattern::new(pattern).escape('!')))
    .all()
    .on(&db)
    .await?;
```

`filter` also accepts an `Option<Cond<_>>` — `None` adds nothing — so optional query-string filters need no `if` chain:

```rust
#[derive(serde::Deserialize)]
pub struct SearchParams {
    pub title: Option<String>,
    pub since: Option<Timestamp>,
}

async fn search(params: &SearchParams, db: &Db) -> orm::Result<Vec<Post>> {
    Post::filter(params.title.as_deref().map(|t| Post::title.contains(t)))
        .filter(params.since.map(|t| Post::created_at.ge(t)))
        .all()
        .on(db)
        .await
}
```

To fold a list, use `Cond::all_of(list)` (AND) or `Cond::any_of(list)` (OR).

## 4. Filter a date range

There is no separate range builder: a range is two comparisons, or `between`.

```rust no-syntax-check="`from` and `to` are values the reader supplies"
// from <= created_at < to (half-open)
let cond = Post::created_at.ge(from) & Post::created_at.lt(to);

// from <= created_at <= to (BETWEEN, inclusive on both ends)
let cond = Post::created_at.between(from, to);

let posts = Post::filter(cond).all().on(&db).await?;
```

<div class="infobox">
Pick the bounds explicitly: <code>between</code> is inclusive at both ends, so for "everything on a given day" prefer the half-open <code>ge(start) &amp; lt(next_day)</code> form. For a single optional bound, pass <code>from.map(|f| Post::created_at.ge(f))</code> to <code>.filter(..)</code>.
</div>

## 5. Sort results

`order` takes a column (ascending) or a column with `.asc()` / `.desc()`; repeated calls append:

```rust
let recent = Post::filter(Post::title.contains("loco"))
    .order(Post::created_at.desc())
    .order(Post::id.desc())
    .all()
    .on(&db)
    .await?;
```

To let a caller pick the direction from a query-string parameter (e.g. `?sort=desc`), deserialize it into your own enum and map it onto the column:

```rust
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    Asc,
    Desc,
}

async fn sorted(direction: SortDirection, db: &Db) -> orm::Result<Vec<Post>> {
    let order = match direction {
        SortDirection::Asc => Post::created_at.asc(),
        SortDirection::Desc => Post::created_at.desc(),
    };
    Post::query().order(order).all().on(db).await
}
```

## 6. Name a query with a scope

A filter you use in more than one place belongs on the model. Mark it `#[scope]` in a `#[scopes]` impl block; it takes the query so far and returns the refined query, and chains like any other method:

```rust
#[scopes(crate = loco_rs::orm)]
impl Post {
    #[scope]
    pub fn visible(q: ModelQuery<Post>) -> ModelQuery<Post> {
        q.filter(Post::published_at.is_not_null())
    }

    #[scope]
    pub fn newest(q: ModelQuery<Post>) -> ModelQuery<Post> {
        q.order(Post::created_at.desc())
    }
}
```

```rust
use crate::models::post::PostScopes; // brings the chaining methods into scope

let latest = Post::visible().newest().limit(5).all().on(&db).await?;
let mine = Post::filter(Post::user_id.eq(user.id))
    .visible()
    .count()
    .on(&db)
    .await?;
```

<div class="infobox">
Write <code>ModelQuery&lt;Post&gt;</code>, not <code>Query&lt;Post&gt;</code>: inside an app, <code>Query</code> from the prelude is axum's request extractor. A scope can also take arguments after the query. A <em>default</em> scope (applied to every query of the model) is covered in <code>loco-orm/docs/guide/querying.md</code> §15 and §50.
</div>

## 7. Walk a large table in batches

`all` loads every matching row into memory. To process a whole table, walk it in primary-key order a slice at a time. `find_each` calls your closure per record; `find_in_batches` per slice:

```rust
let rows = Post::query()
    .batch_size(500)
    .find_each(async |post: Post| {
        println!("{}", post.title); // your own work on one post
        Ok(())
    })
    .on(&db)
    .await?;

Post::query()
    .batch_size(500)
    .find_in_batches(async |posts: Vec<Post>| {
        println!("got {} posts", posts.len());
        Ok(())
    })
    .on(&db)
    .await?;
```

`find_each` returns the number of rows it visited, and a closure error stops the walk. The default slice is 1000 rows.

The closure can read local variables. An `async` closure cannot change one; do that before the `async` block of a plain closure instead:

```rust
let mut words = 0;
Post::query()
    .find_each(|post: Post| {
        words += post.body.split_whitespace().count();
        async { Ok(()) }
    })
    .on(&db)
    .await?;
```

To change rows in slices instead of loading them, use `in_batches`, which hands you slices as relations you can update or delete:

```rust
let published = Post::filter(Post::published_at.is_null())
    .in_batches()
    .update_all(|c| c.set(Post::published_at, Some(loco_rs::clock::now())))
    .on(&db)
    .await?;
```

Start-and-finish bounds, reverse order and batches over a composite key are in `loco-orm/docs/guide/querying.md` §2.2 and §65. For paging a result for a client, see [Paginate results](/docs/how-to/paginate).

## Result

You have a typed `Cond<Post>` built from readable method calls and operators, checked against the model's column types at compile time, and it composes with `.filter()`, `.order()`, and — as the next guide shows — `.paginate()`.

## Next

- [Paginate results](/docs/how-to/paginate) using the query you just built.
- [Relate models](/docs/how-to/model-associations) to query across `has_many` and `belongs_to`.
- The rest of the query surface (grouping, aggregates, subqueries, raw SQL) is in `loco-orm/docs/guide/querying.md`.
- [Query DSL & pagination reference](/docs/reference/query-pagination) for every operator's exact SQL output.

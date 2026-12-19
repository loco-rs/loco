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

For tenant-owned data, enable the `multi-tenancy` feature, declare `TenantModel`, and add `.in_tenant(tenant_id)` to selects and bulk mutations. See [Row-level multi-tenancy](/docs/how-to/multi-tenancy).

## 2. Build a simple filter

```rust
let user = User::find_by(User::email.eq("user1@example.com")).on(&db).await?;
```

The samples on this page run outside a request, so they name the database with `.on(&db)`. In a handler, a worker or a task, leave `.on(..)` out: the statement runs on the database in scope (see [how a query finds its database](/docs/explanation/finding-the-database)).

`find_by` returns `Option<User>`: not finding a row is an ordinary outcome. Add `.required()` to turn `None` into a not-found error (a 404 in a handler). This is the pattern the starter app's `users` model uses for all of its lookups, e.g. `User::find_by_email` in `src/models/users.rs`:

```rust
impl User {
    pub async fn find_by_email(email: &str, db: &Db) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email.eq(email)).on(db).await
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

`contains`, `starts_with` and `ends_with` escape `%` and `_` in the value for you, and are **case-sensitive** on every database. For a case-insensitive search on user input, escape it yourself and use `ilike`:

```rust
let pattern = format!("%{}%", orm::sanitize_like(term, '!'));
let found = Post::filter(Post::title.ilike(orm::LikePattern::new(pattern).escape('!')))
    .all()
    .on(&db)
    .await?;
```

`filter` also accepts an `Option<Cond<_>>` — `None` adds nothing — so optional query-string filters need no `if` chain:

```rust
let posts = Post::query()
    .filter(params.title.as_deref().map(|t| Post::title.contains(t)))
    .filter(params.min_views.map(|v| Post::views.ge(v)))
    .all()
    .on(&db)
    .await?;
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
let recent = Post::filter(cond)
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

let order = match direction {
    SortDirection::Asc => Post::created_at.asc(),
    SortDirection::Desc => Post::created_at.desc(),
};
let posts = Post::query().order(order).all().on(&db).await?;
```

## Result

You have a typed `Cond<Post>` built from readable method calls and operators, checked against the model's column types at compile time, and it composes with `.filter()`, `.order()`, and — as the next guide shows — `.paginate()`.

## Next

- [Paginate results](/docs/how-to/paginate) using the query you just built.
- [Query DSL & pagination reference](/docs/reference/query-pagination) for every operator's exact SQL output.

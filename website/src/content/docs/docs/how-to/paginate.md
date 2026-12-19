---
title: Paginate query results
description: Page over a model query with paginate, accept page/page_size from a request with PaginationQuery, and return a Pager or the scaffold's Page<T> from a controller.
sidebar:
  order: 3
---

**Goal:** return a page of rows plus paging metadata (`total_pages`, `total_items`, ...) from a controller endpoint, instead of loading an entire table.

This builds on [Query data with typed conditions](/docs/how-to/query-data). For exact signatures and the `PagerMeta` shape, see [Query DSL & pagination](/docs/reference/query-pagination#pagination).

## 1. Accept pagination params in your request

`PaginationQuery` is a small, `#[serde(flatten)]`-friendly struct with two fields, `page` (1-based, default `1`) and `page_size` (default `25`). Flatten it into your controller's own query-params struct so callers can pass `?page=2&page_size=10` alongside your own filters:

```rust
use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ListQueryParams {
    pub title: Option<String>,
    #[serde(flatten)]
    pub pagination: PaginationQuery,
}
```

## 2. Paginate a model query

`.paginate(page, page_size, db)` is a terminal on every query, like `.all(db)`. Build the query with your filters and order first, then page it:

```rust
pub async fn list(
    State(ctx): State<AppContext>,
    Query(params): Query<ListQueryParams>,
) -> Result<Response> {
    let page = Post::query()
        .filter(params.title.as_deref().map(|t| Post::title.contains(t)))
        .order(Post::id)
        .paginate(params.pagination.page, params.pagination.page_size, &ctx.db)
        .await?;

    format::json(Pager::from(page.map(PostDto::from)))
}
```

`filter` takes an `Option<Cond<_>>`, so an absent `?title=` adds no condition. Always give the query an `order` — without one, the database is free to return rows in a different order on each page.

## 3. Paginate a pre-built query

Because `paginate` is just a terminal, there is nothing special about a query you composed elsewhere — a model method that returns the query, joins, eager loads with `.with(..)`:

```rust
let page = Post::filter(Post::user_id.eq(user_id))
    .order(Post::created_at.desc())
    .paginate(2, 25, &ctx.db)
    .await?;
```

## 4. What you get back

`paginate` returns `orm::Result<orm::Page<T>>`:

```rust
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u64,
    pub page_size: u64,
    pub total_items: u64,
    pub total_pages: u64,
}
```

`Pager::from(page)` turns it into the framework's response envelope, `Pager<Vec<T>>` with a `PagerMeta`. Returning it from a controller (e.g. via `format::json(..)`) serializes to:

```json
{
  "results": [ { "id": 1, "title": "..." }, ... ],
  "pagination": { "page": 2, "page_size": 25, "total_pages": 4, "total_items": 87 }
}
```

Map the items onto a DTO before you serialize — `page.map(PostDto::from)` — rather than putting the model itself on the wire.

## 5. The scaffold's typed envelope

A generated `list` handler answers with `Page<T>` (`src/dtos/common.rs`), not `Pager` directly, because the typed React frontend needs a `ts-rs`-exported type and a flat body is easier to consume:

```json
{
  "items": [ { "id": 1, "title": "..." } ],
  "page": 2,
  "page_size": 25,
  "total_pages": 4,
  "total_items": 87
}
```

The metadata field names are `PagerMeta`'s, so there is one pagination vocabulary in the app whichever envelope a handler returns. Build it from a paginated query rather than by hand — that is what keeps the two in step:

```rust
let page = Post::query()
    .order(Post::id)
    .paginate(pagination.page, pagination.page_size, &ctx.db)
    .await?;

Ok(Json(Page::from_orm(page)))
```

`Page::from_orm` maps each model through `T: From<M>` — the `impl From<Post> for PostDto` the scaffold already generates.

## Result

A request like `GET /posts?page=2&page_size=10&title=loco` returns exactly one page of matching rows plus enough metadata for a client to render "page 2 of 4" or build next/prev links — without loading the whole table or hand-writing `OFFSET`/`LIMIT` math. `page` is 1-based on the way in; `paginate` treats `0` as `1` and a `page_size` of `0` as `1`.

## Next

- [Query DSL & pagination reference](/docs/reference/query-pagination) for `PaginationQuery`'s exact defaults and the `paginate` signature.
- [Query data](/docs/how-to/query-data) for building the conditions you filter on.

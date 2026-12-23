---
title: Query DSL & pagination
description: loco-orm's typed conditions, ordering and pagination, the Pager response types, and the model-layer error/Authenticable types.
sidebar:
  order: 10
---

Loco's ORM is loco-orm, re-exported as `loco_rs::orm` and brought into scope by `use loco_rs::prelude::*;`. A query is a value of type `Query<M>` (exported in the prelude a second time as `ModelQuery<M>`, so it does not clash with axum's `Query` extractor), built by chaining methods off a `#[model]` struct and run by awaiting a terminal (`all`, `first`, `find_by`, `count`, `paginate`, ...) on the database in scope (or one you name with `.on(&db)`). Conditions are typed values, `Cond<M>`, produced by calling a comparison on a column constant (`Post::title.eq("Hello")`). This page documents the condition operators, ordering, tenant scoping, the pagination types, and the model-layer `ModelError`/`ModelResult`/`Authenticable` types model code returns. loco-orm's own guide (`loco-orm/docs/guide/querying.md`) is the exhaustive reference for joins, grouping, subqueries and the rest.

Everything here, the tenant helpers included, needs a database feature: `sqlite` (on by default) or `postgres`. Either one brings in `loco-orm` and `sqlx`.

## Tenant scoping

Two traits are re-exported from `loco_rs::model` and the prelude (`src/model/tenant.rs`):

| Trait | Implemented by | Purpose |
|---|---|---|
| `TenantModel` | The application, for each tenant-owned model | Declares `type TenantId` (the tenant column's value type) and `const TENANT_COLUMN: &'static str`. A column name that names no column of the model makes the condition match nothing (fails closed). |
| `TenantQueryExt` | Loco, for `Query<M>` where `M: TenantModel` | Adds `in_tenant(tenant_id)`, an equality filter on the declared tenant column. |

```rust
#[model(crate = loco_rs::orm)]
pub struct Note {
    pub id: Id<Note>,
    pub tenant_id: i64,
    pub title: String,
}

impl TenantModel for Note {
    type TenantId = i64;
    const TENANT_COLUMN: &'static str = "tenant_id";
}

fn notes_of(tenant: i64) -> ModelQuery<Note> {
    Note::query().in_tenant(tenant)
}
```

The scope is explicit rather than stored in thread-local or request-global state, so it can be passed between executor threads and used outside HTTP. Writes inherit it: a record created through a scoped query (`Note::query().in_tenant(id).create(..)`) gets the tenant column from the scope, and `update_all` / `delete_all` on a scoped query touch only that tenant's rows. A query without `in_tenant` is visibly unscoped, which is how intentional cross-tenant operations are written. See [Add row-level multi-tenancy](/docs/how-to/multi-tenancy) for feature configuration, trusted tenant resolution, and scoped reads and writes.

## Conditions

`Model::filter(cond)` starts a query with a condition; `.filter(cond)` on a query adds one (several `filter` calls are ANDed). `filter` also accepts `Option<Cond<_>>`, where `None` adds nothing — the idiom for optional search parameters.

### Operators

Every operator is a method on a column constant (or any expression), returning `Cond<M>`. Values are always bound parameters, typed by the column.

| Operator | Method | SQL produced |
|---|---|---|
| Equals | `col.eq(v)` | `col = ?` |
| Equals, or `IS NULL` for `None` | `col.is(opt)` | `col = ?` / `col IS NULL` |
| Not equals | `col.ne(v)` | `col <> ?` |
| Greater than | `col.gt(v)` | `col > ?` |
| Greater than or equal | `col.ge(v)` | `col >= ?` |
| Less than | `col.lt(v)` | `col < ?` |
| Less than or equal | `col.le(v)` | `col <= ?` |
| Between | `col.between(a, b)` | `col BETWEEN ? AND ?` (inclusive) |
| In list | `col.in_list(values)` | `col IN (...)`; an empty list matches nothing and sends no statement |
| Not in list | `col.not_in_list(values)` | `col NOT IN (...)` |
| Is null | `col.is_null()` | `col IS NULL` |
| Is not null | `col.is_not_null()` | `col IS NOT NULL` |
| Like | `col.like(pattern)` | `col LIKE ?` — the caller writes `%`/`_` wildcards |
| Not like | `col.not_like(pattern)` | `col NOT LIKE ?` |
| Case-insensitive like | `col.ilike(pattern)` / `col.not_ilike(pattern)` | `ILIKE` on PostgreSQL, `lower(col) LIKE lower(?)` on SQLite |
| Starts with | `col.starts_with(s)` | `col LIKE 's%'`, with `s` escaped |
| Ends with | `col.ends_with(s)` | `col LIKE '%s'`, with `s` escaped |
| Contains | `col.contains(s)` | `col LIKE '%s%'`, with `s` escaped |

There is no `gte`/`lte` spelling and no `not_between`; write `!col.between(a, b)` for the latter. A date range is `col.between(from, to)` (inclusive), `col.ge(from) & col.lt(to)` (half-open), or `col.in_range(range)` with any Rust range (`a..=b` is `BETWEEN`, `a..b` is `>= a AND < b`, `a..` is `>= a`).

`starts_with`/`ends_with`/`contains` escape the literal, so a user typing `100%` searches for those four characters, but they are **case-sensitive on both PostgreSQL and SQLite**. For a case-insensitive search box, escape the input yourself and use `ilike`:

```rust
use loco_rs::orm::{sanitize_like, LikePattern};

let pattern = LikePattern::new(format!("%{}%", sanitize_like(term, '!'))).escape('!');
let posts = Post::filter(Post::title.ilike(pattern)).all().await?;
```

### AND, OR, NOT

Conditions combine with Rust's own operators, so precedence and parentheses are Rust's:

```rust
let q = Post::filter(
    (Post::published.eq(true) | Post::author_id.eq(me)) & !Post::title.starts_with("Draft"),
);
```

To fold a list, use `Cond::all_of(list)` (AND; an empty list is `Cond::always()`) or `Cond::any_of(list)` (OR; an empty list is `Cond::never()`, which matches nothing). A named condition is an ordinary function returning `Cond<Post>`.

## Ordering

`order` appends, `reorder` replaces:

```rust
let q = Post::query().order(Post::created_at);                    // ascending
let q = Post::query().order(Post::published_at.desc());
let q = q.order(Post::id.desc());                                 // tie-breaker, appended
let q = Post::query().order(Post::title.asc().nulls_last());
```

There is no separate sort-direction enum: to sort from a query-string parameter, match on it and call `.asc()` or `.desc()`.

## Pagination

`paginate(page, page_size)` exists on every query and on every model (`Post::paginate(page, page_size)`, in primary-key order). It runs two statements — the total count, then one page — and returns `orm::Page<T>`:

```rust
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u64,        // starting at 1
    pub page_size: u64,
    pub total_items: u64,
    pub total_pages: u64,
}
```
(`loco-orm/src/query.rs`)

Pages are **1-based**. Page 0 is treated as page 1 and a page size of 0 as 1, so a bad query string never becomes an error. `Page::map(f)` converts every item (model → view) and keeps the counts. If the query has no `order`, a primary-key order is added so pages are stable.

### `PaginationQuery`

The request side, in the prelude (`src/controller/views/pagination.rs`):

```rust
pub struct PaginationQuery {
    pub page_size: u64, // default 25
    pub page: u64,      // default 1, 1-based
}
```

- Both fields go through a custom `deserialize_pagination_filter` that parses a **string** into `u64` — a workaround for a `serde_urlencoded` bug where numeric query-string params don't deserialize directly to integers. This makes `PaginationQuery` safe to use as a `#[serde(flatten)]` field inside an axum `Query<T>` extractor struct:

  ```rust
  #[derive(Debug, Deserialize)]
  pub struct ListQueryParams {
      pub title: Option<String>,
      #[serde(flatten)]
      pub pagination: PaginationQuery,
  }
  ```

- A `page_size` in a request that is above `server.max_page_size` (default 100, `0` for no maximum) is lowered to it. A `PaginationQuery` that your code builds, and `paginate` itself, have no maximum.
- `PaginationUpTo<MAX>` is a `PaginationQuery` whose maximum is `MAX` instead of the setting: `Query(p): Query<PaginationUpTo<1000>>`, then `p.page` and `p.page_size`.
- `PaginationQuery::page(page: u64) -> Self` — the given page with the default page size.
- `impl Default for PaginationQuery` — `page_size = 25`, `page = 1`.

### Keyset pagination

`Query::keyset(&keyset)` orders by a keyset, `.after(cursor)` starts after a row, and `.limit(n).page(cursor_of)` returns the rows and the next cursor. `limit` takes the number it is given: when the number comes from a request, read it with `PaginationQuery` or `PaginationUpTo` so it has a maximum. loco-orm's guide (`loco-orm/docs/guide/querying.md`) describes keysets in full.

### `Pager<T>` and `PagerMeta`

The response side, also in the prelude:

```rust
pub struct Pager<T> {
    pub results: T,
    #[serde(rename = "pagination")]
    pub info: PagerMeta,
}

pub struct PagerMeta {
    pub page: u64,
    pub page_size: u64,
    pub total_pages: u64,
    pub total_items: u64,
}
```

`impl From<orm::Page<T>> for Pager<Vec<T>>` maps `items` to `results` and carries the counts over, so `Pager::from(page)` (or `page.into()`) is the whole conversion. The wire shape is `{"results": [..], "pagination": {"page", "page_size", "total_pages", "total_items"}}`.

A list handler, end to end:

```rust
async fn list(Query(p): Query<PaginationQuery>) -> Result<Response> {
    let page = Post::query()
        .order(Post::id)
        .paginate(p.page, p.page_size)
        .await?
        .map(PostView::from);
    format::json(Pager::from(page))
}
```

Scaffolded apps answer with their own typed envelope instead, `views::common::Page<T>` built with `Page::from_orm(page)`, whose fields are `items` plus the same four `PagerMeta` names.

## Model-layer error types

`src/model/mod.rs` — the error type returned by model/authn code (distinct from the crate-wide `loco_rs::errors::Error`; see the [error model reference](/docs/reference/errors)). Model methods may equally return `orm::Result<T>` (loco-orm's own error); both convert into the crate-wide `Error` with `?`.

### `ModelError` / `ModelResult`

```rust
pub enum ModelError {
    EntityAlreadyExists,
    EntityNotFound,
    Validation(ModelValidationErrors),          // #[from]
    #[cfg(feature = "auth")]
    Jwt(auth::jwt::JWTError),                   // #[from]
    Orm(Box<loco_orm::Error>),                  // any other ORM error
    Any(Box<dyn std::error::Error + Send + Sync>), // #[from]
    Message(String),
}

pub type ModelResult<T, E = ModelError> = std::result::Result<T, E>;
```

`impl From<loco_orm::Error> for ModelError` files the ORM's `NotFound` under `EntityNotFound`, `UniqueViolation` under `EntityAlreadyExists` and `Validation` under `Validation`; every other ORM error becomes `Orm(..)`. So `?` on a loco-orm call inside a `ModelResult` function works and keeps the 404/409/422 mapping.

`ModelError` is `#[non_exhaustive]`, like the crate-wide `Error`, so downstream matches require a wildcard arm. `Jwt` only exists when the `auth` feature is enabled.

Constructors:

| Fn | Signature |
|---|---|
| `ModelError::wrap` | `#[must_use] fn wrap(err: impl std::error::Error + Send + Sync + 'static) -> Self` — builds `Any(Box::new(err))` |
| `ModelError::to_msg` | `#[must_use] fn to_msg(err: impl std::error::Error + Send + Sync + 'static) -> Self` — builds `Message(err.to_string())` |
| `ModelError::msg` | `#[must_use] fn msg(s: &str) -> Self` — builds `Message(s.to_string())` |

`loco_rs::errors::Error` itself has a `Model(#[from] crate::model::ModelError)` variant (with a database feature), so a `ModelError` returned from a model method converts automatically into the crate-wide `Error` at a controller boundary via `?`.

### `Authenticable`

```rust
#[async_trait]
pub trait Authenticable: Clone {
    async fn find_by_api_key(api_key: &str, db: &Db) -> ModelResult<Self>;
    async fn find_by_claims_key(claims_key: &str, db: &Db) -> ModelResult<Self>;
}
```
(`src/model/mod.rs`)

A user model implements `Authenticable` so the `JWTWithUser` and `ApiToken` extractors (under `prelude::auth`, feature `auth`) can look the caller up. (The generated `User` implements [`SessionUser`](/docs/how-to/jwt-auth) instead, which `CurrentUser` uses.) In `Authenticable`, `find_by_claims_key` resolves a JWT's claims subject to a model instance; `find_by_api_key` resolves a bearer/API-key header the same way. Both are `async` (the trait itself is `#[async_trait]`) and return `ModelResult<Self>`, so a lookup failure surfaces as a `ModelError` (typically `EntityNotFound`).

Model errors, `Authenticable` and the two tenant traits are re-exported from `loco_rs::prelude` with a database feature.

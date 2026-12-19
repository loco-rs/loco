---
title: Add row-level multi-tenancy
description: Enable tenant scoping for loco-orm queries and safely assign tenant keys when creating records.
sidebar:
  order: 3
---

**Goal:** isolate tenant-owned rows in one shared database while keeping the active tenant explicit in application code.

Loco provides two opt-in traits: `TenantModel` names a model's tenant column, and `TenantQueryExt::in_tenant` confines a query to one tenant. Writes made through a scoped query inherit the scope, so the same call also assigns the tenant on creation. The tenant ID is passed explicitly, so these helpers do not depend on request-global or thread-local state.

## 1. Enable the feature

Add `multi-tenancy` to the features of your existing `loco-rs` dependency:

```toml
loco-rs = { version = "1", features = ["multi-tenancy"] }
```

This feature is disabled by default and enables `with-db`. It makes the traits available from both `loco_rs::model` and `loco_rs::prelude`.

## 2. Mark tenant-owned models

Generate a tenant table and a resource with a tenant foreign key, then apply the migrations:

```sh
$ cargo loco generate model tenants name:string!
$ cargo loco generate model documents title:string! tenant:references
$ cargo loco db migrate
```

Implement `TenantModel` next to the `#[model]` struct in `src/models/documents.rs`:

```rust
use loco_rs::prelude::*;

impl TenantModel for Document {
    type TenantId = Id<Tenant>;
    const TENANT_COLUMN: &'static str = "tenant_id";
}
```

`TenantId` must match the type of the tenant field on the struct, such as `Id<Tenant>`, `i64`, `Uuid`, or `String`. Only implement the trait on tenant-owned models. A `TENANT_COLUMN` that names no column of the model makes every scoped query match nothing (and logs an error), so a typo fails closed. Use migrations to add indexes and composite unique constraints for tenant-specific values, such as `(tenant_id, title)` when document titles must be unique within a tenant.

## 3. Resolve a trusted tenant

Resolve the tenant from authenticated data, then verify membership before running a scoped query. Do not trust a tenant ID from a path, header, or request body on its own.

Tenant resolution and permissions remain application policy. A resolver might use a URL slug, subdomain, JWT claim, or API-key relationship, but must authorize the caller for that tenant. In the examples below, `tenant_id` is the result of this check. Workers can carry the tenant ID in their serializable arguments and validate access when the job runs.

## 4. Scope reads

`in_tenant` is a query builder method, so it composes with ordinary filters, ordering, and terminals:

```rust
let documents = Document::query()
    .in_tenant(tenant_id)
    .all(&ctx.db)
    .await?;

let document = Document::query()
    .in_tenant(tenant_id)
    .find(Id::new(document_id), &ctx.db)
    .await?;
```

The generated SQL includes `documents.tenant_id = ?`; a valid ID from another tenant therefore behaves like a missing row (`NotFound`, which a handler turns into 404).

## 5. Assign the tenant on creation

Create through a scoped query, the way Rails' `where(..).create` works. The query's equality conditions fill in the tenant column:

```rust
let document = Document::query()
    .in_tenant(tenant_id)
    .create(Document::new().set(Document::title, params.title), &ctx.db)
    .await?;
```

A value you set explicitly on the new row wins over the scope, so never copy a tenant ID from request data into the builder; let the scope supply it.

## 6. Scope updates and deletes

Use scoped bulk writes when changing or deleting an existing tenant-owned row. Loading a row and calling `.change()...update(db)` or `.destroy(db)` on it scopes only by its primary key, which is safe only if the row was loaded through `in_tenant`.

```rust
let updated = Document::filter(Document::id.eq(Id::new(document_id)))
    .in_tenant(tenant_id)
    .change()
    .set(Document::title, params.title)
    .update_all(&ctx.db)
    .await?;

let deleted = Document::filter(Document::id.eq(Id::new(document_id)))
    .in_tenant(tenant_id)
    .delete_all(&ctx.db)
    .await?;
```

Both return the number of rows written; check it when your endpoint must distinguish success from a missing or cross-tenant ID. Like Rails' `update_all`, the bulk update does not stamp `updated_at`.

## Scope and limitations

These traits do not automatically scope every database operation. A query without `.in_tenant(...)` remains unscoped, which is useful for authorized cross-tenant administration, reporting, and migrations. Audit tenant-owned queries for the filter.

`in_tenant` filters the queried model only; it does not scope joined or preloaded tables or validate referenced rows. Validate that related records belong to the same tenant and enforce this in the database where possible. Build mutation fields explicitly so clients cannot change tenant ownership through updates. The helpers do not install database row-level security or provide membership, role, or subscription management.

## Next

- [Query data](/docs/how-to/query-data) for filters that compose with tenant scope.
- [Add a model](/docs/how-to/add-model) for generated models and migrations.
- [Add middleware](/docs/how-to/add-middleware) if tenant and permission resolution should be shared by a route group.

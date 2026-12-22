//! Explicit tenant scoping for loco-orm models and queries.
//!
//! Requires the opt-in `multi-tenancy` feature.
//!
//! A tenant-owned model names its tenant column once, in [`TenantModel`]. Every query that
//! should be confined to one tenant says so at the call site with
//! [`TenantQueryExt::in_tenant`]. The scope is explicit: there is no request-global "current
//! tenant", so nothing can leak between asynchronous requests, and a query without
//! `in_tenant` is visibly unscoped.
//!
//! Writes inherit the scope the way Rails' `where(..).create` does: a record created through
//! a tenant-scoped query (`Note::query().in_tenant(id).create(..)`) gets the tenant column
//! from the scope, and `update_all` / `delete_all` on a scoped query touch only that tenant's
//! rows.
//!
//! ```rust
//! use loco_rs::prelude::*;
//!
//! #[model]
//! pub struct Note {
//!     pub id: Id<Note>,
//!     pub tenant_id: i64,
//!     pub title: String,
//! }
//!
//! impl TenantModel for Note {
//!     type TenantId = i64;
//!     const TENANT_COLUMN: &'static str = "tenant_id";
//! }
//!
//! fn notes_of(tenant: i64) -> ModelQuery<Note> {
//!     Note::query().in_tenant(tenant)
//! }
//! # fn main() {}
//! ```

use loco_orm::{model::DynColumn, types::SqlType, Cond, Model, Query};

/// Marks a loco-orm model as tenant-owned.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `TenantModel`",
    label = "this model must implement `TenantModel`",
    note = "implement `TenantModel` for the model, naming its tenant column and `TenantId` type"
)]
pub trait TenantModel: Model {
    /// The value type stored in the model's tenant column.
    type TenantId: SqlType;

    /// The database name (or field name) of the column that isolates rows by tenant.
    const TENANT_COLUMN: &'static str;

    /// The condition `tenant_column = tenant_id`.
    ///
    /// A `TENANT_COLUMN` that names no column of the model matches no rows, so a
    /// misconfigured model fails closed instead of exposing every tenant's data.
    #[must_use]
    fn tenant_condition(tenant_id: Self::TenantId) -> Cond<Self>
    where
        Self: Sized,
    {
        DynColumn::<Self>::named(Self::TENANT_COLUMN).map_or_else(
            || {
                tracing::error!(
                    model = std::any::type_name::<Self>(),
                    column = Self::TENANT_COLUMN,
                    "TenantModel::TENANT_COLUMN names no column of the model; the query matches nothing"
                );
                Cond::never()
            },
            |column| column.eq(tenant_id),
        )
    }
}

/// Adds an explicit tenant filter to a tenant-owned model's queries.
///
/// Only the queried model is filtered; joined or preloaded rows are not scoped.
/// Callers must authorize the tenant themselves.
pub trait TenantQueryExt: Sized {
    /// The tenant-owned model queried by this builder.
    type Model: TenantModel;

    /// Restricts this query to one tenant.
    #[must_use]
    fn in_tenant(self, tenant_id: <Self::Model as TenantModel>::TenantId) -> Self;
}

impl<T, L> TenantQueryExt for Query<T, T, L>
where
    T: TenantModel,
{
    type Model = T;

    fn in_tenant(self, tenant_id: T::TenantId) -> Self {
        self.filter(T::tenant_condition(tenant_id))
    }
}

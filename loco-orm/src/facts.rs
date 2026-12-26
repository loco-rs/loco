//! What a model is, as plain data.
//!
//! Every function generic over a model is compiled once per model in the application's own
//! crate. The helpers that read only a model's constants take [`Facts`] instead, so one copy,
//! compiled with this crate, serves every model.

use std::any::TypeId;

use crate::model::{ColumnInfo, Model, StaticSql};

/// The constants of a model the shared helpers read.
pub(crate) struct Facts {
    pub(crate) name: &'static str,
    pub(crate) table: &'static str,
    pub(crate) columns: &'static [ColumnInfo],
    pub(crate) created_at: &'static [&'static str],
    pub(crate) updated_at: &'static [&'static str],
    pub(crate) record_timestamps: bool,
    pub(crate) lock_version: Option<&'static str>,
    pub(crate) soft_delete: Option<&'static str>,
    pub(crate) select_star: bool,
    pub(crate) implicit_order: &'static [&'static str],
    pub(crate) implicit_order_only: bool,
    pub(crate) composite_order: &'static [&'static str],
    pub(crate) required: &'static [&'static str],
    pub(crate) required_as: &'static [(&'static str, &'static str, bool)],
    /// The relations a new record must have ([`Model::PRESENT_RELATIONS`], [`Model::REQUIRED_RELATIONS`]).
    pub(crate) present_relations: &'static [&'static str],
    pub(crate) required_relations: &'static [&'static str],
    pub(crate) sized_relations: &'static [crate::write::Size],
    pub(crate) static_sql: fn() -> Option<&'static StaticSql>,
    pub(crate) type_id: TypeId,
}

impl Facts {
    const fn new<M: Model>() -> Self {
        Self {
            name: M::NAME,
            table: M::TABLE,
            columns: M::COLUMNS,
            created_at: M::CREATED_AT,
            updated_at: M::UPDATED_AT,
            record_timestamps: M::RECORD_TIMESTAMPS,
            lock_version: M::LOCK_VERSION,
            soft_delete: M::SOFT_DELETE,
            select_star: M::SELECT_STAR,
            implicit_order: M::IMPLICIT_ORDER,
            implicit_order_only: M::IMPLICIT_ORDER_ONLY,
            composite_order: M::COMPOSITE_ORDER,
            required: M::REQUIRED,
            required_as: M::REQUIRED_AS,
            present_relations: M::PRESENT_RELATIONS,
            required_relations: M::REQUIRED_RELATIONS,
            sized_relations: M::SIZED_RELATIONS,
            static_sql: M::__static_sql,
            type_id: TypeId::of::<M>(),
        }
    }
}

/// The facts of `M`, built by the compiler.
#[inline(always)]
pub(crate) const fn facts<M: Model>() -> &'static Facts {
    const { &Facts::new::<M>() }
}

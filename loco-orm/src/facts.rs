//! What a model is, as plain data.
//!
//! Every function generic over a model is compiled once per model in the application's own
//! crate. The helpers that read only a model's constants take [`Facts`] instead, so one copy,
//! compiled with this crate, serves every model.

use std::any::TypeId;
use std::future::Future;
use std::pin::Pin;

use crate::error::{Error, Result};
use crate::model::{ColumnInfo, Model, StaticSql};

/// The constants of a model the shared helpers read.
#[allow(
    clippy::struct_excessive_bools,
    reason = "one constant of the model each"
)]
pub struct Facts {
    pub(crate) name: &'static str,
    pub(crate) table: &'static str,
    pub(crate) columns: &'static [ColumnInfo],
    pub(crate) created_at: &'static [&'static str],
    pub(crate) updated_at: &'static [&'static str],
    pub(crate) record_timestamps: bool,
    pub(crate) lock_version: Option<&'static str>,
    pub(crate) soft_delete: Option<&'static str>,
    /// Whether a column is `#[column(readonly)]`.
    pub(crate) readonly: bool,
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
            readonly: has_readonly(M::COLUMNS),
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

/// Whether an update may not write `column`: it is declared `#[column(readonly)]`. (A generated
/// column is refused by the database.)
const fn is_readonly(column: &ColumnInfo) -> bool {
    column.readonly && !column.generated
}

const fn has_readonly(columns: &[ColumnInfo]) -> bool {
    let mut at = 0;
    while at < columns.len() {
        if is_readonly(&columns[at]) {
            return true;
        }
        at += 1;
    }
    false
}

impl Facts {
    /// Whether an update may not write the column `name`.
    pub(crate) fn is_readonly(&self, name: &str) -> bool {
        self.readonly && crate::model::column_info(self.columns, name).is_some_and(is_readonly)
    }

    /// [`Error::ReadonlyAttribute`] when an update may not write one of `names`.
    pub(crate) fn writable<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Result<()> {
        if !self.readonly {
            return Ok(());
        }
        match names.into_iter().find(|name| self.is_readonly(name)) {
            Some(name) => Err(Error::ReadonlyAttribute {
                model: self.name,
                name: name.to_owned(),
            }),
            None => Ok(()),
        }
    }
}

/// The future of a branch few models or relations take, boxed. A branch on a constant is not compiled where it
/// is not taken, unless it awaits: the code after the `await` is an entry of the future of its own, and
/// brings the awaited one along for every model.
pub(crate) fn rare<'a, T>(
    future: impl Future<Output = T> + Send + 'a,
) -> Pin<Box<dyn Future<Output = T> + Send + 'a>> {
    Box::pin(future)
}

/// The facts of `M`, built by the compiler.
#[inline(always)]
pub const fn facts<M: Model>() -> &'static Facts {
    const { &Facts::new::<M>() }
}

//! `Model.new(..)` as a value (D403): an unsaved record that compares the way Rails'
//! `ActiveRecord::Core#==` does.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::error::Result;
use crate::exec::Executor;
use crate::model::Model;
use crate::types::{Bind, LogicalType};

static NEXT: AtomicU64 = AtomicU64::new(1);

/// An unsaved record: one value per column of `M`, in column order. A column the create
/// shape did not set holds the table's literal default (read once per pool through schema
/// reflection, left out of the statement hooks, and forgotten by
/// [`Db::clear_schema_cache`](crate::exec::Db::clear_schema_cache) and after a migration
/// run), else NULL.
///
/// `==` is Rails': the same instance, or the same model with a key that is set on every
/// part and equal. Two `Topic.new` are therefore unequal; two records with the same
/// non-NULL key are equal. It has no `Eq`: a record is not equal to itself without a key
/// only by identity, which a clone keeps.
#[derive(Clone, Debug)]
pub struct Unsaved<M: Model> {
    binds: Vec<Bind>,
    instance: u64,
    model: PhantomData<fn() -> M>,
}

impl<M: Model> Unsaved<M> {
    pub(crate) async fn build<E: Executor>(
        values: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> Result<Self> {
        let defaults = defaults::<M, E>(db).await?;
        let binds = M::COLUMNS
            .iter()
            .map(|column| {
                if let Some((_, bind)) = values.iter().rev().find(|(name, _)| *name == column.name)
                {
                    return bind.clone();
                }
                defaults
                    .iter()
                    .find(|(name, _)| name == column.name)
                    .and_then(|(_, text)| parse(column.logical, text))
                    .unwrap_or(Bind::Null(column.logical))
            })
            .collect();
        Ok(Self {
            binds,
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            model: PhantomData,
        })
    }

    /// Rails' `inspect` of the new record: `#<Topic id: nil, title: nil, ..>` (see
    /// [`crate::inspect`]).
    #[must_use]
    pub fn inspect(&self) -> String {
        crate::inspect::record::<M>(&self.binds)
    }

    /// Rails' `full_inspect`: every column, whatever `attributes_for_inspect` lists.
    #[must_use]
    pub fn full_inspect(&self) -> String {
        crate::inspect::text::<M>(&crate::inspect::lines::<M>(&self.binds, None, &|_, s| s))
    }

    /// Ruby's `PP.pp` of the new record (see [`Model::pretty_print`]).
    #[must_use]
    pub fn pretty_print(&self) -> String {
        let listed = crate::inspect::listed::<M>();
        let lines = crate::inspect::lines::<M>(&self.binds, listed.as_deref(), &|_, s| s);
        crate::inspect::pretty::<M>(std::ptr::from_ref(self) as usize, &lines)
    }

    /// The column values in `M::COLUMNS` order, NULL as `Bind::Null`.
    #[doc(hidden)]
    #[must_use]
    pub fn __binds(&self) -> Vec<Bind> {
        self.binds.clone()
    }
}

impl<M: Model> PartialEq for Unsaved<M> {
    fn eq(&self, other: &Self) -> bool {
        if self.instance == other.instance {
            return true;
        }
        let keys: Vec<usize> = M::COLUMNS
            .iter()
            .enumerate()
            .filter(|(_, c)| c.primary_key)
            .map(|(at, _)| at)
            .collect();
        !keys.is_empty()
            && keys.iter().all(|&at| {
                !matches!(self.binds[at], Bind::Null(_)) && self.binds[at] == other.binds[at]
            })
    }
}

/// The literal default of each column of the table that has one.
async fn defaults<M: Model, E: Executor>(db: &E) -> Result<Arc<Vec<(String, String)>>> {
    if let Some(cached) = db
        .__hooks()
        .and_then(|hooks| hooks.cached_defaults(M::TABLE))
    {
        return Ok(cached);
    }
    let read: Vec<(String, String)> = crate::migrate::reflect::SchemaReader::internal(db)
        .columns_if_exists(M::TABLE)
        .await?
        .into_iter()
        .filter_map(|c| c.default_text().map(|t| (c.name.clone(), t.to_owned())))
        .collect();
    let read = Arc::new(read);
    if let Some(hooks) = db.__hooks() {
        hooks.store_defaults(M::TABLE, read.clone());
    }
    Ok(read)
}

/// A literal default read as the column's type; `None` for one this cannot read (the column
/// is then NULL, as an expression default is).
fn parse(logical: LogicalType, text: &str) -> Option<Bind> {
    Some(match logical {
        LogicalType::Bool => Bind::Bool(matches!(text, "1" | "t" | "true" | "TRUE")),
        LogicalType::SmallInt => Bind::I16(text.parse().ok()?),
        LogicalType::Integer => Bind::I32(text.parse().ok()?),
        LogicalType::BigInt => Bind::I64(text.parse().ok()?),
        LogicalType::Real => Bind::F32(text.parse().ok()?),
        LogicalType::Double => Bind::F64(text.parse().ok()?),
        LogicalType::Decimal => Bind::Decimal(text.parse().ok()?),
        LogicalType::Text => Bind::Text(text.to_owned()),
        _ => return None,
    })
}

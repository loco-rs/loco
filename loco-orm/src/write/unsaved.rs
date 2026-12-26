//! `Model.new(..)` as a value: an unsaved record that compares the way Rails'
//! `ActiveRecord::Core#==` does.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::error::Result;
use crate::exec::Executor;
use crate::inspect::StandIn;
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
/// non-NULL key are equal. A record is equal to itself (and to its clones) by identity, so
/// `==` is an equivalence and `Unsaved` is `Eq` and `Hash` (Rails `eql?` and `hash`).
#[derive(Clone)]
pub struct Unsaved<M: Model> {
    binds: Vec<Bind>,
    /// What each column held before the shape's values: the table's default, else NULL. A column
    /// that differs from this is `changed` (Rails `changed` of a new record).
    base: Vec<Bind>,
    /// The `#[transient]` attributes, after the columns (set by the create shape, else NULL).
    extra: Vec<(&'static str, Bind)>,
    instance: u64,
    /// What `validate` found (Rails `errors`); shared by `becomes`.
    errors: Option<crate::error::ValidationErrors>,
    model: PhantomData<fn() -> M>,
}

impl<M: Model> Unsaved<M> {
    pub(crate) async fn build<E: Executor>(
        values: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> Result<Self> {
        let values = crate::password::settled::<M, _>(values).await?;
        let defaults = defaults::<M, E>(db).await?;
        let base: Vec<Bind> = M::COLUMNS
            .iter()
            .map(|column| {
                defaults
                    .iter()
                    .find(|(name, _)| name == column.name)
                    .and_then(|(_, text)| parse(column.logical, text))
                    .unwrap_or(Bind::Null(column.logical))
            })
            .collect();
        let binds = M::COLUMNS
            .iter()
            .zip(&base)
            .map(|(column, base)| {
                values
                    .iter()
                    .rev()
                    .find(|(name, _)| *name == column.name)
                    .map_or_else(|| base.clone(), |(_, bind)| bind.clone())
            })
            .collect();
        let extra = M::ATTRIBUTES
            .iter()
            .filter(|a| crate::model::column_index(M::COLUMNS, a).is_none())
            .map(|a| {
                let set = values
                    .iter()
                    .rev()
                    .find(|(name, _)| *name == *a || name.strip_prefix('~') == Some(*a));
                (
                    *a,
                    set.map_or(Bind::Null(LogicalType::Text), |(_, b)| b.clone()),
                )
            })
            .collect();
        Ok(Self {
            binds,
            base,
            extra,
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            errors: None,
            model: PhantomData,
        })
    }

    /// A new record of the column values `binds`, changed from `base`.
    #[cfg(feature = "msgpack")]
    pub(crate) fn of_columns(binds: Vec<Bind>, base: Vec<Bind>) -> Self {
        let extra = (M::ATTRIBUTES.iter())
            .filter(|a| crate::model::column_index(M::COLUMNS, a).is_none())
            .map(|a| (*a, Bind::Null(LogicalType::Text)))
            .collect();
        Self {
            binds,
            base,
            extra,
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            errors: None,
            model: PhantomData,
        }
    }

    /// The column values, and what they were changed from.
    #[cfg(feature = "msgpack")]
    pub(crate) fn columns(&self) -> (&[Bind], &[Bind]) {
        (&self.binds, &self.base)
    }

    /// Rails' `inspect` of the new record: `#<Topic id: nil, title: nil, ..>` (see
    /// [`crate::inspect`]). A model's own [`Inspect`](crate::inspect::Inspect) holds here too.
    #[must_use]
    pub fn inspect(&self) -> String {
        let own = self.stand_in();
        own.whole().unwrap_or_else(|| {
            let listed = crate::inspect::listed::<M>();
            crate::inspect::text::<M>(&self.lines(&own, listed.as_deref()))
        })
    }

    /// The record a model's own `Inspect` is asked on.
    fn stand_in(&self) -> StandIn<M> {
        StandIn::of(&|name| {
            let at = crate::model::column_index(M::COLUMNS, name)?;
            self.binds.get(at).cloned()
        })
    }

    fn lines(
        &self,
        own: &StandIn<M>,
        only: Option<&[&'static str]>,
    ) -> Vec<(&'static str, String)> {
        crate::inspect::lines::<M>(&self.binds, &self.extra, only, own.own())
    }

    /// Rails' `attribute_for_inspect(:name)` of the new record (see [`Model::attribute_inspect`]).
    #[must_use]
    pub fn attribute_inspect<C: crate::model::Column<Model = M>>(&self, _column: C) -> String {
        let name = C::NAME.strip_prefix('~').unwrap_or(C::NAME);
        self.lines(&self.stand_in(), Some(&[name]))
            .pop()
            .map_or_else(|| "nil".to_owned(), |(_, text)| text)
    }

    /// Rails `attributes`: every column and its value, in column order (`NULL` for a column nothing set).
    #[must_use]
    pub fn attributes(&self) -> Vec<(&'static str, Bind)> {
        M::COLUMNS
            .iter()
            .zip(&self.binds)
            .map(|(column, bind)| (column.name, bind.clone()))
            .collect()
    }

    /// Rails' `full_inspect`: every column, whatever `attributes_for_inspect` lists.
    #[must_use]
    pub fn full_inspect(&self) -> String {
        crate::inspect::text::<M>(&self.lines(&self.stand_in(), None))
    }

    /// Ruby's `PP.pp` of the new record (see [`Model::pretty_print`]).
    #[must_use]
    pub fn pretty_print(&self) -> String {
        let own = self.stand_in();
        if let Some(text) = own.whole() {
            return format!("{text}\n");
        }
        let lines = self.lines(&own, crate::inspect::listed::<M>().as_deref());
        crate::inspect::pretty::<M>(std::ptr::from_ref(self) as usize, &lines)
    }

    /// The column values in `M::COLUMNS` order, NULL as `Bind::Null`.
    #[doc(hidden)]
    #[must_use]
    pub fn __binds(&self) -> Vec<Bind> {
        self.binds.clone()
    }
}

impl<M: Model> Unsaved<M> {
    /// The columns that hold a value other than the table's default (Rails `changed` of a new
    /// record).
    #[must_use]
    pub fn changed(&self) -> Vec<super::dirty::ColumnRef<M>> {
        M::COLUMNS
            .iter()
            .zip(self.binds.iter().zip(&self.base))
            .filter(|(_, (now, was))| now != was)
            .map(|(c, _)| super::dirty::ColumnRef::named(c.name))
            .collect()
    }

    /// Rails `valid?` of the new record: the model's rules over its values (those that need no query). What
    /// it finds is [`errors`](Self::errors).
    pub fn validate(&mut self) -> bool {
        let given: Vec<(&'static str, Bind)> = M::COLUMNS
            .iter()
            .map(|c| c.name)
            .zip(self.binds.iter().cloned())
            .collect();
        match super::validate_new::<M>(&given) {
            Ok(()) => {
                self.errors = Some(crate::error::ValidationErrors::new());
                true
            }
            Err(errors) => {
                self.errors = Some(errors);
                false
            }
        }
    }

    /// Rails `errors`: what the last [`validate`](Self::validate) found, none before it.
    #[must_use]
    pub fn errors(&self) -> crate::error::ValidationErrors {
        self.errors.clone().unwrap_or_default()
    }

    /// Rails `becomes` of a new record: the same values read as another model over the same
    /// table. A column `T` has and `M` lacks is NULL; the discriminator is `T`'s own, not carried
    /// (`T::new` writes it), and `changed` still counts from the table's defaults.
    #[must_use]
    pub fn becomes<T: Model>(&self) -> Unsaved<T> {
        let sti = T::__sti_default().map(|(column, _)| column);
        let pick = |from: &[Bind]| -> Vec<Bind> {
            T::COLUMNS
                .iter()
                .map(|column| {
                    M::COLUMNS
                        .iter()
                        .position(|c| c.name == column.name && sti != Some(column.name))
                        .and_then(|at| from.get(at).cloned())
                        .unwrap_or(Bind::Null(column.logical))
                })
                .collect()
        };
        Unsaved {
            binds: pick(&self.binds),
            base: pick(&self.base),
            extra: Vec::new(),
            instance: NEXT.fetch_add(1, Ordering::Relaxed),
            // Rails `becomes` shares `@errors`: the new view starts with the errors found so far.
            errors: self.errors.clone(),
            model: PhantomData,
        }
    }

    /// The value the new record holds for `column` (Rails `record.attribute` on a new record):
    /// what the shape set, else the table's default, else `None`.
    #[must_use]
    pub fn get<C: crate::model::Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        let at = M::COLUMNS.iter().position(|c| c.name == C::NAME)?;
        self.binds
            .get(at)
            .and_then(<C::Type as crate::types::SqlType>::from_bind)
    }

    /// The key's binds when every part of it is set (Rails `id` present), else `None`.
    fn full_key(&self) -> Option<Vec<&Bind>> {
        let keys: Vec<&Bind> = M::COLUMNS
            .iter()
            .zip(&self.binds)
            .filter(|(c, _)| c.primary_key)
            .map(|(_, b)| b)
            .collect();
        (!keys.is_empty() && keys.iter().all(|b| !matches!(b, Bind::Null(_)))).then_some(keys)
    }
}

impl<M: Model> Unsaved<M> {
    /// Rails `primary_key_values_present?`: every part of the key is set (`Topic.new(id: 1)`, not
    /// `Topic.new` or `Cpk::Book.new(id: [nil, 1])`).
    #[must_use]
    pub fn primary_key_values_present(&self) -> bool {
        self.full_key().is_some()
    }
}

/// The text of [`inspect`](Unsaved::inspect), every column listed.
impl<M: Model> std::fmt::Debug for Unsaved<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = self.stand_in().whole();
        write!(
            f,
            "Unsaved({})",
            text.unwrap_or_else(|| self.full_inspect())
        )
    }
}

impl<M: Model> PartialEq for Unsaved<M> {
    fn eq(&self, other: &Self) -> bool {
        if self.instance == other.instance {
            return true;
        }
        match (self.full_key(), other.full_key()) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }
}

/// `==` is reflexive: a record equals itself (and its clones) by identity.
impl<M: Model> Eq for Unsaved<M> {}

/// Rails' `hash` (`core.rb`): a record with its key set hashes by its model and key, so two
/// records with the same key collapse in a `HashSet` (`[Book.new(id: [1, 2])] | [Book.new(id: [1,
/// 2])]`); one without hashes by identity, so two new records never do. Records of two models never
/// share a hash for the same key.
impl<M: Model> std::hash::Hash for Unsaved<M> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self.full_key() {
            Some(key) => {
                std::any::TypeId::of::<M>().hash(state);
                for bind in key {
                    format!("{bind:?}").hash(state);
                }
            }
            None => self.instance.hash(state),
        }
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
    let read: Vec<(String, String)> =
        crate::migrate::reflect::SchemaReader::internal(crate::exec::Erased::new(db))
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

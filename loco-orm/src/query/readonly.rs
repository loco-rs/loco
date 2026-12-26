//! Readonly rows (Rails `relation.readonly`): a query that hands back rows with no write API.
//!
//! Rails marks the loaded record `readonly?` and raises `ReadOnlyRecord` when it is saved,
//! destroyed or touched. Here the mark is the row's type: [`Readonly<T>`] has no `change`,
//! `delete`, `touch`, `update_column(s)` or association writer, so a write through it does not
//! compile. It reads through [`Readonly::attribute`], `Serialize` and `Debug`.

use std::borrow::Borrow;

use super::Query;
use crate::error::Result;
use crate::exec::{Dialect, Executor};
use crate::load::LoadSet;
use crate::model::{Column, Keyed, Model, Ordered};

/// A row read through [`Query::readonly`]. It cannot be written: it has no `change`, `delete`
/// or `touch`, and no association writer. A `clone` is readonly too (Rails `dup` copies the flag);
/// [`into_writable`](Self::into_writable) hands the row back as a plain value, explicitly.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct Readonly<T>(T);

impl<T> Readonly<T> {
    #[doc(hidden)]
    pub const fn new(row: T) -> Self {
        Self(row)
    }

    /// The row, for a harness that serializes it (never a way to write it).
    #[doc(hidden)]
    #[must_use]
    pub const fn __row(&self) -> &T {
        &self.0
    }

    #[doc(hidden)]
    pub(crate) fn __into_row(self) -> T {
        self.0
    }

    /// The value a column holds, at its Rust type; `None` for `NULL`.
    #[must_use]
    pub fn attribute<M, C>(&self, column: C) -> Option<C::Type>
    where
        M: Model,
        C: Column<Model = M>,
        T: Borrow<M>,
    {
        crate::write::dirty::attribute::<M, C>(self.0.borrow(), column)
    }

    /// The row as a plain, writable value: `readonly(false)` applied after the fact (not Rails
    /// `dup`, which stays readonly). This is the one way out, and it is explicit at the call site.
    #[must_use]
    pub fn into_writable(self) -> T {
        self.0
    }
}

/// A row whose relations can be read lazily: a model, or a loaded row of one (`#[model]` writes the
/// impl for the loaded type). The reads on [`Readonly`] go through it.
#[doc(hidden)]
pub trait LazyReads {
    /// The record.
    type Model: Model;
    /// The strict-loading mode of the row.
    type Mode: crate::load::StrictMode;
    /// The record.
    fn __model(&self) -> &Self::Model;
    /// Whether the row refuses a lazy read (`strict_loading`).
    fn __strict(&self) -> bool;
}

impl<M: crate::model::Keyed> LazyReads for M {
    type Model = M;
    type Mode = M::StrictMode;
    fn __model(&self) -> &M {
        self
    }
    fn __strict(&self) -> bool {
        crate::load::strict_by_default::<M>()
    }
}

/// Reading the relations of a readonly row is allowed (Rails `readonly` only refuses writes): the
/// queries are the row's own, a strict row refuses as it does unwrapped.
impl<T: LazyReads> Readonly<T> {
    /// A query over the rows a relation reaches from this record (`Record::related`).
    pub fn related<R>(
        &self,
        relation: R,
    ) -> <R::Card as crate::load::Cardinality>::RowsOf<R, T::Mode>
    where
        R: crate::load::Relation<Source = T::Model>,
    {
        <R::Card as crate::load::Cardinality>::rows_of::<R, T::Mode>(crate::model::related_of::<
            T::Mode,
            _,
            _,
        >(
            self.0.__model(),
            relation,
            self.0.__strict(),
        ))
    }

    /// [`Self::related`] without the target's default scope.
    pub fn related_unscoped<R>(
        &self,
        relation: R,
    ) -> <R::Card as crate::load::Cardinality>::RowsOf<R, T::Mode>
    where
        R: crate::load::Relation<Source = T::Model>,
    {
        <R::Card as crate::load::Cardinality>::rows_of::<R, T::Mode>(
            crate::model::related_unscoped_of::<T::Mode, _, _>(
                self.0.__model(),
                relation,
                self.0.__strict(),
            ),
        )
    }
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Rails `readonly_value`: `None` for a query that never said `readonly`, `Some(false)` after
    /// [`ReadonlyQuery::writable`]. A merge takes the merged query's value when it has one.
    #[must_use]
    pub const fn readonly_value(&self) -> Option<bool> {
        self.ast.readonly
    }

    /// Rails `relation.readonly`: the rows come back as [`Readonly`] values, which cannot be
    /// written. `readonly(false)` is [`ReadonlyQuery::writable`] (or not calling this).
    #[must_use]
    pub const fn readonly(mut self) -> ReadonlyQuery<M, S, L> {
        self.ast.refined();
        self.ast.readonly = Some(true);
        ReadonlyQuery { query: self }
    }
}

/// A query whose rows are [`Readonly`]. The terminals are `Query`'s, wrapped.
pub struct ReadonlyQuery<M, S = M, L = ()> {
    query: Query<M, S, L>,
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L> ReadonlyQuery<M, S, L> {
    /// Rails `readonly(false)`: the rows are plain again.
    #[must_use]
    pub fn writable(mut self) -> Query<M, S, L> {
        self.query.ast.readonly = Some(false);
        self.query
    }

    /// The query as it is, still marked readonly.
    pub(super) fn into_query(self) -> Query<M, S, L> {
        self.query
    }

    /// [`Query::merge`] into this one; the rows stay readonly. Rails gives plain rows when the merged
    /// relation says `readonly(false)`; here call [`writable`](Self::writable).
    pub fn merge<O: super::MergedInto<M, S, L>>(self, other: O) -> ReadonlyQuery<M, S, O::Loads> {
        other.merged_rows(self.query).readonly()
    }

    /// Rails `readonly_value`: `Some(true)`.
    #[must_use]
    pub const fn readonly_value(&self) -> Option<bool> {
        Some(true)
    }

    /// The statement the query sends; a readonly query sends the plain `SELECT`.
    pub fn to_sql(&self, dialect: Dialect) -> Result<String>
    where
        L: LoadSet<M>,
    {
        self.query.to_sql(dialect)
    }

    /// The matching rows, readonly.
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<Readonly<L::Output>>>
    where
        L: LoadSet<M>,
    {
        Ok(self
            .query
            .__in_all(db)
            .await?
            .into_iter()
            .map(Readonly::new)
            .collect())
    }

    /// The first row, readonly; primary-key order when the query has none.
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<Readonly<L::Output>>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        Ok(self.query.__in_first(db).await?.map(Readonly::new))
    }

    /// The last row, readonly.
    pub async fn last<E: Executor>(self, db: &E) -> Result<Option<Readonly<L::Output>>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        Ok(self.query.__in_last(db).await?.map(Readonly::new))
    }

    /// Exactly one row, readonly.
    pub async fn one<E: Executor>(self, db: &E) -> Result<Readonly<L::Output>>
    where
        L: LoadSet<M>,
    {
        self.query.__in_sole(db).await.map(Readonly::new)
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S, L> ReadonlyQuery<M, S, L> {
    /// The row with this key, readonly, or `Error::NotFound`.
    pub async fn find<E: Executor>(
        self,
        key: impl Into<M::Key>,
        db: &E,
    ) -> Result<Readonly<L::Output>>
    where
        L: LoadSet<M>,
    {
        self.query.__in_find(key, db).await.map(Readonly::new)
    }
}

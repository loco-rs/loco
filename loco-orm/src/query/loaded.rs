//! Relation state (Rails `Relation#loaded?`, `size`, `empty?`, `many?`, `none?`, `one?`).
//!
//! A [`Query`] is a description: it holds no rows, so the question "is it loaded" has one answer
//! and the predicates are always one statement. [`Query::load`] is the other state: the rows, in
//! a [`Loaded`] handle, where `size`, `is_empty`, `many`, `none` and `exactly_one` read the rows
//! and send nothing (Rails: a loaded relation's `size` is `records.size`).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::error::{Asked, Error, Result};
use crate::exec::{Current, Executor, Run};
use crate::load::LoadSet;
use crate::model::{Column, Keyed, Model};
use crate::query::{count_rows, count_to_two, Counting, LazyReads, Query};
use crate::types::Nullability;

#[loco_orm_macros::terminals]
impl<M: Model, S, L> Query<M, S, L> {
    /// How many records the query returns (Rails `size` on an unloaded relation): `COUNT(*)`, a
    /// limit and an offset respected. An `eager_load` of a `has_many`, whose join repeats each
    /// record, counts distinct keys; a select list a scope narrowed is not read, where
    /// [`count`](Self::count) counts its column.
    pub async fn size<E: Executor>(self, db: &E) -> Result<usize>
    where
        L: LoadSet<M>,
    {
        let rows = count_rows::<E>(self.resolved().ast, db).await?;
        Ok(usize::try_from(rows).unwrap_or(0))
    }

    /// Whether no row matches (Rails `empty?`): one `SELECT 1 .. LIMIT 1`; a `limit(0)` sends
    /// nothing.
    pub async fn is_empty<E: Executor>(self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        Ok(!self.__in_exists(db).await?)
    }

    /// Whether no row matches (Rails `none?`).
    pub async fn has_none<E: Executor>(self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        self.__in_is_empty(db).await
    }

    /// Whether more than one record matches (Rails `many?`): counts at most two, as
    /// [`count`](Self::count) does, and a `limit(1)` is never many.
    pub async fn many<E: Executor>(self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        Ok(count_to_two::<E>(self.resolved().ast, Counting::Values, db).await? > 1)
    }

    /// Whether exactly one record matches (Rails `one?`).
    pub async fn exactly_one<E: Executor>(self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        Ok(count_to_two::<E>(self.resolved().ast, Counting::Values, db).await? == 1)
    }

    /// Any one row, with no ordering added (Rails `take`): `LIMIT 1`, where `first` adds
    /// `ORDER BY` the primary key.
    pub async fn take<E: Executor>(mut self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
    {
        self.ast.cap(1);
        Ok(self.__in_all(db).await?.into_iter().next())
    }

    /// Load the rows and keep them (Rails `load`): the handle answers `size`, `is_empty`,
    /// `many` and the rest from the rows.
    pub async fn load<E: Executor>(self, db: &E) -> Result<Loaded<L::Output>>
    where
        L: LoadSet<M>,
        S: 'static,
    {
        let query = self.clone();
        Ok(Loaded {
            rows: Some(self.__in_all(db).await?),
            again: Some(Arc::new(move |db| {
                let query = query.clone();
                Box::pin(async move { query.__in_all(&db).await })
            })),
        })
    }
}

/// A loaded relation: the rows, and whether they are still there (Rails `loaded?`, `reset`).
#[derive(Clone)]
pub struct Loaded<T> {
    rows: Option<Vec<T>>,
    /// Reads the query's rows again.
    again: Option<Again<T>>,
}

type Rows<T> = Pin<Box<dyn Future<Output = Result<Vec<T>>> + Send>>;
type Again<T> = Arc<dyn Fn(Current) -> Rows<T> + Send + Sync>;

impl<T: std::fmt::Debug> std::fmt::Debug for Loaded<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Loaded")
            .field("rows", &self.rows)
            .finish_non_exhaustive()
    }
}

/// Not loaded (Rails: a relation nobody has read).
impl<T> Default for Loaded<T> {
    fn default() -> Self {
        Self {
            rows: None,
            again: None,
        }
    }
}

impl<T> Loaded<T> {
    /// Whether the rows are loaded (Rails `loaded?`).
    #[must_use]
    pub const fn loaded(&self) -> bool {
        self.rows.is_some()
    }

    /// Forget the rows (Rails `reset`).
    pub fn reset(&mut self) {
        self.rows = None;
    }

    /// Forget the rows and read the query again (Rails `reload`): the same handle, with the rows there are now. After a
    /// failed read it is not loaded.
    ///
    /// # Errors
    /// The query's own, and `Error::Configuration` for a handle no query loaded (`Loaded::default()`).
    pub fn reload(&mut self) -> Run<impl Future<Output = Result<&mut Self>> + Send>
    where
        T: Send + Sync,
    {
        Run::__new(async move {
            self.rows = None;
            let again = self.again.clone().ok_or_else(|| {
                crate::error::Error::Configuration("reload: no query loaded this handle".to_owned())
            })?;
            self.rows = Some(again(Current::get()?).await?);
            Ok(self)
        })
    }

    /// The rows (Rails `records` / `to_a`); empty after `reset`.
    #[must_use]
    pub fn records(&self) -> &[T] {
        self.rows.as_deref().unwrap_or(&[])
    }

    /// Take the rows out, leaving the handle reset.
    #[must_use]
    pub fn into_records(self) -> Vec<T> {
        self.rows.unwrap_or_default()
    }

    /// Row count, no statement.
    #[must_use]
    pub fn size(&self) -> usize {
        self.records().len()
    }

    /// Whether there are no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records().is_empty()
    }

    /// Whether there is a row (Rails `any?`).
    #[must_use]
    pub fn any(&self) -> bool {
        !self.is_empty()
    }

    /// Whether there are two or more rows (Rails `many?`).
    #[must_use]
    pub fn many(&self) -> bool {
        self.size() > 1
    }

    /// Whether there are no rows (Rails `none?`).
    #[must_use]
    pub fn has_none(&self) -> bool {
        self.is_empty()
    }

    /// Whether there is exactly one row (Rails `one?`).
    #[must_use]
    pub fn exactly_one(&self) -> bool {
        self.size() == 1
    }

    /// Whether a row satisfies `f` (Rails `any? { }`).
    pub fn any_of(&self, f: impl Fn(&T) -> bool) -> bool {
        self.records().iter().any(f)
    }

    /// Whether more than one row satisfies `f` (Rails `many? { }`).
    pub fn many_of(&self, f: impl Fn(&T) -> bool) -> bool {
        self.records().iter().filter(|r| f(r)).take(2).count() > 1
    }

    /// Whether exactly one row satisfies `f` (Rails `one? { }`).
    pub fn one_of(&self, f: impl Fn(&T) -> bool) -> bool {
        self.records().iter().filter(|r| f(r)).take(2).count() == 1
    }

    /// Whether no row satisfies `f` (Rails `none? { }`).
    pub fn none_of(&self, f: impl Fn(&T) -> bool) -> bool {
        !self.any_of(f)
    }
}

#[loco_orm_macros::terminals]
impl<M: crate::model::Writable + crate::model::Keyed, S> Query<M, S, ()> {
    /// Rails `first_or_create([{..}, {..}])`: the first matching row alone when there is one,
    /// else every shape created through this query (`create_all`); the first error stops it.
    pub async fn first_or_create_many<E, N, I>(self, rows: I, db: &E) -> Result<Vec<M>>
    where
        E: Executor + crate::exec::Suits<M::Write>,
        N: crate::write::PartialRow<M>,
        I: IntoIterator<Item = N>,
    {
        match self.clone().__in_first(db).await? {
            Some(found) => Ok(vec![found]),
            None => self.__in_create_all(rows, db).await,
        }
    }

    /// Rails `first_or_create { |record| .. }`: the block builds the row, and runs only when no
    /// row matches.
    pub async fn first_or_create_with<E, N, F>(self, build: F, db: &E) -> Result<(M, bool)>
    where
        E: Executor + crate::exec::Suits<M::Write>,
        N: crate::write::PartialRow<M>,
        F: FnOnce() -> N,
    {
        match self.clone().__in_first(db).await? {
            Some(found) => Ok((found, false)),
            None => self.__in_create(build(), db).await.map(|made| (made, true)),
        }
    }
}

/// Reads of a loaded relation by column (Rails `loaded.pluck(:name)` / `pick`): the rows are
/// in hand, so no statement is sent. An aliased attribute is a second const of the column. The rows
/// may carry relations (`includes`, `eager_load`).
impl<T: LazyReads> Loaded<T> {
    /// The value of a column, or of a tuple of columns, in every loaded row, in row order (Rails
    /// `pluck` on a loaded relation reads the records, not the table).
    ///
    /// # Errors
    /// `Decode` when a row holds NULL in a column typed NOT NULL.
    pub fn pluck<C: RecordValues<T::Model>>(&self, columns: C) -> Result<Vec<C::Values>> {
        self.records()
            .iter()
            .map(|row| columns.read(row.__model()))
            .collect()
    }

    /// The value of a column, or of a tuple of columns, in the first loaded row (Rails `pick`);
    /// `None` for no rows.
    ///
    /// # Errors
    /// `Decode` when the row holds NULL in a column typed NOT NULL.
    pub fn pick<C: RecordValues<T::Model>>(&self, columns: C) -> Result<Option<C::Values>> {
        self.records()
            .first()
            .map(|row| columns.read(row.__model()))
            .transpose()
    }

    /// The key of every loaded row, in row order (Rails `ids` on a loaded relation).
    #[must_use]
    pub fn ids(&self) -> Vec<<T::Model as Keyed>::Key>
    where
        T::Model: Keyed,
    {
        self.records().iter().map(|r| r.__model().key()).collect()
    }

    /// The only loaded row (Rails `sole` on a loaded relation).
    ///
    /// # Errors
    /// `NotFound` when there is no row, `MultipleRows` when there are several.
    pub fn sole(&self) -> Result<&T> {
        match self.records() {
            [only] => Ok(only),
            [] => Err(Error::not_found(T::Model::NAME)),
            _ => Err(Error::MultipleRows {
                model: T::Model::NAME,
                query: Asked::default(),
            }),
        }
    }
}

/// The values of `columns` in each of `rows`.
pub(super) fn pluck_rows<M: Model, C: RecordValues<M>>(
    rows: &[M],
    columns: C,
) -> Result<Vec<C::Values>> {
    rows.iter().map(|row| columns.read(row)).collect()
}

/// A column of `M`, or a tuple of them, read from a record: what [`Loaded::pluck`] takes.
#[doc(hidden)]
pub trait RecordValues<M: Model>: Copy {
    /// What is read: the column's own type, `Option` for a nullable one; a tuple for a tuple.
    type Values;
    #[doc(hidden)]
    fn read(self, row: &M) -> Result<Self::Values>;
}

impl<M: Model, C: Column<Model = M>> RecordValues<M> for C {
    type Values = <C::Null as Nullability>::Wrap<C::Type>;
    fn read(self, row: &M) -> Result<Self::Values> {
        <C::Null as Nullability>::wrap(crate::write::dirty::attribute::<M, C>(row, self))
            .ok_or_else(|| Error::Decode {
                model: M::NAME,
                column: C::NAME.to_owned(),
                message: "NULL in a column typed NOT NULL".to_owned(),
            })
    }
}

macro_rules! record_values {
    ($($c:ident . $at:tt),+) => {
        impl<M: Model, $($c: RecordValues<M>),+> RecordValues<M> for ($($c,)+) {
            type Values = ($($c::Values,)+);
            fn read(self, row: &M) -> Result<Self::Values> {
                Ok(($(self.$at.read(row)?,)+))
            }
        }
    };
}

record_values!(A.0, B.1);
record_values!(A.0, B.1, C.2);
record_values!(A.0, B.1, C.2, D.3);
record_values!(A.0, B.1, C.2, D.3, E.4);
record_values!(A.0, B.1, C.2, D.3, E.4, F.5);
record_values!(A.0, B.1, C.2, D.3, E.4, F.5, G.6);
record_values!(A.0, B.1, C.2, D.3, E.4, F.5, G.6, H.7);

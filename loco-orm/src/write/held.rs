//! The writes the console makes of a record it holds as a script value.
//!
//! The console registers them for every model an app has, called or not, so what is here is
//! compiled once: only the constructors and the `into_record`s know the model.

use super::row::{Create, Creating, Destroys, Sets, Update, Updating, Values};
use super::{callbacks, delete_boxed, delete_held, insert_row, update_boxed, Plan};
use crate::ast::Node;
use crate::error::Result;
use crate::exec::{Current, Erased};
use crate::model::{Keyed, Model, Writable};

/// A record to destroy or delete.
pub(crate) struct Doomed(Box<dyn Destroys>);

impl Doomed {
    pub(crate) fn new<M: Keyed>(record: &M) -> Self {
        Self(record.held())
    }

    /// Rails `destroy`, on the executor in scope.
    pub(crate) async fn destroy(self) -> Result<()> {
        let db = Current::get()?;
        delete_boxed(&*self.0, Erased::new(&db), false, None).await
    }

    /// Rails `delete`, on the executor in scope: no callbacks, no cascade.
    pub(crate) async fn delete(self) -> Result<()> {
        let db = Current::get()?;
        delete_held(&*self.0, Erased::new(&db)).await
    }
}

/// A record to update, and the row once it is.
pub(crate) struct Edited(Box<dyn Update>);

impl Edited {
    /// `record` is the row as it was read, so a `lock_version` refuses a stale write.
    pub(crate) fn new<M: Keyed + Writable>(record: M) -> Self {
        Self(Box::new(Updating::new(record, callbacks::NoKids)))
    }

    /// Rails `update`, on the executor in scope.
    pub(crate) async fn update(self, values: Values) -> Result<Self> {
        let sets: Sets = values
            .into_iter()
            .map(|(column, bind)| (column, Node::Bind(bind)))
            .collect();
        let db = Current::get()?;
        let (row, _) = update_boxed(self.0, Plan::of(sets), Erased::new(&db)).await?;
        Ok(Self(row))
    }

    pub(crate) fn into_record<M: Model>(self) -> Result<M> {
        Updating::taken(self.0)
    }
}

/// A row to insert, and the record once it is.
pub(crate) struct Made(Box<dyn Create>);

impl Made {
    /// The row, and its values with those the model generates.
    pub(crate) fn new<M: Model>(given: Values) -> (Self, Values) {
        (Self(Creating::<M, _>::owned(true)), M::__generated(given))
    }

    /// Rails `create`, inside the transaction the caller opened.
    pub(crate) async fn insert(mut self, given: Values, tx: Erased<'_>) -> Result<Self> {
        let mut given = self.0.hashed(given).await?;
        self.0.started(&mut given)?;
        insert_row(&mut *self.0, given, tx).await?;
        Ok(self)
    }

    pub(crate) fn into_record<M: Model>(self) -> Result<M> {
        Creating::taken(self.0)
    }
}

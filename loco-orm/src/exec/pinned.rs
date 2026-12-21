//! A [`Db`] pinned to one connection inside an open transaction: Rails'
//! transactional tests (`use_transactional_tests`), where every statement of a
//! test, the app's and the test's own, runs on the same connection and nothing
//! is committed.

use super::{Db, Savepoint};
use crate::error::{Error, Result};

impl Db {
    /// A handle on this database pinned to one connection, inside a `BEGIN`
    /// that is never committed.
    ///
    /// Every clone of the returned handle runs its statements on that one
    /// connection, so a test, the handlers it calls and the jobs they run
    /// inline see each other's writes. A transaction opened on it becomes a
    /// savepoint, and committing that savepoint keeps its writes only until
    /// the outer transaction ends. When the last clone drops, the transaction
    /// is rolled back and the connection goes back to the pool unchanged.
    ///
    /// Pinning a handle that is already pinned returns another handle on the
    /// same connection.
    ///
    /// # Errors
    /// Fails if no connection can be checked out or `BEGIN` fails.
    pub async fn pinned(&self) -> Result<Self> {
        todo!("Db::pinned")
    }

    /// Takes the savepoint `name` in the pinned transaction (Rails
    /// `connection.create_savepoint(name)`). The guard's
    /// [`Savepoint::rollback_to`] undoes what ran after it, and
    /// [`Savepoint::release`] ends it.
    ///
    /// # Errors
    /// `Error::Configuration` when this handle is not pinned (a pool has no
    /// connection to hold the savepoint on); else the statement's error.
    pub async fn savepoint(&self, name: &'static str) -> Result<Savepoint<'_>> {
        if !self.is_pinned() {
            return Err(Error::Configuration(format!(
                "savepoint `{name}`: the database is not pinned; call `Db::pinned` first"
            )));
        }
        todo!("Db::savepoint")
    }

    /// Rolls the pinned transaction back now and unpins the connection,
    /// instead of waiting for the last handle to drop. Returns `false` when
    /// something already ended the transaction.
    ///
    /// # Errors
    /// `Error::Configuration` when this handle is not pinned; else the
    /// statement's error.
    pub async fn unpin(&self) -> Result<bool> {
        if !self.is_pinned() {
            return Err(Error::Configuration(
                "unpin: the database is not pinned".to_string(),
            ));
        }
        todo!("Db::unpin")
    }
}

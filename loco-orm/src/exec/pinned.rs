//! A [`Db`] pinned to one connection inside an open transaction: Rails'
//! transactional tests (`use_transactional_tests`), where every statement of a
//! test, the app's and the test's own, runs on the same connection and nothing
//! is committed.

use std::marker::PhantomData;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::{instrument, DynExec, Transaction, TransactionOutcome, TransactionState};
use super::{Db, Savepoint};
use crate::driver;
use crate::error::{Error, Result};

/// The transaction a pinned [`Db`] and its clones run on. Dropping the last one drops the
/// transaction, which rolls back and hands the connection back to the pool.
pub struct Pin {
    tx: Transaction<'static>,
}

impl Pin {
    /// The transaction as a scope slot.
    pub(crate) fn view(&self) -> Arc<dyn DynExec> {
        self.tx.shared()
    }

    fn live(&self) -> bool {
        self.tx.state() == TransactionState::Open
    }

    /// `ROLLBACK` now, whoever else holds the transaction. `false` when it had already ended.
    async fn rollback(&self) -> Result<bool> {
        let core = &self.tx.core;
        if core
            .state
            .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(false);
        }
        let tx = std::mem::replace(&mut *core.tx.lock().await, driver::Tx::Gone);
        if tx.is_pending() {
            tx.rollback().await?;
        } else {
            let text = core.open.control_text("ROLLBACK");
            core.open.open.store(false, Ordering::Relaxed);
            let traced = core.open.hooks.start_control(&text, core.dialect);
            instrument::finished(traced, tx.rollback_with(text).await)?;
        }
        core.events.close(0, TransactionOutcome::Rollback);
        Ok(true)
    }
}

impl Db {
    /// The pin this handle runs on while its transaction is open.
    pub(crate) fn live_pin(&self) -> Option<&Pin> {
        self.pin.as_deref().filter(|pin| pin.live())
    }

    /// The pinned transaction, while it is open.
    pub(crate) fn pin_tx(&self) -> Option<&Transaction<'static>> {
        self.live_pin().map(|pin| &pin.tx)
    }
}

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
        if self.live_pin().is_some() {
            return Ok(self.clone());
        }
        let base = Self {
            pin: None,
            scoped: None,
            ..self.clone()
        };
        let begun = base.begin_planned(&super::TxOptions::new(), false).await?;
        begun.__fixture();
        let tx = Transaction::<'static> {
            core: Arc::clone(&begun.core),
            _db: PhantomData,
            block: None,
            note: None,
        };
        drop(begun);
        Ok(Self {
            pin: Some(Arc::new(Pin { tx })),
            scoped: None,
            ..self.clone()
        })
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
        match self.pin_tx() {
            Some(tx) => tx.savepoint(name).await,
            None => Err(Error::Configuration(format!(
                "savepoint `{name}`: the pool is pinned, not this handle; call `Db::pinned`"
            ))),
        }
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
        match self.live_pin() {
            Some(pin) => pin.rollback().await,
            None => self.connection_pool().unpin_connection().await,
        }
    }
}

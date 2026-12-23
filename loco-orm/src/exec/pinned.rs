//! A [`Db`] pinned to one connection inside an open transaction: Rails'
//! transactional tests (`use_transactional_tests`), where every statement of a
//! test, the app's and the test's own, runs on the same connection and nothing
//! is committed.

use std::marker::PhantomData;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::statement_guard::{Protection, StatementGuard};
use super::{instrument, DynExec, Transaction, TransactionOutcome, TransactionState};
use super::{Db, DbInner, Dialect, PoolConfig, Savepoint, TxFaults, TxOptions};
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
        let mut tx = std::mem::replace(&mut *core.tx.lock().await, driver::Tx::Gone);
        if let Some(guard) = core.guard.get() {
            guard.lift(&mut tx).await?;
        }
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
        self.pinned_with(&TxOptions::new(), None).await
    }

    /// [`Db::pinned`] for a session that must not change the database: a console or a
    /// one-off expression.
    ///
    /// Under [`Protection::ReadOnly`] the database refuses the writes. The handle gets a pool
    /// of its own whose SQLite connections are opened read-only and whose PostgreSQL sessions
    /// default to read-only transactions, and the pinned transaction is `READ ONLY`. An
    /// in-memory SQLite database has no other connection to open, so its own is made
    /// `query_only` until [`Db::unpin`].
    ///
    /// Under both protections a statement runs only when its kind is known: reads, and in a
    /// sandbox also changes to rows, tables, indexes, views, types and sequences. One statement
    /// is sent at a time. Transaction control, `SET`, `PRAGMA` with a value, `DO`, `CALL`,
    /// `COPY`, `ATTACH` and all the rest is [`Error::Refused`], and so is a call to a function
    /// that is volatile (PostgreSQL) or not deterministic (SQLite) and not known to be
    /// harmless. After each statement the transaction is checked; once it is no longer the one
    /// that was opened, everything is refused ([`Db::protection_lost`]).
    ///
    /// Not covered: what a function, operator, view, cast or trigger defined in the database does
    /// when it is declared stable or immutable, or is not called by name. A role with few rights
    /// is the only guard against those.
    ///
    /// # Errors
    /// `Error::Configuration` when this handle is already pinned; else fails if no connection
    /// can be opened or the transaction does not start.
    pub async fn pinned_protected(&self, protection: Protection) -> Result<Self> {
        if self.is_pinned() {
            return Err(Error::Configuration(
                "pinned_protected: the database is already pinned".to_string(),
            ));
        }
        let in_memory =
            self.inner.dialect == Dialect::Sqlite && driver::is_in_memory(&self.inner.config.url);
        let options = TxOptions::new();
        if protection == Protection::Sandbox || in_memory {
            return self
                .pinned_with(&options, Some((protection, in_memory)))
                .await;
        }
        let options = if self.inner.dialect == Dialect::Sqlite {
            // `BEGIN IMMEDIATE` asks for the write lock.
            options.deferred()
        } else {
            options.read_only()
        };
        self.read_only_copy()
            .await?
            .pinned_with(&options, Some((protection, false)))
            .await
    }

    /// The statements refused since the last call, each with its reason, whether the refusal
    /// came from the guard or from the database. Empty for a handle that is not protected.
    #[must_use]
    pub fn take_refusals(&self) -> Vec<String> {
        self.guard()
            .map(StatementGuard::take_refusals)
            .unwrap_or_default()
    }

    /// Why nothing more runs on this protected handle: its transaction ended or changed.
    #[must_use]
    pub fn protection_lost(&self) -> Option<String> {
        self.guard().and_then(StatementGuard::broken)
    }

    /// What protects this handle; `None` unless it came from [`Db::pinned_protected`].
    #[must_use]
    pub fn protection(&self) -> Option<Protection> {
        self.guard().map(StatementGuard::protection)
    }

    fn guard(&self) -> Option<&StatementGuard> {
        self.pin.as_deref().and_then(|pin| pin.tx.core.guard.get())
    }

    /// A handle on the same database whose own pool cannot write.
    async fn read_only_copy(&self) -> Result<Self> {
        let from = &*self.inner;
        let mut config = PoolConfig {
            read_only: true,
            lazy: true,
            min_connections: 0,
            journal_mode: None,
            ..from.config.clone()
        };
        // These write the file.
        config.pragmas.retain(|(name, _)| {
            !["journal_mode", "auto_vacuum", "page_size", "encoding"]
                .iter()
                .any(|writes| name.eq_ignore_ascii_case(writes))
        });
        if from.dialect == Dialect::Postgres {
            config
                .session_variables
                .push(("default_transaction_read_only".to_owned(), "on".to_owned()));
        }
        let pool = driver::Pool::connect(&config).await?;
        Ok(Self {
            pin: None,
            scoped: None,
            inner: Arc::new(DbInner {
                tx_faults: TxFaults::default(),
                carrying: super::carry::Carrying::default(),
                pool,
                replica: None,
                async_destroyer: from.async_destroyer.clone(),
                clock: from.clock.clone(),
                dialect: from.dialect,
                hooks: from.hooks.clone(),
                concurrent: false,
                shared_cache: from.shared_cache,
                read_uncommitted: from.read_uncommitted,
                min_connections: 0,
                waiting: std::sync::atomic::AtomicUsize::new(0),
                eager_transactions: std::sync::atomic::AtomicBool::new(false),
                advisory_locks: from.advisory_locks,
                foreign_keys: from.foreign_keys,
                schema_cache_path: from.schema_cache_path.clone(),
                schema_cache_lazy: from.schema_cache_lazy,
                schema_cache_loaded: std::sync::atomic::AtomicBool::new(false),
                session_variables: config.session_variables.clone(),
                query_cache: from.query_cache,
                config,
            }),
            ..self.clone()
        })
    }

    async fn pinned_with(
        &self,
        options: &TxOptions,
        protection: Option<(Protection, bool)>,
    ) -> Result<Self> {
        let base = Self {
            pin: None,
            scoped: None,
            ..self.clone()
        };
        let begun = base.begin_planned(options, false).await?;
        if let Some((protection, in_memory)) = protection {
            let guard = StatementGuard::install(
                &mut *begun.core.tx.lock().await,
                self.inner.dialect,
                protection,
                in_memory,
            )
            .await?;
            let _ = begun.core.guard.set(guard);
        }
        begun.__fixture();
        let tx = Transaction::<'static> {
            core: Arc::clone(&begun.core),
            _db: PhantomData,
            block: None,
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

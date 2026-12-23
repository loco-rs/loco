//! A [`Db`] pinned to one connection inside an open transaction: Rails'
//! transactional tests (`use_transactional_tests`), where every statement of a
//! test, the app's and the test's own, runs on the same connection and nothing
//! is committed.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use super::statement_guard::{Protection, StatementGuard};
use super::{instrument, plain, DynExec, Transaction, TransactionOutcome, TransactionState};
use super::{Db, DbInner, Dialect, PoolConfig, Savepoint, TxCore, TxFaults, TxOptions};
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

    /// `Db::begin` on this pin: a savepoint of its transaction, ended as a transaction is.
    pub(super) async fn begin(&self, options: &TxOptions) -> Result<Transaction<'static>> {
        let core = &self.tx.core;
        core.check_nested(options)?;
        let n = core.counter.fetch_add(1, Ordering::Relaxed) + 1;
        let savepoint = core
            .open_block(format!("loco_sp_{n}"), true, 1, options.is_joinable())
            .await?;
        let mut tx = Transaction::of_savepoint(&savepoint);
        tx.nested = Some((savepoint, Arc::default()));
        Ok(tx)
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
        // The session is over, however the `ROLLBACK` goes.
        core.unseal();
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

/// `COMMIT` or `ROLLBACK` of a transaction begun on a pin.
pub(super) async fn end(
    (savepoint, state): (Savepoint<'static>, Arc<AtomicU8>),
    commit: bool,
) -> Result<()> {
    // An end that fails, or is dropped half way, did not commit.
    state.store(2, Ordering::Relaxed);
    if !commit {
        return savepoint.rollback().await;
    }
    savepoint.commit().await?;
    state.store(1, Ordering::Relaxed);
    Ok(())
}

impl TxCore {
    /// The database this transaction is on: the pinned handle when it is a pin's own.
    pub(super) fn home(&self) -> Db {
        let pin = self.pin.get().and_then(std::sync::Weak::upgrade);
        Db {
            pin: pin.or_else(|| self.pool.pin.clone()),
            scoped: None,
            ..self.pool.clone()
        }
    }

    /// Lets the pool of an ended protected session hand out connections again, where the
    /// session had no pool of its own.
    fn unseal(&self) {
        if self
            .guard
            .get()
            .is_some_and(StatementGuard::shares_its_pool)
        {
            self.pool.inner.seal(None);
        }
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        self.tx.core.unseal();
    }
}

impl DbInner {
    fn seal(&self, seal: Option<&driver::slots::Seal>) {
        for pool in std::iter::once(&self.pool).chain(&self.replica) {
            pool.seal(seal.cloned());
        }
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
    /// The transaction is the only way to the database, in a sandbox too: [`Db::begin`] on the
    /// handle is a savepoint of it, and anything that would take a second connection, such as
    /// [`Db::acquire`], is [`Error::Refused`], also after the transaction has ended.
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
        if in_memory {
            return self.pinned_with(&options, Some((protection, true))).await;
        }
        let read_only = protection == Protection::ReadOnly;
        let options = if !read_only {
            options
        } else if self.inner.dialect == Dialect::Sqlite {
            // `BEGIN IMMEDIATE` asks for the write lock.
            options.deferred()
        } else {
            options.read_only()
        };
        self.session_copy(read_only)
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

    /// A handle on the same database with a pool of its own, which cannot write when
    /// `read_only`.
    async fn session_copy(&self, read_only: bool) -> Result<Self> {
        let from = &*self.inner;
        let mut config = PoolConfig {
            read_only: read_only || from.config.read_only,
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
        if read_only && from.dialect == Dialect::Postgres {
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
            nested: None,
        };
        drop(begun);
        let pin = Arc::new(Pin { tx });
        let core = &pin.tx.core;
        let _ = core.pin.set(Arc::downgrade(&pin));
        if core.guard.get().is_some() {
            // The session has its connection. Whatever asks the pool for another, now or after
            // the transaction has ended, would be outside it.
            let of = Arc::downgrade(core);
            let seal: driver::slots::Seal = Arc::new(move || {
                let reason = "this session has one connection, and nothing may take another";
                match of.upgrade().as_deref().and_then(|core| core.guard.get()) {
                    Some(guard) => guard.refuse(reason),
                    None => Error::Refused(reason.to_owned()),
                }
            });
            self.inner.seal(Some(&seal));
        }
        Ok(Self {
            pin: Some(pin),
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

/// Stops the statements a [`Db`] is running, from another task: what Ctrl-C needs in a console.
/// Made by [`Db::canceller`].
#[derive(Clone)]
pub struct Canceller {
    db: Arc<DbInner>,
    /// The pinned connection.
    held: Option<i64>,
}

impl Canceller {
    /// Asks the database to stop what runs now (Rails `cancel_any_running_query`). Each stopped
    /// statement fails with its error; with nothing running nothing happens.
    pub async fn cancel(&self) {
        self.db.pool.cancel_running(self.held).await;
        if let Some(replica) = &self.db.replica {
            replica.cancel_running(None).await;
        }
    }
}

impl Db {
    /// A [`Canceller`] for this database. From here on every connection taken from the pool is
    /// first asked for its number, one short query, so this is for a console and not a server.
    ///
    /// # Errors
    /// The error of asking the pinned connection for its number.
    pub async fn canceller(&self) -> Result<Canceller> {
        let held = if let Some(pin) = self.live_pin() {
            let sql = match self.inner.dialect {
                Dialect::Postgres => "SELECT pg_backend_pid()::int8",
                Dialect::Sqlite => "SELECT loco_orm_interrupt_token()",
            };
            let mut tx = pin.tx.core.tx.lock().await;
            let rows = tx.fetch(plain(sql.to_owned())).await?;
            drop(tx);
            rows.first()
                .map(|row| row.get_i64(0))
                .transpose()?
                .flatten()
        } else {
            None
        };
        for pool in std::iter::once(&self.inner.pool).chain(&self.inner.replica) {
            pool.track();
        }
        Ok(Canceller {
            db: Arc::clone(&self.inner),
            held,
        })
    }
}

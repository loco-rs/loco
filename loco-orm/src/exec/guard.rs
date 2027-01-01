//! Scoped, explicit write guards: [`NoTouch`] is Rails' `Model.no_touching { .. }` and
//! [`Suppressed`] is `Model.suppress { .. }`, as values instead of a block over class state.
//!
//! A guard wraps one executor and answers for the tables it names. Nothing is ambient: a
//! statement that does not go through the guard is not affected by it, another task holding
//! the plain executor is not either (Rails' `no_touching` is thread-local for the same reason).
//! Guards nest: a guard over a guard answers for both tables sets.

use std::future::Future;

use super::{sealed, Db, Deferred, Dialect, Executor, InTransaction, Primary, Savepoint, Suits};
use super::{By, DeletingRows, MultiStatement};
use crate::ast::Statement;
use crate::driver::Row;
use crate::error::Error;
use crate::error::Result;
use crate::types::Timestamp;

/// The `Executor` methods every wrapper around one executor answers exactly as `self.inner` does.
macro_rules! forward_core {
    () => {
        fn dialect(&self) -> Dialect {
            self.inner.dialect()
        }
        fn now(&self) -> Timestamp {
            self.inner.now()
        }
        fn __defer(&self, deferred: Deferred) -> Result<()> {
            self.inner.__defer(deferred)
        }
        fn __deleting(&self) -> Option<&DeletingRows> {
            self.inner.__deleting()
        }
        fn __destroyed(&self) -> Option<&DeletingRows> {
            self.inner.__destroyed()
        }
        fn __later(
            &self,
            key: String,
            columns: Vec<&'static str>,
            own: bool,
            statement: Statement,
        ) -> bool {
            self.inner.__later(key, columns, own, statement)
        }
        fn __take_later(&self, key: &str, for_good: bool) -> Option<Vec<&'static str>> {
            self.inner.__take_later(key, for_good)
        }
        fn __lock_moved(&self, key: &str, note: bool) -> bool {
            self.inner.__lock_moved(key, note)
        }
        fn __in_transaction(&self) -> bool {
            self.inner.__in_transaction()
        }
        fn __bare_conn(&self) -> bool {
            self.inner.__bare_conn()
        }
        fn transaction_uuid(&self) -> Option<String> {
            self.inner.transaction_uuid()
        }
        fn transaction_isolation(&self) -> Option<crate::exec::Isolation> {
            self.inner.transaction_isolation()
        }
        fn __tx_ref(&self) -> Option<crate::exec::TxRef<'_>> {
            self.inner.__tx_ref()
        }
        fn __in_block(&self) -> bool {
            self.inner.__in_block()
        }
        fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
            self.inner.__report(uses)
        }
        fn __instantiated(&self, model: &'static str, count: usize) {
            self.inner.__instantiated(model, count);
        }
    };
}

/// [`forward_core!`] plus the pool and guard answers of a wrapper that holds no guard of its own.
macro_rules! forward {
    () => {
        forward_core!();
        fn __pool(&self) -> Option<&Db> {
            self.inner.__pool()
        }
        fn __bulk_pool(&self) -> Option<&Db> {
            self.inner.__bulk_pool()
        }
        fn __no_touch(&self, table: &str) -> bool {
            self.inner.__no_touch(table)
        }
        fn __suppressed(&self, table: &str) -> bool {
            self.inner.__suppressed(table)
        }
    };
}

/// [`forward!`] plus the verified-target and write-prevention answers of a plain pass-through.
macro_rules! forward_all {
    () => {
        forward!();
        fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
            self.inner.__savepoint()
        }
        fn __target_verified(&self, key: &str) -> bool {
            self.inner.__target_verified(key)
        }
        fn __verified(&self, key: String) {
            self.inner.__verified(key);
        }
        fn __preventing_writes(&self) -> bool {
            self.inner.__preventing_writes()
        }
    };
}

macro_rules! guard {
    ($(#[$meta:meta])* $name:ident, $field:ident) => {
        $(#[$meta])*
        pub struct $name<'a, E> {
            inner: By<'a, E>,
            tables: Vec<&'static str>,
            all: bool,
            /// The pool behind `inner`, carrying this guard, so a write that opens its own
            /// transaction on it is guarded inside too.
            pool: Option<Db>,
        }

        impl<'a, E: Executor> $name<'a, E> {
            pub(crate) fn over(inner: &'a E, tables: Vec<&'static str>, all: bool) -> Self {
                let pool = inner
                    .__pool()
                    .map(|pool| pool.guarded(stringify!($field) == "no_touch", &tables, all));
                Self { inner: By::Ref(inner), tables, all, pool }
            }

            fn covers(&self, table: &str) -> bool {
                self.all || self.tables.contains(&table)
            }
        }

        impl<E: Executor> sealed::Sealed for $name<'_, E> {}

        impl<E: Executor> Executor for $name<'_, E> {
            type __At<'y> = Self;
            fn __at(&self) -> By<'_, Self> {
                By::Ref(self)
            }
            forward_core!();
            fn __share(&self) -> crate::exec::erased::Slotted {
                crate::exec::erased::Slotted::of($name {
                    inner: self.inner.shared(),
                    tables: self.tables.clone(),
                    all: self.all,
                    pool: self.pool.clone(),
                })
            }
            fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
                self.inner.__fetch(statement)
            }
            fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
                self.inner.__execute(statement)
            }
            fn __hooks(&self) -> Option<&std::sync::Arc<crate::exec::instrument::Hooks>> {
                self.inner.__hooks()
            }
            fn __pool(&self) -> Option<&Db> {
                self.pool.as_ref()
            }
            fn __bulk_pool(&self) -> Option<&Db> {
                self.inner.__bulk_pool().and(self.pool.as_ref())
            }
            fn __no_touch(&self, table: &str) -> bool {
                guard!(@touch $field, self, table)
            }
            fn __suppressed(&self, table: &str) -> bool {
                guard!(@suppress $field, self, table)
            }
            fn __preventing_writes(&self) -> bool {
                self.inner.__preventing_writes()
            }
            fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
                async {
                    let opened = self.inner.__savepoint().await?;
                    Ok(opened.map(|s| s.keep(|kept| kept.$field.add(&self.tables, self.all))))
                }
            }
        }

        impl<E: Primary> Primary for $name<'_, E> {}
        impl<E: InTransaction> InTransaction for $name<'_, E> {}
        impl Suits<MultiStatement> for $name<'_, Db> {}
    };
    (@touch no_touch, $s:ident, $t:ident) => { $s.covers($t) || $s.inner.__no_touch($t) };
    (@touch suppress, $s:ident, $t:ident) => { $s.inner.__no_touch($t) };
    (@suppress suppress, $s:ident, $t:ident) => { $s.covers($t) || $s.inner.__suppressed($t) };
    (@suppress no_touch, $s:ident, $t:ident) => { $s.inner.__suppressed($t) };
}

guard!(
    /// `Model.no_touching { .. }` as a value: `touch`, `touch_later` and the touches a
    /// `belongs_to(.., touch)` makes leave the named tables alone while a write goes through
    /// this executor. Made by `Executor::no_touching` / `Executor::no_touching_all`.
    NoTouch,
    no_touch
);

guard!(
    /// `Model.suppress { .. }` as a value: a `create` or `update` of the named tables
    /// through this executor writes nothing and answers `Error::Suppressed`. Reads, deletes and
    /// every other table go through. Made by `Executor::suppress`.
    Suppressed,
    suppress
);

/// The executor a `load_async` handle runs its query on: every statement it sends is
/// marked, so its event says `is_async()`. A value wrapped around one executor, as the guards
/// are: nothing is ambient.
#[allow(clippy::redundant_pub_crate, reason = "`pub` would show in tests/ui")]
pub(crate) struct AsyncLoad<'a, E> {
    inner: By<'a, E>,
}

impl<'a, E: Executor> AsyncLoad<'a, E> {
    pub(crate) const fn over(inner: &'a E) -> Self {
        Self {
            inner: By::Ref(inner),
        }
    }
}

impl<E: Executor> sealed::Sealed for AsyncLoad<'_, E> {}

impl<E: Executor> Executor for AsyncLoad<'_, E> {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> crate::exec::erased::Slotted {
        crate::exec::erased::Slotted::of(AsyncLoad {
            inner: self.inner.shared(),
        })
    }
    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        statement.asynchronous = true;
        self.inner.__fetch(statement)
    }
    fn __execute(&self, mut statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        statement.asynchronous = true;
        self.inner.__execute(statement)
    }
    forward_all!();
}

impl<E: Primary> Primary for AsyncLoad<'_, E> {}
impl<E: InTransaction> InTransaction for AsyncLoad<'_, E> {}

/// The executor a `before_save_in` / `before_destroy_in` hook receives: the write path
/// is generic over every [`Executor`], so the hook is handed this value wrapped around the
/// one the write runs on. It answers every call as the inner executor does and counts as
/// [`Primary`], because a hook only runs inside a write, and a write only starts on a primary.
#[allow(clippy::redundant_pub_crate, reason = "`pub` would show in tests/ui")]
pub(crate) struct AsPrimary<'a, E> {
    inner: By<'a, E>,
}

impl<'a, E: Executor> AsPrimary<'a, E> {
    pub(crate) const fn over(inner: &'a E) -> Self {
        Self {
            inner: By::Ref(inner),
        }
    }
}

impl<E: Executor> sealed::Sealed for AsPrimary<'_, E> {}

impl<E: Executor> Executor for AsPrimary<'_, E> {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> crate::exec::erased::Slotted {
        crate::exec::erased::Slotted::of(AsPrimary {
            inner: self.inner.shared(),
        })
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        self.inner.__fetch(statement)
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        self.inner.__execute(statement)
    }
    forward_all!();
}

impl<E: Executor> Primary for AsPrimary<'_, E> {}

/// The first word of a statement after whitespace, `(`, `-- ..` and `/* .. */` comments
/// (Rails' `build_read_query_regexp`). Linear: a long run of leading comments costs one pass.
fn leading_keyword(sql: &str, dialect: Dialect) -> &str {
    let rest = crate::render::lex::after_comments(sql, dialect);
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    &rest[..end]
}

/// Whether SQLite counts the rows a statement changes: not those of a `CREATE`, a `PRAGMA`
/// or a `BEGIN`.
#[cfg(feature = "sqlite")]
pub fn counts_changes(sql: &str) -> bool {
    let word = leading_keyword(sql, Dialect::Sqlite);
    ["insert", "update", "delete", "replace", "with"]
        .iter()
        .any(|change| word.eq_ignore_ascii_case(change))
}

/// Whether a statement only reads (Rails `write_query?` is its negation): `SELECT`, `WITH`,
/// `EXPLAIN`, `SHOW`, `PRAGMA` and the transaction verbs. Everything else is a write.
#[must_use]
pub fn is_read_statement(sql: &str) -> bool {
    const READS: [&str; 15] = [
        "select",
        "with",
        "explain",
        "show",
        "pragma",
        "begin",
        "commit",
        "rollback",
        "savepoint",
        "release",
        "set",
        "close",
        "declare",
        "fetch",
        "move",
    ];
    // The databases do not agree where a comment in a comment ends: it reads for both.
    [Dialect::Postgres, Dialect::Sqlite]
        .into_iter()
        .all(|dialect| {
            let word = leading_keyword(sql, dialect);
            READS.iter().any(|read| word.eq_ignore_ascii_case(read))
        })
}

/// `ActiveRecord::Base.while_preventing_writes { .. }` as a value: every statement that
/// changes data sent through this executor is `Error::ReadOnly` and never reaches the
/// database; reads go through. Made by `preventing_writes()`; nothing is ambient: an executor
/// that does not go through the guard writes as before.
pub struct PreventWrites<'a, E> {
    inner: By<'a, E>,
    /// `false` only for a role's transaction on the writing role (`Routed::transaction`): the guard
    /// then passes everything through.
    active: bool,
    /// The pool behind `inner`, refusing writes when `active`: a write of several statements
    /// opens its own transaction on it.
    pool: Option<Db>,
}

impl<'a, E: Executor> PreventWrites<'a, E> {
    pub(crate) fn over(inner: &'a E) -> Self {
        Self::over_if(inner, true)
    }

    /// A guard that refuses writes only when `active`.
    pub(crate) fn over_if(inner: &'a E, active: bool) -> Self {
        let pool = inner.__pool().map(|pool| {
            if active {
                pool.refusing_writes()
            } else {
                pool.clone()
            }
        });
        Self {
            inner: By::Ref(inner),
            active,
            pool,
        }
    }

    /// Rails `while_preventing_writes(false) { .. }` nested in a `while_preventing_writes`
    /// block: the executor under the guard, on which writes go through again. The guard itself
    /// stays in force for everything still sent through it.
    #[must_use]
    pub fn allowing_writes(&self) -> &E {
        &self.inner
    }
}

impl<E: Executor> sealed::Sealed for PreventWrites<'_, E> {}

impl<E: Executor> Executor for PreventWrites<'_, E> {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> crate::exec::erased::Slotted {
        crate::exec::erased::Slotted::of(PreventWrites {
            inner: self.inner.shared(),
            active: self.active,
            pool: self.pool.clone(),
        })
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        let refused =
            self.active && (statement.locked || !is_read_statement(statement.sql.as_str()));
        async move {
            if refused {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            self.inner.__fetch(statement).await
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        let refused =
            self.active && (statement.locked || !is_read_statement(statement.sql.as_str()));
        async move {
            if refused {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            self.inner.__execute(statement).await
        }
    }
    fn __preventing_writes(&self) -> bool {
        self.active
    }
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        async {
            let opened = self.inner.__savepoint().await?;
            Ok(opened.map(|s| s.keep(|kept| kept.reads_only |= self.active)))
        }
    }
    forward_core!();
    fn __pool(&self) -> Option<&Db> {
        self.pool.as_ref()
    }
    fn __bulk_pool(&self) -> Option<&Db> {
        self.inner.__bulk_pool().and(self.pool.as_ref())
    }
    fn __no_touch(&self, table: &str) -> bool {
        self.inner.__no_touch(table)
    }
    fn __suppressed(&self, table: &str) -> bool {
        self.inner.__suppressed(table)
    }
    fn __hooks(&self) -> Option<&std::sync::Arc<crate::exec::instrument::Hooks>> {
        self.inner.__hooks()
    }
}

impl<E: Primary> Primary for PreventWrites<'_, E> {}
impl<E: InTransaction> InTransaction for PreventWrites<'_, E> {}

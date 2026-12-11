//! Scoped, explicit write guards (D219): [`NoTouch`] is Rails' `Model.no_touching { .. }` and
//! [`Suppressed`] is `Model.suppress { .. }`, as values instead of a block over class state.
//!
//! A guard wraps one executor and answers for the tables it names. Nothing is ambient: a
//! statement that does not go through the guard is not affected by it, another task holding
//! the plain executor is not either (Rails' `no_touching` is thread-local for the same reason).
//! Guards nest: a guard over a guard answers for both tables sets.

use std::future::Future;

use super::{sealed, Db, Deferred, Dialect, Executor, InTransaction, Primary, Savepoint, Suits};
use super::{DeletingRows, MultiStatement};
use crate::ast::Statement;
use crate::driver::Row;
use crate::error::Error;
use crate::error::Result;
use crate::types::Timestamp;

macro_rules! guard {
    ($(#[$meta:meta])* $name:ident, $field:ident) => {
        $(#[$meta])*
        pub struct $name<'a, E> {
            inner: &'a E,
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
                Self { inner, tables, all, pool }
            }

            fn covers(&self, table: &str) -> bool {
                self.all || self.tables.contains(&table)
            }
        }

        impl<E: Executor> sealed::Sealed for $name<'_, E> {}

        impl<E: Executor> Executor for $name<'_, E> {
            fn dialect(&self) -> Dialect {
                self.inner.dialect()
            }
            fn now(&self) -> Timestamp {
                self.inner.now()
            }
            fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
                self.inner.__fetch(statement)
            }
            fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
                self.inner.__execute(statement)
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
            fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
                self.inner.__later(key, columns, statement)
            }
            fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
                self.inner.__take_later(key)
            }
            fn __in_transaction(&self) -> bool {
                self.inner.__in_transaction()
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
            fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
                self.inner.__savepoint()
            }
            fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
                self.inner.__report(uses)
            }
            fn __instantiated(&self, model: &'static str, count: usize) {
                self.inner.__instantiated(model, count);
            }
            fn __target_verified(&self, key: &str) -> bool {
                self.inner.__target_verified(key)
            }
            fn __verified(&self, key: String) {
                self.inner.__verified(key);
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
    /// `Model.no_touching { .. }` as a value (D219): `touch`, `touch_later` and the touches a
    /// `belongs_to(.., touch)` makes leave the named tables alone while a write goes through
    /// this executor. Made by [`Executor::no_touching`] / [`Executor::no_touching_all`].
    NoTouch, no_touch
);

guard!(
    /// `Model.suppress { .. }` as a value (D219): a `create` or `update` of the named tables
    /// through this executor writes nothing and answers `Error::Suppressed`. Reads, deletes and
    /// every other table go through. Made by [`Executor::suppress`].
    Suppressed, suppress
);

/// The executor a `load_async` handle runs its query on (D235): every statement it sends is
/// marked, so its event says `is_async()`. A value wrapped around one executor, as the guards
/// are: nothing is ambient.
pub(crate) struct AsyncLoad<'a, E> {
    inner: &'a E,
}

impl<'a, E: Executor> AsyncLoad<'a, E> {
    pub(crate) const fn over(inner: &'a E) -> Self {
        Self { inner }
    }
}

impl<E: Executor> sealed::Sealed for AsyncLoad<'_, E> {}

impl<E: Executor> Executor for AsyncLoad<'_, E> {
    fn dialect(&self) -> Dialect {
        self.inner.dialect()
    }
    fn now(&self) -> Timestamp {
        self.inner.now()
    }
    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        statement.asynchronous = true;
        self.inner.__fetch(statement)
    }
    fn __execute(&self, mut statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        statement.asynchronous = true;
        self.inner.__execute(statement)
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
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.inner.__later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.inner.__take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.inner.__in_transaction()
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
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        self.inner.__savepoint()
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.inner.__report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.inner.__instantiated(model, count);
    }
    fn __target_verified(&self, key: &str) -> bool {
        self.inner.__target_verified(key)
    }
    fn __verified(&self, key: String) {
        self.inner.__verified(key);
    }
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
    fn __preventing_writes(&self) -> bool {
        self.inner.__preventing_writes()
    }
}

impl<E: Primary> Primary for AsyncLoad<'_, E> {}
impl<E: InTransaction> InTransaction for AsyncLoad<'_, E> {}

/// The executor a `before_write_in` / `before_delete_in` hook receives (D395): the write path
/// is generic over every [`Executor`], so the hook is handed this value wrapped around the
/// one the write runs on. It answers every call as the inner executor does and counts as
/// [`Primary`], because a hook only runs inside a write, and a write only starts on a primary.
pub(crate) struct AsPrimary<'a, E> {
    inner: &'a E,
}

impl<'a, E: Executor> AsPrimary<'a, E> {
    pub(crate) const fn over(inner: &'a E) -> Self {
        Self { inner }
    }
}

impl<E: Executor> sealed::Sealed for AsPrimary<'_, E> {}

impl<E: Executor> Executor for AsPrimary<'_, E> {
    fn dialect(&self) -> Dialect {
        self.inner.dialect()
    }
    fn now(&self) -> Timestamp {
        self.inner.now()
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        self.inner.__fetch(statement)
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        self.inner.__execute(statement)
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
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.inner.__later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.inner.__take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.inner.__in_transaction()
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
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        self.inner.__savepoint()
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.inner.__report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.inner.__instantiated(model, count);
    }
    fn __target_verified(&self, key: &str) -> bool {
        self.inner.__target_verified(key)
    }
    fn __verified(&self, key: String) {
        self.inner.__verified(key);
    }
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
    fn __preventing_writes(&self) -> bool {
        self.inner.__preventing_writes()
    }
}

impl<E: Executor> Primary for AsPrimary<'_, E> {}

/// The first word of a statement after whitespace, `(`, `-- ..` and `/* .. */` comments
/// (Rails' `build_read_query_regexp`). Linear: a long run of leading comments costs one pass.
fn leading_keyword(sql: &str) -> &str {
    let mut rest = sql;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '(');
        if let Some(after) = rest.strip_prefix("--") {
            rest = after.split_once('\n').map_or("", |(_, tail)| tail);
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.split_once("*/").map_or("", |(_, tail)| tail);
        } else {
            break;
        }
    }
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    &rest[..end]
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
    let word = leading_keyword(sql);
    READS.iter().any(|read| word.eq_ignore_ascii_case(read))
}

/// `ActiveRecord::Base.while_preventing_writes { .. }` as a value: every statement that
/// changes data sent through this executor is `Error::ReadOnly` and never reaches the
/// database; reads go through. Made by `preventing_writes()`; nothing is ambient: an executor
/// that does not go through the guard writes as before.
pub struct PreventWrites<'a, E> {
    inner: &'a E,
    /// `false` only for a role's transaction on the writing role (`Routed::transaction`): the guard
    /// then passes everything through.
    active: bool,
}

impl<'a, E: Executor> PreventWrites<'a, E> {
    pub(crate) const fn over(inner: &'a E) -> Self {
        Self {
            inner,
            active: true,
        }
    }

    /// A guard that refuses writes only when `active`.
    pub(crate) const fn over_if(inner: &'a E, active: bool) -> Self {
        Self { inner, active }
    }

    /// Rails `while_preventing_writes(false) { .. }` nested in a `while_preventing_writes`
    /// block: the executor under the guard, on which writes go through again. The guard itself
    /// stays in force for everything still sent through it.
    #[must_use]
    pub const fn allowing_writes(&self) -> &'a E {
        self.inner
    }
}

impl<E: Executor> sealed::Sealed for PreventWrites<'_, E> {}

impl<E: Executor> Executor for PreventWrites<'_, E> {
    fn dialect(&self) -> Dialect {
        self.inner.dialect()
    }
    fn now(&self) -> Timestamp {
        self.inner.now()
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
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        self.inner.__defer(deferred)
    }
    fn __deleting(&self) -> Option<&DeletingRows> {
        self.inner.__deleting()
    }
    fn __destroyed(&self) -> Option<&DeletingRows> {
        self.inner.__destroyed()
    }
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.inner.__later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.inner.__take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.inner.__in_transaction()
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
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        self.inner.__savepoint()
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.inner.__report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.inner.__instantiated(model, count);
    }
    fn __target_verified(&self, key: &str) -> bool {
        self.inner.__target_verified(key)
    }
    fn __verified(&self, key: String) {
        self.inner.__verified(key);
    }
    fn __hooks(&self) -> Option<&std::sync::Arc<crate::exec::instrument::Hooks>> {
        self.inner.__hooks()
    }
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
    fn __preventing_writes(&self) -> bool {
        self.active
    }
}

impl<E: Primary> Primary for PreventWrites<'_, E> {}
impl<E: InTransaction> InTransaction for PreventWrites<'_, E> {}

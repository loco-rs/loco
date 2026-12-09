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
use crate::error::Result;
use crate::types::Timestamp;

macro_rules! guard {
    ($(#[$meta:meta])* $name:ident, $field:ident) => {
        $(#[$meta])*
        pub struct $name<'a, E> {
            inner: &'a E,
            tables: Vec<&'static str>,
            all: bool,
        }

        impl<'a, E: Executor> $name<'a, E> {
            pub(crate) fn over(inner: &'a E, tables: Vec<&'static str>, all: bool) -> Self {
                Self { inner, tables, all }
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
            fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
                self.inner.__later(key, columns, statement)
            }
            fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
                self.inner.__take_later(key)
            }
            fn __in_transaction(&self) -> bool {
                self.inner.__in_transaction()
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
                guard!(@touch $field, self, table)
            }
            fn __suppressed(&self, table: &str) -> bool {
                guard!(@suppress $field, self, table)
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
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.inner.__later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.inner.__take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.inner.__in_transaction()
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
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.inner.__later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.inner.__take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.inner.__in_transaction()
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
}

impl<E: Executor> Primary for AsPrimary<'_, E> {}

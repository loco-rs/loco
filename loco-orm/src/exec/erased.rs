//! Executor erasure: one copy of a write path for every executor.
//!
//! The write and load paths are generic over [`Executor`], so each executor type a program
//! uses (a pool, a transaction, a savepoint, a guard over any of them) gets its own copy of
//! every function on the path, per model. [`DynExec`] is the object-safe face of an
//! executor and [`Erased`] puts it back behind [`Executor`]: a path that takes `Erased` is
//! compiled once per model, whatever it runs on. The price is a boxed future per statement
//! and an indirect call per question asked of the executor.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use super::TxRef;
use super::{sealed, Db, Deferred, DeletingRows, Dialect, Executor, Hooks, Isolation, Savepoint};
use crate::ast::{AssociationUse, Statement};
use crate::driver::{Row, RowCursor};
use crate::error::Result;
use crate::types::Timestamp;

/// A boxed future borrowing the executor.
pub(crate) type DynFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// The object-safe face of an [`Executor`]: every method of the trait, with its futures
/// boxed. Implemented for every executor; reach it through [`Erased`].
pub(crate) trait DynExec: Send + Sync {
    fn dyn_dialect(&self) -> Dialect;
    fn dyn_now(&self) -> Timestamp;
    fn dyn_fetch(&self, statement: Statement) -> DynFuture<'_, Vec<Row>>;
    fn dyn_stream(&self, statement: Statement) -> DynFuture<'_, RowCursor>;
    fn dyn_fetch_first(&self, statement: Statement) -> DynFuture<'_, Option<Row>>;
    fn dyn_execute(&self, statement: Statement) -> DynFuture<'_, u64>;
    fn dyn_defer(&self, deferred: Deferred) -> Result<()>;
    fn dyn_deleting(&self) -> Option<&DeletingRows>;
    fn dyn_destroyed(&self) -> Option<&DeletingRows>;
    fn dyn_later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool;
    fn dyn_take_later(&self, key: &str) -> Option<Vec<&'static str>>;
    fn dyn_in_transaction(&self) -> bool;
    fn dyn_transaction_uuid(&self) -> Option<String>;
    fn dyn_transaction_isolation(&self) -> Option<Isolation>;
    fn dyn_tx_ref(&self) -> Option<TxRef<'_>>;
    fn dyn_in_block(&self) -> bool;
    fn dyn_no_touch(&self, table: &str) -> bool;
    fn dyn_suppressed(&self, table: &str) -> bool;
    fn dyn_preventing_writes(&self) -> bool;
    fn dyn_savepoint(&self) -> DynFuture<'_, Option<Savepoint<'_>>>;
    fn dyn_report(&self, uses: &[AssociationUse]) -> Result<()>;
    fn dyn_instantiated(&self, model: &'static str, count: usize);
    fn dyn_target_verified(&self, key: &str) -> bool;
    fn dyn_verified(&self, key: String);
    fn dyn_dirty_cache(&self);
    fn dyn_hooks(&self) -> Option<&Arc<Hooks>>;
    fn dyn_pool(&self) -> Option<&Db>;
    fn dyn_bulk_pool(&self) -> Option<&Db>;
}

impl<E: Executor> DynExec for E {
    fn dyn_dialect(&self) -> Dialect {
        self.dialect()
    }
    fn dyn_now(&self) -> Timestamp {
        self.now()
    }
    fn dyn_fetch(&self, statement: Statement) -> DynFuture<'_, Vec<Row>> {
        Box::pin(self.__fetch(statement))
    }
    fn dyn_stream(&self, statement: Statement) -> DynFuture<'_, RowCursor> {
        Box::pin(self.__stream(statement))
    }
    fn dyn_fetch_first(&self, statement: Statement) -> DynFuture<'_, Option<Row>> {
        Box::pin(self.__fetch_first(statement))
    }
    fn dyn_execute(&self, statement: Statement) -> DynFuture<'_, u64> {
        Box::pin(self.__execute(statement))
    }
    fn dyn_defer(&self, deferred: Deferred) -> Result<()> {
        self.__defer(deferred)
    }
    fn dyn_deleting(&self) -> Option<&DeletingRows> {
        self.__deleting()
    }
    fn dyn_destroyed(&self) -> Option<&DeletingRows> {
        self.__destroyed()
    }
    fn dyn_later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.__later(key, columns, statement)
    }
    fn dyn_take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.__take_later(key)
    }
    fn dyn_in_transaction(&self) -> bool {
        self.__in_transaction()
    }
    fn dyn_transaction_uuid(&self) -> Option<String> {
        self.transaction_uuid()
    }
    fn dyn_transaction_isolation(&self) -> Option<Isolation> {
        self.transaction_isolation()
    }
    fn dyn_tx_ref(&self) -> Option<TxRef<'_>> {
        self.__tx_ref()
    }
    fn dyn_in_block(&self) -> bool {
        self.__in_block()
    }
    fn dyn_no_touch(&self, table: &str) -> bool {
        self.__no_touch(table)
    }
    fn dyn_suppressed(&self, table: &str) -> bool {
        self.__suppressed(table)
    }
    fn dyn_preventing_writes(&self) -> bool {
        self.__preventing_writes()
    }
    fn dyn_savepoint(&self) -> DynFuture<'_, Option<Savepoint<'_>>> {
        Box::pin(self.__savepoint())
    }
    fn dyn_report(&self, uses: &[AssociationUse]) -> Result<()> {
        self.__report(uses)
    }
    fn dyn_instantiated(&self, model: &'static str, count: usize) {
        self.__instantiated(model, count);
    }
    fn dyn_target_verified(&self, key: &str) -> bool {
        self.__target_verified(key)
    }
    fn dyn_verified(&self, key: String) {
        self.__verified(key);
    }
    fn dyn_dirty_cache(&self) {
        self.__dirty_cache();
    }
    fn dyn_hooks(&self) -> Option<&Arc<Hooks>> {
        self.__hooks()
    }
    fn dyn_pool(&self) -> Option<&Db> {
        self.__pool()
    }
    fn dyn_bulk_pool(&self) -> Option<&Db> {
        self.__bulk_pool()
    }
}

/// An executor behind [`DynExec`]: answers every call as the executor it was made from.
/// It carries none of the marker traits (`Primary`, `InTransaction`, ..): a path takes it
/// only after those were checked on the executor it was handed.
#[derive(Clone, Copy)]
pub(crate) struct Erased<'a> {
    inner: &'a dyn DynExec,
}

impl<'a> Erased<'a> {
    pub(crate) fn new(inner: &'a dyn DynExec) -> Self {
        Self { inner }
    }
}

impl sealed::Sealed for Erased<'_> {}

impl Executor for Erased<'_> {
    fn dialect(&self) -> Dialect {
        self.inner.dyn_dialect()
    }
    fn now(&self) -> Timestamp {
        self.inner.dyn_now()
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        self.inner.dyn_fetch(statement)
    }
    fn __stream(&self, statement: Statement) -> impl Future<Output = Result<RowCursor>> + Send {
        self.inner.dyn_stream(statement)
    }
    fn __fetch_first(
        &self,
        statement: Statement,
    ) -> impl Future<Output = Result<Option<Row>>> + Send {
        self.inner.dyn_fetch_first(statement)
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        self.inner.dyn_execute(statement)
    }
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        self.inner.dyn_defer(deferred)
    }
    fn __deleting(&self) -> Option<&DeletingRows> {
        self.inner.dyn_deleting()
    }
    fn __destroyed(&self) -> Option<&DeletingRows> {
        self.inner.dyn_destroyed()
    }
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.inner.dyn_later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.inner.dyn_take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.inner.dyn_in_transaction()
    }
    fn transaction_uuid(&self) -> Option<String> {
        self.inner.dyn_transaction_uuid()
    }
    fn transaction_isolation(&self) -> Option<Isolation> {
        self.inner.dyn_transaction_isolation()
    }
    fn __tx_ref(&self) -> Option<TxRef<'_>> {
        self.inner.dyn_tx_ref()
    }
    fn __in_block(&self) -> bool {
        self.inner.dyn_in_block()
    }
    fn __no_touch(&self, table: &str) -> bool {
        self.inner.dyn_no_touch(table)
    }
    fn __suppressed(&self, table: &str) -> bool {
        self.inner.dyn_suppressed(table)
    }
    fn __preventing_writes(&self) -> bool {
        self.inner.dyn_preventing_writes()
    }
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        self.inner.dyn_savepoint()
    }
    fn __report(&self, uses: &[AssociationUse]) -> Result<()> {
        self.inner.dyn_report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.inner.dyn_instantiated(model, count);
    }
    fn __target_verified(&self, key: &str) -> bool {
        self.inner.dyn_target_verified(key)
    }
    fn __verified(&self, key: String) {
        self.inner.dyn_verified(key);
    }
    fn __dirty_cache(&self) {
        self.inner.dyn_dirty_cache();
    }
    fn __hooks(&self) -> Option<&Arc<Hooks>> {
        self.inner.dyn_hooks()
    }
    fn __pool(&self) -> Option<&Db> {
        self.inner.dyn_pool()
    }
    fn __bulk_pool(&self) -> Option<&Db> {
        self.inner.dyn_bulk_pool()
    }
}

//! The query cache: an explicit, typed counterpart of Rails'
//! `ActiveRecord::Base.cache { .. }`.
//!
//! A [`Cached`] wraps one executor. Reads that go through it are remembered by their
//! rendered SQL and binds; a repeat is answered from memory and sends nothing. Any write
//! through it empties the cache first, as does a rolled-back transaction block. Nothing is
//! ambient: the cache lives in the `Cached` value (and in the views it hands out), so a
//! statement that does not go through a `Cached` neither reads nor clears one. A write through one
//! also empties the others over its pool, and those of the blocks the task is in, over any pool.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::{
    sealed, By, Db, Deferred, Dialect, Executor, InTransaction, Primary, Savepoint, Transact,
    Transaction,
};
use crate::ast::Statement;
use crate::driver::{Row, RowInner};
use crate::error::{Error, Result};
use crate::hidden::Hidden;
use crate::types::{Bind, Timestamp, Value};

/// How many distinct statements a cache keeps before it drops the least recently used
/// (Rails' `query_cache` default of 100).
pub const DEFAULT_CAPACITY: usize = 100;

/// The pool's `query_cache:` configuration (Rails `database.yml`): `false` turns the query cache
/// off for the pool, `nil` keeps the default size, an integer sets it, any other value (a string
/// such as `"unlimited"`) removes the limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueryCacheSetting {
    /// `query_cache: false`: the pool's cache is not used.
    Disabled,
    /// `query_cache: "unlimited"` (or any non-integer, non-false value): no size limit.
    Unlimited,
    /// `query_cache: 42`: at most this many statements.
    Size(usize),
    /// `query_cache: nil` (or absent): [`DEFAULT_CAPACITY`] statements.
    #[default]
    Default,
}

/// Counters of one cache, shared by every view of it. Read with [`Cached::stats`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Reads answered from the cache; no statement was sent.
    pub hits: u64,
    /// Cacheable reads that had to go to the database.
    pub misses: u64,
    /// Times the cache was emptied (a write, a rolled-back block or [`Cached::clear`]).
    pub clears: u64,
    /// Statements held now.
    pub size: usize,
}

struct Entries {
    map: HashMap<String, Vec<(Arc<RowInner>, bool)>>,
    /// Keys from least to most recently used.
    order: VecDeque<String>,
    capacity: usize,
    /// Bumped by every clear: a read that started before one is not stored.
    generation: u64,
}

/// A read answered from the cache, as [`Cached::on_hit`] reports it.
pub struct CacheHit<'a> {
    sql: &'a str,
    binds: &'a [Bind],
    in_transaction: bool,
    transaction_uuid: Option<String>,
}

impl std::fmt::Debug for CacheHit<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheHit")
            .field("statement", &super::log::Unsent(self.sql, self.binds))
            .field("in_transaction", &self.in_transaction)
            .finish()
    }
}

impl CacheHit<'_> {
    /// The SQL text that was not sent.
    #[must_use]
    pub const fn sql(&self) -> &str {
        self.sql
    }

    /// The bound values, one per placeholder, in order.
    #[must_use]
    pub fn binds(&self) -> Vec<Value> {
        self.binds.iter().filter_map(Bind::to_value).collect()
    }

    /// Whether the cache sits over a transaction or savepoint (Rails' `payload[:transaction]`).
    #[must_use]
    pub const fn in_transaction(&self) -> bool {
        self.in_transaction
    }

    /// The uuid of that transaction, as [`Executor::transaction_uuid`] answers it (Rails'
    /// `payload[:transaction].uuid`); `None` over a pool.
    #[must_use]
    pub fn transaction_uuid(&self) -> Option<&str> {
        self.transaction_uuid.as_deref()
    }
}

type HitHook = Arc<dyn Fn(&CacheHit<'_>) + Send + Sync>;

/// The caches whose writes empty each other: every cache over one pool is in the pool's group (Rails
/// clears the query cache of every thread sharing a connection pool when a write goes through one).
#[derive(Clone, Default)]
pub struct CacheGroup {
    /// Hidden: a member holds the groups it is in.
    members: Arc<Hidden<Mutex<Vec<std::sync::Weak<State>>>>>,
}

impl CacheGroup {
    /// An empty group.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn join(&self, state: &Arc<State>) {
        let mut members = match self.members.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        members.retain(|m| m.strong_count() > 0);
        members.push(Arc::downgrade(state));
    }

    fn clear_all(&self, except: &State) {
        let live: Vec<Arc<State>> = {
            let members = match self.members.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            members
                .iter()
                .filter_map(std::sync::Weak::upgrade)
                .collect()
        };
        for state in live {
            if !std::ptr::eq(Arc::as_ptr(&state), except) {
                state.clear();
            }
        }
    }
}

/// A cache some executor holds, to empty it from elsewhere.
#[doc(hidden)]
#[derive(Clone)]
pub struct CacheHandle(Arc<State>);

/// The caches of the blocks a task is in, the innermost first ([`Executor::cached`], a request with a
/// query cache). A write through a [`Cached`] empties them whatever database they are over: two pools
/// can reach one database (Rails `clear_query_caches_for_current_thread`).
#[derive(Clone, Default)]
pub(super) struct ScopeCaches(Option<Arc<ScopeCache>>);

struct ScopeCache {
    cache: CacheHandle,
    outer: ScopeCaches,
}

impl ScopeCaches {
    /// These and the cache of `exec`, when it has one.
    pub(super) fn with(self, cache: Option<CacheHandle>) -> Self {
        match cache {
            Some(cache) => Self(Some(Arc::new(ScopeCache { cache, outer: self }))),
            None => self,
        }
    }

    fn clear(&self, except: &State) {
        let mut at = self;
        while let Some(held) = &at.0 {
            if !std::ptr::eq(Arc::as_ptr(&held.cache.0), except) {
                held.cache.0.clear();
            }
            at = &held.outer;
        }
    }
}

struct State {
    groups: Mutex<Vec<CacheGroup>>,
    hooks: Mutex<Vec<HitHook>>,
    entries: Mutex<Entries>,
    hits: AtomicU64,
    misses: AtomicU64,
    clears: AtomicU64,
}

impl State {
    fn entries(&self) -> std::sync::MutexGuard<'_, Entries> {
        match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn set_group(&self, group: CacheGroup) {
        match self.groups.lock() {
            Ok(mut g) => g.push(group),
            Err(poisoned) => poisoned.into_inner().push(group),
        }
    }

    /// Empty this cache and every cache in its groups.
    fn clear_group(&self) {
        let groups = match self.groups.lock() {
            Ok(g) => g.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        self.clear();
        for group in groups {
            group.clear_all(self);
        }
    }

    fn clear(&self) {
        self.clears.fetch_add(1, Ordering::Relaxed);
        let mut entries = self.entries();
        entries.map.clear();
        entries.order.clear();
        entries.generation += 1;
    }
}

/// An executor with a query cache over it. See the module docs for the rules.
///
/// ```no_run
/// # use loco_orm::prelude::*;
/// # async fn run(db: &Db) -> Result<()> {
/// db.cached(async |db| {
///     // first read goes to the database, the second is answered from the cache
///     // let a = Task::find(1).one(db).await?; let b = Task::find(1).one(db).await?;
///     assert_eq!(db.stats().misses, 0);
///     Ok(())
/// }).await
/// # }
/// ```
pub struct Cached<'a, E> {
    inner: By<'a, E>,
    state: Arc<State>,
    /// Reads are cached.
    enabled: bool,
    /// Writes empty the cache even while reads are not cached.
    dirties: bool,
}

impl<'a, E: Executor> Cached<'a, E> {
    /// A fresh, empty cache over `inner`, holding up to [`DEFAULT_CAPACITY`] statements.
    pub fn new(inner: &'a E) -> Self {
        Self::with_capacity(inner, DEFAULT_CAPACITY)
    }

    /// A fresh cache that keeps at most `capacity` statements, dropping the least
    /// recently used one beyond that.
    pub fn with_capacity(inner: &'a E, capacity: usize) -> Self {
        Self::holding(By::Ref(inner), capacity)
    }

    /// [`new`](Self::new) over an executor held either way.
    pub(crate) fn over(inner: By<'a, E>) -> Self {
        Self::holding(inner, DEFAULT_CAPACITY)
    }

    fn holding(inner: By<'a, E>, capacity: usize) -> Self {
        let state = Arc::new(State {
            groups: Mutex::new(Vec::new()),
            hooks: Mutex::new(Vec::new()),
            entries: Mutex::new(Entries {
                map: HashMap::new(),
                order: VecDeque::new(),
                capacity,
                generation: 0,
            }),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            clears: AtomicU64::new(0),
        });
        if let Some(h) = inner.__hooks() {
            h.caches.join(&state);
            state.set_group(h.caches.clone());
        }
        Self {
            inner,
            state,
            enabled: true,
            dirties: true,
        }
    }

    /// A fresh cache for a pool configured with `setting`: [`QueryCacheSetting::Disabled`] gives a
    /// handle that does not cache (Rails `query_cache: false`, `assert_cache :off`).
    pub(crate) fn with_setting(inner: &'a E, setting: QueryCacheSetting) -> Self {
        let capacity = match setting {
            QueryCacheSetting::Default => DEFAULT_CAPACITY,
            QueryCacheSetting::Size(n) => n,
            QueryCacheSetting::Unlimited | QueryCacheSetting::Disabled => usize::MAX,
        };
        let mut cache = Self::with_capacity(inner, capacity);
        if setting == QueryCacheSetting::Disabled {
            cache.enabled = false;
            cache.dirties = false;
        }
        cache
    }

    /// The most statements the cache keeps (Rails' `query_cache.@max_size`); `None` is no limit.
    #[must_use]
    pub fn max_size(&self) -> Option<usize> {
        let capacity = self.state.entries().capacity;
        (capacity != usize::MAX).then_some(capacity)
    }

    /// Whether both handles are views of one cache (Rails `assert_same` of two `query_cache`
    /// stores): [`cached`](Self::cached) and [`uncached`](Self::uncached) give such views.
    #[must_use]
    pub fn shares_cache_with<F>(&self, other: &Cached<'_, F>) -> bool {
        std::ptr::eq(Arc::as_ptr(&self.state), Arc::as_ptr(&other.state))
    }

    /// The wrapped executor. Statements sent on it directly bypass the cache and do
    /// not clear it; call [`Cached::clear`] after such a write.
    #[must_use]
    pub fn inner(&self) -> &E {
        &self.inner
    }

    /// Call `hook` for every read this cache answers without sending it, from every view
    /// of the cache (Rails' `sql.active_record` event with `cached: true`). Hooks run on
    /// the task that read; keep them cheap.
    pub fn on_hit<F>(&self, hook: F)
    where
        F: Fn(&CacheHit<'_>) + Send + Sync + 'static,
    {
        match self.state.hooks.lock() {
            Ok(mut hooks) => hooks.push(Arc::new(hook)),
            Err(poisoned) => poisoned.into_inner().push(Arc::new(hook)),
        }
    }

    fn report_hit(&self, statement: &Statement, rows: usize) {
        if let Some(h) = self.inner.__hooks() {
            h.cache_hit(statement, rows, self.inner.dialect());
        }
        let hooks = match self.state.hooks.lock() {
            Ok(hooks) => hooks.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        if hooks.is_empty() {
            return;
        }
        let hit = CacheHit {
            sql: &statement.sql,
            binds: &statement.binds,
            in_transaction: self.inner.__in_transaction(),
            transaction_uuid: self.inner.transaction_uuid(),
        };
        for hook in hooks {
            hook(&hit);
        }
    }

    /// The counters, as they stand now.
    #[must_use]
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.state.hits.load(Ordering::Relaxed),
            misses: self.state.misses.load(Ordering::Relaxed),
            clears: self.state.clears.load(Ordering::Relaxed),
            size: self.state.entries().map.len(),
        }
    }

    /// Number of statements held (Rails' `query_cache.size`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.state.entries().map.len()
    }

    /// True when nothing is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether reads through this view are cached (inside [`uncached`](Self::uncached)
    /// they are not).
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// End the scope: forget everything cached (Rails clears the cache when a `cache` block
    /// ends) and return the final counters, the clear included.
    #[must_use]
    pub fn finish(self) -> CacheStats {
        self.state.clear();
        self.stats()
    }

    /// Forget everything cached.
    pub fn clear(&self) {
        self.state.clear();
    }

    fn view(&self, enabled: bool, dirties: bool) -> Cached<'_, E::__At<'static>> {
        Cached {
            inner: self.inner.__at(),
            state: Arc::clone(&self.state),
            enabled,
            dirties,
        }
    }

    /// Run `f` with reads cached again, over the same cache. Rails' nested `cache { .. }`;
    /// inside [`uncached`](Self::uncached) it turns caching back on and, like Rails, empties
    /// the cache when it ends. Where caching is already on it changes nothing.
    pub async fn cached<F, T>(&self, f: F) -> T
    where
        F: AsyncFnOnce(&Cached<'_, E::__At<'_>>) -> T,
    {
        let turned_on = !self.enabled;
        let view = self.view(true, true);
        let out = crate::exec::scoped(&view, async { f(&view).await }).await;
        if turned_on {
            self.state.clear();
        }
        out
    }

    /// Run `f` with caching off: its reads go to the database and are not remembered.
    /// A write inside still empties the cache (Rails' `uncached(dirties: true)`), so a
    /// block that changes the data cannot leave stale answers behind.
    pub async fn uncached<F, T>(&self, f: F) -> T
    where
        F: AsyncFnOnce(&Cached<'_, E::__At<'_>>) -> T,
    {
        let view = self.view(false, true);
        crate::exec::scoped(&view, async { f(&view).await }).await
    }

    /// [`uncached`](Self::uncached) whose writes leave the cache alone (Rails'
    /// `uncached(dirties: false)`): for a write the caller knows cannot change any
    /// cached read.
    pub async fn uncached_clean<F, T>(&self, f: F) -> T
    where
        F: AsyncFnOnce(&Cached<'_, E::__At<'_>>) -> T,
    {
        let view = self.view(false, false);
        crate::exec::scoped(&view, async { f(&view).await }).await
    }

    /// A write is about to go out.
    fn dirty(&self) {
        if self.enabled || self.dirties {
            self.state.clear_group();
            super::scope_now().caches.clear(&self.state);
        }
    }

    fn lookup(&self, key: &str) -> Option<Vec<Row>> {
        let rows: Vec<Row> = {
            let mut entries = self.state.entries();
            let rows: Vec<Row> = entries
                .map
                .get(key)?
                .iter()
                .map(|(inner, local)| Row::from_shared(Arc::clone(inner), *local))
                .collect();
            if let Some(at) = entries.order.iter().position(|k| k == key) {
                let touched = entries.order.remove(at);
                entries.order.extend(touched);
            }
            rows
        };
        Some(rows)
    }

    /// Keep `rows` under `key` and hand them back (as shared rows, so a later hit can clone
    /// them). Nothing is stored, and the rows come back as they are, when a clear happened
    /// since the read started or the cache holds nothing.
    fn store(&self, key: String, rows: Vec<Row>, generation: u64) -> Vec<Row> {
        {
            let entries = self.state.entries();
            if entries.generation != generation || entries.capacity == 0 {
                return rows;
            }
        }
        let kept: Vec<(Arc<RowInner>, bool)> = rows.into_iter().map(Row::into_shared).collect();
        let rows: Vec<Row> = kept
            .iter()
            .map(|(inner, local)| Row::from_shared(Arc::clone(inner), *local))
            .collect();
        let mut entries = self.state.entries();
        // A clear may have happened since the first look: the check is made again under the lock that stores.
        if entries.generation != generation || entries.capacity == 0 {
            return rows;
        }
        if entries.map.insert(key.clone(), kept).is_none() {
            entries.order.push_back(key);
            while entries.order.len() > entries.capacity {
                if let Some(oldest) = entries.order.pop_front() {
                    entries.map.remove(&oldest);
                }
            }
        }
        drop(entries);
        rows
    }
}

/// What a statement is, as far as the cache is concerned.
#[derive(PartialEq, Eq)]
enum Kind {
    /// A plain read: cached.
    Read,
    /// A locking read (`FOR UPDATE`, `FOR SHARE`): always sent, never remembered.
    Locking,
    /// Anything else, including `INSERT .. RETURNING`: a write.
    Write,
}

fn kind_of(sql: &str) -> Kind {
    let upper = sql.trim_start().to_ascii_uppercase();
    let reads =
        upper.starts_with("SELECT") || upper.starts_with("VALUES") || upper.starts_with('(');
    let with_read = upper.starts_with("WITH")
        && !(upper.contains(" INSERT ")
            || upper.contains(" UPDATE ")
            || upper.contains(" DELETE "));
    if !(reads || with_read) {
        return Kind::Write;
    }
    if [
        " FOR UPDATE",
        " FOR NO KEY UPDATE",
        " FOR SHARE",
        " FOR KEY SHARE",
    ]
    .iter()
    .any(|lock| upper.contains(lock))
    {
        Kind::Locking
    } else {
        Kind::Read
    }
}

fn key_of(statement: &Statement) -> String {
    format!("{}\u{0}{:?}", statement.sql, statement.binds)
}

impl<E: Executor> sealed::Sealed for Cached<'_, E> {}

impl<E: Executor> Executor for Cached<'_, E> {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> crate::exec::erased::Slotted {
        crate::exec::erased::Slotted::of(Cached {
            inner: self.inner.shared(),
            state: Arc::clone(&self.state),
            enabled: self.enabled,
            dirties: self.dirties,
        })
    }
    fn dialect(&self) -> Dialect {
        self.inner.dialect()
    }

    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.inner.__report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.inner.__instantiated(model, count);
    }

    fn __hooks(&self) -> Option<&std::sync::Arc<crate::exec::instrument::Hooks>> {
        self.inner.__hooks()
    }

    fn __deleting(&self) -> Option<&crate::exec::DeletingRows> {
        self.inner.__deleting()
    }
    fn __destroyed(&self) -> Option<&crate::exec::DeletingRows> {
        self.inner.__destroyed()
    }

    fn now(&self) -> Timestamp {
        self.inner.now()
    }

    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            match kind_of(&statement.sql) {
                Kind::Write => {
                    self.dirty();
                    self.inner.__fetch(statement).await
                }
                Kind::Locking => self.inner.__fetch(statement).await,
                Kind::Read if !self.enabled || statement.skip_cache => {
                    self.inner.__fetch(statement).await
                }
                Kind::Read => {
                    let key = key_of(&statement);
                    if let Some(rows) = self.lookup(&key) {
                        self.state.hits.fetch_add(1, Ordering::Relaxed);
                        self.report_hit(&statement, rows.len());
                        return Ok(rows);
                    }
                    self.state.misses.fetch_add(1, Ordering::Relaxed);
                    let generation = self.state.entries().generation;
                    // The cache keeps the rows themselves.
                    statement.receiver = None;
                    let rows = self.inner.__fetch(statement).await?;
                    Ok(self.store(key, rows, generation))
                }
            }
        }
    }

    fn __dirty_cache(&self) {
        self.dirty();
        self.inner.__dirty_cache();
    }

    fn __cache(&self) -> Option<CacheHandle> {
        Some(CacheHandle(self.state.clone()))
    }

    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        async move {
            self.dirty();
            self.inner.__execute(statement).await
        }
    }

    fn __defer(&self, deferred: Deferred) -> Result<()> {
        self.inner.__defer(deferred)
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

    fn __no_touch(&self, table: &str) -> bool {
        self.inner.__no_touch(table)
    }

    fn __suppressed(&self, table: &str) -> bool {
        self.inner.__suppressed(table)
    }

    fn __bulk_pool(&self) -> Option<&Db> {
        let pool = self.inner.__bulk_pool()?;
        self.dirty();
        Some(pool)
    }

    fn __savepoint(
        &self,
    ) -> impl Future<Output = Result<Option<crate::exec::Savepoint<'_>>>> + Send {
        // The write goes through the savepoint, past this view: empty the cache.
        self.dirty();
        self.inner.__savepoint()
    }
}

impl<E: Primary> Primary for Cached<'_, E> {}
impl<E: InTransaction> InTransaction for Cached<'_, E> {}

/// A transaction block on a cached executor hands the block a cached view of the
/// transaction over the same cache. A block that fails is rolled back, and the cache is
/// emptied with it (nothing read inside can be trusted afterwards).
macro_rules! cached_transact {
    ($($inner:ty => $tx:ident),+) => {$(
        impl Cached<'_, $inner> {
            /// Run `f` in a transaction (a savepoint inside one) that reads through this cache:
            /// `Ok` keeps its writes, `Err` undoes them and empties the cache.
            pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
            where
                F: AsyncFnOnce(&Cached<'_, $tx<'_>>) -> Result<T, Er>,
                Er: From<Error>,
            {
                cached_transact!(@run self, f)
            }
        }

        impl Transact for Cached<'_, $inner> {
            type Tx<'t> = Cached<'t, $tx<'t>>;

            fn transaction<F, T, Er>(&self, f: F) -> impl Future<Output = Result<T, Er>>
            where
                F: AsyncFnOnce(&Self::Tx<'_>) -> Result<T, Er>,
                Er: From<Error>,
            {
                async move { cached_transact!(@run self, f) }
            }
        }
    )+};
    (@run $self:ident, $f:ident) => {{
        let (state, enabled, dirties) =
            (Arc::clone(&$self.state), $self.enabled, $self.dirties);
        let out = $self
            .inner
            .transaction(async |tx| {
                let view = Cached { inner: By::Ref(tx), state, enabled, dirties };
                crate::exec::scoped(&view, async { $f(&view).await }).await
            })
            .await;
        if out.is_err() {
            $self.dirty();
        }
        out
    }};
}

cached_transact!(Db => Transaction, Transaction<'_> => Savepoint, Savepoint<'_> => Savepoint);

/// Marks every read it runs as one the query cache must not answer or remember. What
/// `Query::skip_query_cache` hands the relations it loads. Not an API.
#[doc(hidden)]
pub struct Skipping<'a, E>(pub(crate) By<'a, E>);

impl<E: Executor> sealed::Sealed for Skipping<'_, E> {}

impl<E: Executor> Executor for Skipping<'_, E> {
    type __At<'y> = Self;
    fn __at(&self) -> By<'_, Self::__At<'static>> {
        By::Ref(self)
    }
    fn __share(&self) -> crate::exec::erased::Slotted {
        crate::exec::erased::Slotted::of(Skipping(self.0.shared()))
    }
    fn dialect(&self) -> Dialect {
        self.0.dialect()
    }

    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.0.__report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.0.__instantiated(model, count);
    }

    fn __hooks(&self) -> Option<&std::sync::Arc<crate::exec::instrument::Hooks>> {
        self.0.__hooks()
    }

    fn __deleting(&self) -> Option<&crate::exec::DeletingRows> {
        self.0.__deleting()
    }
    fn __destroyed(&self) -> Option<&crate::exec::DeletingRows> {
        self.0.__destroyed()
    }

    fn now(&self) -> Timestamp {
        self.0.now()
    }

    fn __fetch(&self, mut statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        statement.skip_cache = true;
        self.0.__fetch(statement)
    }

    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        self.0.__execute(statement)
    }

    fn __dirty_cache(&self) {
        self.0.__dirty_cache();
    }
}

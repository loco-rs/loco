//! A typed role/shard registry (D1413): Rails `connects_to` + `connected_to(role:, shard:)`,
//! `connected_to_many` and the per-class swaps of `connection_swapping_nested_test`, as values.
//!
//! * [`Registry`] maps a [`Base`] (the abstract class a family of models hangs off) and a
//!   [`ShardKey`] to one [`Db`]. The `Db` already owns the writing pool and, through
//!   `replica_url`, the reading one: the registry adds no pool of its own.
//! * [`Scope`] is an immutable stack of overlays. `scope.role(..)`, `scope.shard(..)` and
//!   `scope.preventing_writes(..)` swap everything; `scope.on(&[bases])` swaps only those bases.
//!   Nesting is a value built from an outer value, and leaving the block is dropping it, so a
//!   panic or an early `?` can never leave a role swapped (Rails' `ensure`).
//! * [`Registry::route`] folds the overlays for one base into a [`Routed`] executor. Reading
//!   routes to the replica pool and implies `preventing_writes`.
//!
//! Nothing is ambient: a statement sent through another handle is not affected by a scope, which
//! is the point of the divergence from Rails' thread-local swap (SPEC §7.6).

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;

use super::{sealed, Db, Deferred, DeletingRows, Dialect, Executor, Primary, Role, Savepoint};
use crate::ast::Statement;
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::types::Timestamp;

use super::guard::is_read_statement;

const fn role_name(role: Role) -> &'static str {
    match role {
        Role::Writing => "writing",
        Role::Reading => "reading",
    }
}

/// A shard name (Rails `shard: :shard_one`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShardKey(pub &'static str);

impl ShardKey {
    /// Rails `ActiveRecord::Base.default_shard`.
    pub const DEFAULT: Self = Self("default");
}

/// A family of models that share one `connects_to` (a Rails abstract class such as
/// `PrimaryBase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Base(pub &'static str);

/// The databases of an application, by base and shard.
#[derive(Clone, Default)]
pub struct Registry {
    databases: Arc<BTreeMap<(Base, ShardKey), Db>>,
}

impl Registry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register `db` as `base` on `shard` (Rails `connects_to shards: { shard => { writing:
    /// .., reading: .. } }`; the `Db` carries both roles). Returns the registry, so calls chain.
    #[must_use]
    pub fn connect(mut self, base: Base, shard: ShardKey, db: Db) -> Self {
        Arc::make_mut(&mut self.databases).insert((base, shard), db);
        self
    }

    /// The shards registered for `base`, in name order.
    #[must_use]
    pub fn shards(&self, base: Base) -> Vec<ShardKey> {
        self.databases
            .keys()
            .filter(|(b, _)| *b == base)
            .map(|(_, s)| *s)
            .collect()
    }

    /// The executor `base` uses under `scope`. `Error::Configuration` when the shard it
    /// resolves to is not registered for the base (Rails `ConnectionNotEstablished`).
    pub fn route(&self, base: Base, scope: &Scope) -> Result<Routed> {
        let mut role = Role::Writing;
        let mut shard = ShardKey::DEFAULT;
        let mut prevent: Option<bool> = None;
        let mut prohibited = false;
        for layer in &scope.layers {
            if layer.bases.as_ref().is_some_and(|b| !b.contains(&base)) {
                continue;
            }
            if layer.prohibit_shard {
                prohibited = true;
            }
            if let Some(r) = layer.role {
                role = r;
                // A role swap forgets an earlier explicit `prevent_writes`.
                prevent = None;
            }
            if let Some(s) = layer.shard {
                if prohibited {
                    // Rails `connection_handling.rb:412` (an `ArgumentError`).
                    return Err(Error::Configuration(
                        "cannot swap `shard` while shard swapping is prohibited.".to_owned(),
                    ));
                }
                shard = s;
            }
            if let Some(p) = layer.prevent {
                prevent = Some(p);
            }
        }
        let db = self.databases.get(&(base, shard)).cloned().ok_or_else(|| {
            // Rails `ConnectionNotDefined` (`connection_handler.rb:216-229`): the selector names the
            // shard unless it is the default, the role unless it is `writing`, and the connection
            // unless it is `ActiveRecord::Base`.
            let selector = [
                (shard != ShardKey::DEFAULT).then(|| format!("'{}' shard", shard.0)),
                (role != Role::Writing).then(|| format!("'{}' role", role_name(role))),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" and ");
            let selector = [
                (base.0 != "ActiveRecord::Base").then(|| base.0.to_owned()),
                (!selector.is_empty()).then_some(selector),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" with ");
            let selector = if selector.is_empty() {
                String::new()
            } else {
                format!(" for {selector}")
            };
            Error::Configuration(format!("No database connection defined{selector}."))
        })?;
        Ok(Routed {
            db,
            base,
            shard,
            role,
            prevent: prevent.unwrap_or(role == Role::Reading),
        })
    }
}

#[derive(Clone, Debug)]
struct Layer {
    bases: Option<Vec<Base>>,
    role: Option<Role>,
    shard: Option<ShardKey>,
    prevent: Option<bool>,
    /// From this overlay on, the bases it names refuse a shard swap.
    prohibit_shard: bool,
}

/// An immutable stack of role, shard and `preventing_writes` swaps. Each method returns a new
/// scope with one more overlay, so the outer scope is untouched.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    layers: Vec<Layer>,
}

impl Scope {
    /// No swap: every base is writing, on the default shard.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn with(&self, layer: Layer) -> Self {
        let mut layers = self.layers.clone();
        layers.push(layer);
        Self { layers }
    }

    /// Every base switches to `role` (Rails `ActiveRecord::Base.connected_to(role:)`).
    #[must_use]
    pub fn role(&self, role: Role) -> Self {
        self.on_all().role(role)
    }

    /// Every base switches to `shard`. Leaves the role as it is.
    #[must_use]
    pub fn shard(&self, shard: ShardKey) -> Self {
        self.on_all().shard(shard)
    }

    /// Every base gets an explicit `preventing_writes` (Rails `connected_to(prevent_writes:)`).
    #[must_use]
    pub fn preventing_writes(&self, prevent: bool) -> Self {
        self.on_all().preventing_writes(prevent)
    }

    fn on_all(&self) -> On<'_> {
        On {
            scope: self,
            bases: None,
        }
    }

    /// Only `bases` swap (Rails `PrimaryBase.connected_to` and `connected_to_many([..])`).
    #[must_use]
    pub fn on(&self, bases: &[Base]) -> On<'_> {
        On {
            scope: self,
            bases: Some(bases.to_vec()),
        }
    }
}

/// A swap aimed at some bases of a [`Scope`].
pub struct On<'a> {
    scope: &'a Scope,
    bases: Option<Vec<Base>>,
}

impl On<'_> {
    fn layer(&self, role: Option<Role>, shard: Option<ShardKey>, prevent: Option<bool>) -> Scope {
        self.scope.with(Layer {
            bases: self.bases.clone(),
            role,
            shard,
            prevent,
            prohibit_shard: false,
        })
    }

    /// From here on a shard swap on these bases is `Error::Configuration` when the scope is
    /// routed (Rails `prohibit_shard_swapping` + `ArgumentError: cannot swap`). The outer scope
    /// is untouched, so there is nothing to recover.
    #[must_use]
    pub fn prohibit_shard_swapping(&self) -> Scope {
        self.scope.with(Layer {
            bases: self.bases.clone(),
            role: None,
            shard: None,
            prevent: None,
            prohibit_shard: true,
        })
    }

    /// Switch to `role` with an explicit `preventing_writes`
    /// (`connected_to(role:, prevent_writes:)`).
    #[must_use]
    pub fn role_preventing(&self, role: Role, prevent: bool) -> Scope {
        self.layer(Some(role), None, Some(prevent))
    }

    /// Switch to `role`.
    #[must_use]
    pub fn role(&self, role: Role) -> Scope {
        self.layer(Some(role), None, None)
    }

    /// Switch to `shard`.
    #[must_use]
    pub fn shard(&self, shard: ShardKey) -> Scope {
        self.layer(None, Some(shard), None)
    }

    /// Set `preventing_writes` regardless of role.
    #[must_use]
    pub fn preventing_writes(&self, prevent: bool) -> Scope {
        self.layer(None, None, Some(prevent))
    }

    /// Switch role and shard at once (`connected_to(role:, shard:)`).
    #[must_use]
    pub fn connected_to(&self, role: Role, shard: ShardKey) -> Scope {
        self.layer(Some(role), Some(shard), None)
    }
}

/// The executor a [`Registry`] resolved for one base: the writing pool, or the replica pool
/// when the role is [`Role::Reading`]. Reading implies `preventing_writes`.
///
/// It is `Primary` because the role is data, not a type: a write on a reading or prevented
/// executor is `Error::ReadOnly` at run time, as in Rails.
#[derive(Clone)]
pub struct Routed {
    db: Db,
    base: Base,
    shard: ShardKey,
    role: Role,
    prevent: bool,
}

impl Routed {
    /// The base this executor was resolved for.
    #[must_use]
    pub const fn base(&self) -> Base {
        self.base
    }

    /// The shard it resolved to.
    #[must_use]
    pub const fn shard(&self) -> ShardKey {
        self.shard
    }

    /// The role it resolved to.
    #[must_use]
    pub const fn role(&self) -> Role {
        self.role
    }

    /// `base:shard:role`, what Rails shows as `connection_pool.db_config.name`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{}:{}:{}", self.base.0, self.shard.0, role_name(self.role))
    }

    /// The `Db` under it (its writing side).
    #[must_use]
    pub const fn db(&self) -> &Db {
        &self.db
    }

    /// Whether a write sent through this executor is refused: a reading role or a
    /// `preventing_writes` scope (Rails `connected_to(role: :reading)` implies `prevent_writes`).
    #[must_use]
    pub fn is_preventing_writes(&self) -> bool {
        refuses_writes(self.prevent, self.role)
    }

    /// Rails `connected_to(role: :reading) { Model.transaction { .. } }`: a transaction on the role's
    /// pool (the replica pool for a reading role, the primary pool otherwise). The block gets an
    /// executor that is the transaction itself, guarded when the role or scope prevents writes: a
    /// write in it is `Error::ReadOnly` and the block rolls back (the error is the block's result).
    ///
    /// # Errors
    /// The block's own error, or the database's.
    pub async fn transaction<F, T, Er>(&self, f: F) -> Result<T, Er>
    where
        F: AsyncFnOnce(&super::guard::PreventWrites<'_, super::Transaction<'_>>) -> Result<T, Er>,
        Er: From<Error>,
    {
        let tx = self
            .db
            .begin_planned_on(&super::TxOptions::new(), true, self.role == Role::Reading)
            .await?;
        let outcome = {
            let guard = super::guard::PreventWrites::over_if(&tx, self.is_preventing_writes());
            f(&guard).await
        };
        match outcome {
            Ok(value) => {
                tx.finish().await?;
                Ok(value)
            }
            Err(error) => {
                tx.rollback().await.ok();
                Err(error)
            }
        }
    }
}

/// The one rule of which writes a role refuses: a reading role, or any scope that prevents writes.
/// `Routed` (run-time, `Primary`) and `RoleDb` (compile-time: not `Primary`) both use it; `RoleDb`
/// exists so `Db::connected_to(role)` rejects a typed write at compile time, `Routed` so a scope
/// stack of roles, shards and `preventing_writes` can route to the executor Rails would pick.
pub(crate) const fn refuses_writes(prevent: bool, role: Role) -> bool {
    prevent || matches!(role, Role::Reading)
}

/// Rails `ActiveRecord::Middleware::DatabaseSelector` with its `Resolver::Session`, as a value: reads
/// go to the replica unless this session wrote less than `delay` ago, and a write request records its
/// time. Nothing is ambient (Rails keeps the time in the session cookie): the caller keeps the value,
/// as it would the cookie, and passes the clock reading.
///
/// ```
/// # use loco_orm::DatabaseSelector;
/// # use std::time::Duration;
/// let at = |s| chrono::DateTime::from_timestamp(s, 0).unwrap();
/// let session = DatabaseSelector::new(Duration::from_secs(2));
/// assert!(!session.reads_from_primary(at(100)));
/// let session = session.after_write(at(100));
/// assert!(session.reads_from_primary(at(101)));
/// assert!(!session.reads_from_primary(at(102)));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatabaseSelector {
    delay: std::time::Duration,
    last_write: Option<Timestamp>,
}

impl DatabaseSelector {
    /// A session that has not written, with Rails' `delay:` (2 seconds there).
    #[must_use]
    pub const fn new(delay: std::time::Duration) -> Self {
        Self {
            delay,
            last_write: None,
        }
    }

    /// The session after a write request at `at` (Rails `update_last_write_timestamp`).
    #[must_use]
    pub const fn after_write(self, at: Timestamp) -> Self {
        Self {
            last_write: Some(at),
            ..self
        }
    }

    /// The time of the last write, if any (Rails `Session#last_write_timestamp`).
    #[must_use]
    pub const fn last_write(&self) -> Option<Timestamp> {
        self.last_write
    }

    /// Rails `read_from_primary?`: a write less than `delay` ago, so the replica may not have it yet.
    #[must_use]
    pub fn reads_from_primary(&self, now: Timestamp) -> bool {
        self.last_write.is_some_and(|written| {
            now.signed_duration_since(written)
                .to_std()
                .map_or(true, |elapsed| elapsed < self.delay)
        })
    }

    /// The role a request runs under: a write request, or a read within the delay of the last write,
    /// is `Writing`; any other read is `Reading` (Rails `Resolver#read` / `#write`).
    #[must_use]
    pub fn role(&self, now: Timestamp, read_request: bool) -> Role {
        if read_request && !self.reads_from_primary(now) {
            Role::Reading
        } else {
            Role::Writing
        }
    }

    /// The [`Scope`] for that role (`prevent_writes: false` for a write request, as Rails' resolver
    /// sets), to pass to [`Registry::route`].
    #[must_use]
    pub fn scope(&self, now: Timestamp, read_request: bool) -> Scope {
        let role = self.role(now, read_request);
        Scope::new()
            .role(role)
            .preventing_writes(role == Role::Reading)
    }
}

impl sealed::Sealed for Routed {}
impl Executor for Routed {
    fn dialect(&self) -> Dialect {
        self.db.dialect()
    }
    fn now(&self) -> Timestamp {
        self.db.now()
    }
    fn __fetch(&self, statement: Statement) -> impl Future<Output = Result<Vec<Row>>> + Send {
        let refused = self.prevent && !is_read_statement(statement.sql.as_str());
        async move {
            if refused {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            match self.role {
                Role::Writing => self.db.__fetch(statement).await,
                Role::Reading => self.db.replica().__fetch(statement).await,
            }
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        let refused = refuses_writes(self.prevent, self.role);
        async move {
            if refused && !is_read_statement(statement.sql.as_str()) {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            match self.role {
                Role::Writing => self.db.__execute(statement).await,
                // A read statement (`SELECT`, `EXPLAIN`, `SHOW`) runs on the replica pool, as
                // `connected_to(role: :reading) { connection.execute("SELECT 1") }` does in Rails;
                // the replica executor itself refuses every `execute`.
                Role::Reading => self.db.replica().__fetch(statement).await.map(|_| 0),
            }
        }
    }
    fn __defer(&self, deferred: Deferred) -> Result<()> {
        self.db.__defer(deferred)
    }
    fn __deleting(&self) -> Option<&DeletingRows> {
        self.db.__deleting()
    }
    fn __later(&self, key: String, columns: Vec<&'static str>, statement: Statement) -> bool {
        self.db.__later(key, columns, statement)
    }
    fn __take_later(&self, key: &str) -> Option<Vec<&'static str>> {
        self.db.__take_later(key)
    }
    fn __in_transaction(&self) -> bool {
        self.db.__in_transaction()
    }
    fn __tx_ref(&self) -> Option<super::TxRef<'_>> {
        self.db.__tx_ref()
    }
    fn __in_block(&self) -> bool {
        self.db.__in_block()
    }
    fn __savepoint(&self) -> impl Future<Output = Result<Option<Savepoint<'_>>>> + Send {
        self.db.__savepoint()
    }
    fn __report(&self, uses: &[crate::ast::AssociationUse]) -> Result<()> {
        self.db.__report(uses)
    }
    fn __instantiated(&self, model: &'static str, count: usize) {
        self.db.__instantiated(model, count);
    }
    fn __target_verified(&self, key: &str) -> bool {
        self.db.__target_verified(key)
    }
    fn __verified(&self, key: String) {
        self.db.__verified(key);
    }
    fn __hooks(&self) -> Option<&Arc<super::instrument::Hooks>> {
        self.db.__hooks()
    }
    fn __pool(&self) -> Option<&Db> {
        self.db.__pool()
    }
    fn __bulk_pool(&self) -> Option<&Db> {
        self.db.__bulk_pool()
    }
    fn __no_touch(&self, table: &str) -> bool {
        self.db.__no_touch(table)
    }
    fn __suppressed(&self, table: &str) -> bool {
        self.db.__suppressed(table)
    }
    fn __preventing_writes(&self) -> bool {
        self.prevent
    }
}

impl Primary for Routed {}

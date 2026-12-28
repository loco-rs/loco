//! A typed role/shard registry: Rails `connects_to` + `connected_to(role:, shard:)`,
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
//! is the point of the divergence from Rails' thread-local swap.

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
        Role::Named(name) => name,
    }
}

/// What a role of a registered database was opened from (Rails `pool.db_config`): its configuration's name and database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleConfig {
    /// The configuration's name (`primary`, `readonly`, ..).
    pub name: String,
    /// The database it names.
    pub database: Option<String>,
}

/// A shard name (Rails `shard: :shard_one`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShardKey(pub &'static str);

impl ShardKey {
    /// Rails `ActiveRecord::Base.default_shard`.
    pub const DEFAULT: Self = Self("default");

    /// An integer shard key (Rails `connects_to shards: { 0 => .., 1 => .. }`): its decimal text, interned once per number.
    #[must_use]
    pub fn int(n: i64) -> Self {
        use std::sync::{Mutex, OnceLock};
        static KEYS: OnceLock<Mutex<std::collections::HashMap<i64, &'static str>>> =
            OnceLock::new();
        let mut keys = KEYS
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let name: &'static str = if let Some(name) = keys.get(&n).copied() {
            name
        } else {
            let leaked: &'static str = Box::leak(n.to_string().into_boxed_str());
            keys.insert(n, leaked);
            leaked
        };
        drop(keys);
        Self(name)
    }

    /// The number of an integer key.
    #[must_use]
    pub fn as_int(&self) -> Option<i64> {
        self.0.parse().ok()
    }
}

/// A family of models that share one `connects_to` (a Rails abstract class such as
/// `PrimaryBase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Base(pub &'static str);

impl Base {
    /// Rails `ActiveRecord::Base`: the root every model hangs off.
    pub const ROOT: Self = Self("ActiveRecord::Base");

    /// Rails `ApplicationRecord`, the abstract class an application's models inherit from.
    pub const APPLICATION_RECORD: Self = Self("ApplicationRecord");

    /// Rails `AbstractClass.table_name`: an abstract class has none.
    #[must_use]
    pub const fn table_name(self) -> Option<&'static str> {
        None
    }

    /// Rails `AbstractClass.columns_hash`: `TableNotSpecified`, since there is no table to read.
    ///
    /// # Errors
    /// Always [`Error::TableNotSpecified`].
    #[allow(clippy::unused_async, reason = "kept async: callers `.await` it")]
    #[allow(clippy::unused_async_trait_impl, reason = "trait method is async")]
    pub async fn columns_hash(self, _db: &Db) -> Result<Vec<String>> {
        Err(Error::TableNotSpecified { class: self.0 })
    }

    /// Rails `AbstractClass.attribute_names`: the columns of its table, none when it has no table.
    pub async fn attribute_names(self, db: &Db) -> Vec<String> {
        self.columns_hash(db).await.unwrap_or_default()
    }
}

/// The databases of an application, by base and shard.
#[derive(Clone, Default)]
pub struct Registry {
    databases: Arc<BTreeMap<(Base, ShardKey), Db>>,
    #[allow(dead_code)]
    caches: crate::exec::CacheGroup,
    /// The `(base, shard)` pairs registered with a writing role only (Rails `two: { writing: :default }`).
    writing_only: Arc<std::collections::BTreeSet<(Base, ShardKey)>>,
    /// The configuration each role of a `(base, shard)` was opened from (Rails `pool.db_config`).
    configs: Arc<BTreeMap<(Base, ShardKey, &'static str), RoleConfig>>,
    /// The databases of named roles (`connect_named`).
    named: Arc<BTreeMap<(Base, ShardKey, &'static str), Db>>,
    /// What Rails calls `ActiveRecord.writing_role` / `reading_role`: `Writing` / `Reading` unless the application renamed them.
    roles: Option<(Role, Role)>,
    /// The shard a base uses when none is named: the one set with `with_default_shard`, else the first one it was connected to
    /// (Rails `Base.default_shard`).
    default_shards: Arc<BTreeMap<Base, ShardKey>>,
    /// The class set with `primary_abstract_class` (Rails `Base.application_record_class`).
    primary_abstract: Option<Base>,
    /// The connection specification name a primary class connected under (Rails
    /// `connection_specification_name`): a primary class shares `ActiveRecord::Base`'s pool.
    spec_names: Arc<BTreeMap<Base, Base>>,
    /// Subscribers of `!connection.active_record`, called when a pool is registered.
    connect_hooks: Arc<Vec<ConnectHook>>,
}

/// What a connect subscriber sees (Rails' `!connection.active_record` payload: `config`, `connection_name`, `role`, `shard`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectEvent {
    /// The database the pool was opened on (Rails `config`): its dialect.
    pub config: crate::error::Dialect,
    /// The base the pool was registered as (Rails `connection_name`).
    pub connection_name: &'static str,
    /// The role: `"writing"` for a `Db` that carries both roles, else the name it was registered under.
    pub role: &'static str,
    /// The shard.
    pub shard: ShardKey,
}

type ConnectHook = Arc<dyn Fn(&ConnectEvent) + Send + Sync>;

impl Registry {
    /// Subscribe to the registration of pools (Rails `ActiveSupport::Notifications.subscribe("!connection.active_record")`): `hook` is
    /// called for each [`connect`](Self::connect), [`connect_writing_only`](Self::connect_writing_only) and
    /// [`connect_named`](Self::connect_named) after it.
    #[must_use]
    pub fn on_connect(mut self, hook: impl Fn(&ConnectEvent) + Send + Sync + 'static) -> Self {
        Arc::make_mut(&mut self.connect_hooks).push(Arc::new(hook));
        self
    }

    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rails `primary_abstract_class`: `base` is the application's primary class, the one that shares
    /// `ActiveRecord::Base`'s connection. Naming the same class again is fine.
    ///
    /// # Errors
    /// [`Error::Configuration`] (Rails `ArgumentError`) when another class is already the primary
    /// abstract class: there can only be one.
    pub fn primary_abstract_class(mut self, base: Base) -> Result<Self> {
        if let Some(current) = self.primary_abstract
            && current != base
        {
            return Err(Error::Configuration(format!(
                "The `primary_abstract_class` is already set to {}(abstract). There can only be one `primary_abstract_class` in an application.",
                current.0
            )));
        }
        self.primary_abstract = Some(base);
        Ok(self)
    }

    /// Rails `application_record_class?`: the primary abstract class when one is set, else
    /// `ApplicationRecord`.
    #[must_use]
    pub fn application_record_class(&self, base: Base) -> bool {
        match self.primary_abstract {
            Some(primary) => base == primary,
            None => base == Base::APPLICATION_RECORD,
        }
    }

    /// Rails `primary_class?`: `ActiveRecord::Base` or the application record class.
    #[must_use]
    pub fn primary_class(&self, base: Base) -> bool {
        base == Base::ROOT || self.application_record_class(base)
    }

    /// Rails `abstract_class?` of a class the registry knows: every class but `ActiveRecord::Base`.
    #[must_use]
    pub fn abstract_class(&self, base: Base) -> bool {
        base != Base::ROOT
    }

    /// Rails `connection_specification_name`: the name `base` connected under, `ActiveRecord::Base` for a primary class.
    #[must_use]
    pub fn connection_specification_name(&self, base: Base) -> Base {
        self.spec_names.get(&base).copied().unwrap_or(base)
    }

    /// The name `base` connects under now (fixed when `connects_to` runs, as Rails does).
    fn bind_name(&mut self, base: Base) -> Base {
        if self.primary_class(base) {
            Arc::make_mut(&mut self.spec_names).insert(base, Base::ROOT);
            Base::ROOT
        } else {
            base
        }
    }

    /// Register `db` as `base` on `shard` (Rails `connects_to shards: { shard => { writing:
    /// .., reading: .. } }`; the `Db` carries both roles). Returns the registry, so calls chain.
    #[must_use]
    pub fn connect(mut self, base: Base, shard: ShardKey, db: Db) -> Self {
        let base = self.bind_name(base);
        let config = crate::exec::Executor::dialect(&db);
        Arc::make_mut(&mut self.databases).insert((base, shard), db);
        self.note_shard(base, shard);
        self.announce(config, base, "writing", shard);
        self
    }

    /// Tell the [`on_connect`](Self::on_connect) hooks of a pool that is registered now.
    fn announce(
        &self,
        config: crate::error::Dialect,
        base: Base,
        role: &'static str,
        shard: ShardKey,
    ) {
        let event = ConnectEvent {
            config,
            connection_name: base.0,
            role,
            shard,
        };
        for hook in self.connect_hooks.iter() {
            hook(&event);
        }
    }

    fn note_shard(&mut self, base: Base, shard: ShardKey) {
        Arc::make_mut(&mut self.default_shards)
            .entry(base)
            .or_insert(shard);
    }

    /// Rails `Base.default_shard`: the first shard `base` was connected to (`connects_to shards: { not_default: .. }`), or
    /// [`ShardKey::DEFAULT`] for a base with none.
    #[must_use]
    pub fn default_shard(&self, base: Base) -> ShardKey {
        let base = self.connection_specification_name(base);
        self.default_shards
            .get(&base)
            .copied()
            .unwrap_or(ShardKey::DEFAULT)
    }

    /// Every database registered, in base and shard order (Rails `connection_pool_list(:all)`).
    #[must_use]
    pub fn pools(&self) -> Vec<&Db> {
        self.databases.values().collect()
    }

    /// Rails `handler.retrieve_connection_pool(name, shard:)`: the database registered for `base` on `shard`, if any.
    #[must_use]
    pub fn retrieve_connection_pool(&self, base: Base, shard: ShardKey) -> Option<&Db> {
        let base = self.connection_specification_name(base);
        self.databases.get(&(base, shard))
    }

    /// Rails `handler.remove_connection_pool(name, shard:)`: `base` on `shard` is no longer registered (the other shards stay).
    #[must_use]
    pub fn remove_connection_pool(mut self, base: Base, shard: ShardKey) -> Self {
        let base = self.connection_specification_name(base);
        Arc::make_mut(&mut self.databases).remove(&(base, shard));
        Arc::make_mut(&mut self.writing_only).remove(&(base, shard));
        self
    }

    /// Rails `handler.connected?(name, shard:)`: a pool is registered there and it holds a connection.
    #[must_use]
    pub fn connected(&self, base: Base, shard: ShardKey) -> bool {
        let base = self.connection_specification_name(base);
        self.databases
            .get(&(base, shard))
            .is_some_and(|db| db.connection_pool().connected())
    }

    /// [`Registry::connect`] with a writing role only: routing to the reading role of that shard is
    /// `Error::ConnectionNotDefined` (Rails `connects_to shards: { two: { writing: :default } }`).
    #[must_use]
    pub fn connect_writing_only(mut self, base: Base, shard: ShardKey, db: Db) -> Self {
        let base = self.bind_name(base);
        let config = crate::exec::Executor::dialect(&db);
        Arc::make_mut(&mut self.databases).insert((base, shard), db);
        Arc::make_mut(&mut self.writing_only).insert((base, shard));
        self.note_shard(base, shard);
        self.announce(config, base, "writing", shard);
        self
    }

    /// Register a database for the named role `role` of `(base, shard)` (Rails `connects_to database: { secondary: { .. } }`):
    /// `connected_to(role: Role::Named(role))` routes to it. That is also how the roles that
    /// [`with_default_roles`](Self::with_default_roles) named get a database of their own.
    #[must_use]
    pub fn connect_named(
        mut self,
        base: Base,
        shard: ShardKey,
        role: &'static str,
        db: Db,
    ) -> Self {
        let base = self.bind_name(base);
        let config = crate::exec::Executor::dialect(&db);
        Arc::make_mut(&mut self.named).insert((base, shard, role), db);
        self.note_shard(base, shard);
        self.announce(config, base, role, shard);
        self
    }

    /// Rails `ActiveRecord.writing_role = ..; reading_role = ..`: the roles a request without an explicit role runs under, and the one
    /// that prevents writes. A role that is neither is a named role.
    #[must_use]
    pub const fn with_default_roles(mut self, writing: Role, reading: Role) -> Self {
        self.roles = Some((writing, reading));
        self
    }

    /// Rails `setup_shared_connection_pool` (the fixtures' shared connection): every `(base, shard)` that has a role registered must
    /// have a writing pool under the writing role's name, so the other roles can share it.
    ///
    /// # Errors
    /// `Error::Configuration` naming the first role and shard whose writing pool is missing.
    pub fn setup_shared_connection_pool(&self) -> Result<()> {
        let writing = self.writing_role();
        for (base, shard, role) in self.named.keys().map(|(b, s, r)| (*b, *s, *r)) {
            let has_writing = match writing {
                Role::Named(n) => self.named.contains_key(&(base, shard, n)),
                _ => self.databases.contains_key(&(base, shard)),
            };
            if !has_writing {
                return Err(Error::Configuration(format!(
                    "The `pool_config` for the :{role} role and :{} shard was `nil`. Please check your configuration. If you want your writing role to be something other than `:writing` set `config.active_record.writing_role` in your application configuration. The same setting should be applied for the `reading_role` if applicable.",
                    shard.0
                )));
            }
        }
        Ok(())
    }

    /// Rails `Base.default_shard = shard`: the shard `base` runs on when a request names none. Wins over the first
    /// shard connected, whichever order the two calls come in.
    #[must_use]
    pub fn with_default_shard(mut self, base: Base, shard: ShardKey) -> Self {
        Arc::make_mut(&mut self.default_shards).insert(base, shard);
        self
    }

    /// The role of a write request (Rails `ActiveRecord.writing_role`).
    #[must_use]
    pub fn writing_role(&self) -> Role {
        self.roles.map_or(Role::Writing, |(w, _)| w)
    }

    /// The role of a read request (Rails `ActiveRecord.reading_role`).
    #[must_use]
    pub fn reading_role(&self) -> Role {
        self.roles.map_or(Role::Reading, |(_, r)| r)
    }

    /// Record the configuration `role` of `(base, shard)` was opened from (Rails `retrieve_connection_pool(..).db_config`).
    #[must_use]
    pub fn with_config(
        mut self,
        base: Base,
        shard: ShardKey,
        role: Role,
        config: RoleConfig,
    ) -> Self {
        let base = self.bind_name(base);
        Arc::make_mut(&mut self.configs).insert((base, shard, role_name(role)), config);
        self
    }

    /// Rails `connection_pool_list(role)`: the identity of every pool that serves `role` (`None` is every role: the writing
    /// pools, then the reading ones, then those of named roles), in registration order of base and shard. A reading role
    /// that shares the writing pool has no pool of its own and is not listed twice.
    #[must_use]
    pub fn pool_ids(&self, role: Option<Role>) -> Vec<u64> {
        let mut out = Vec::new();
        for ((base, shard), db) in self.databases.iter() {
            let reading_listed = !self.writing_only.contains(&(*base, *shard));
            for r in [Role::Writing, Role::Reading] {
                if role.is_some_and(|want| want != r) {
                    continue;
                }
                if r == Role::Reading
                    && (!reading_listed || db.pool_id(r) == db.pool_id(Role::Writing))
                {
                    continue;
                }
                out.push(db.pool_id(r));
            }
        }
        for ((_, _, name), db) in self.named.iter() {
            let id = db.pool_id(Role::Writing);
            if role.is_none_or(|want| want == Role::Named(name)) && !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// Rails `ActiveRecord.disconnect_all!`: close every connection of every pool the registry holds (idle ones now, the ones in use
    /// when they come back); the next statement opens new ones. Returns how many it closed.
    pub async fn disconnect_all(&self) -> usize {
        let mut closed = 0;
        for db in self.databases.values().chain(self.named.values()) {
            closed += db.flush_idle(0).await;
        }
        closed
    }

    /// The shards registered for `base`, in name order.
    #[must_use]
    pub fn shards(&self, base: Base) -> Vec<ShardKey> {
        let base = self.connection_specification_name(base);
        self.databases
            .keys()
            .filter(|(b, _)| *b == base)
            .map(|(_, s)| *s)
            .collect()
    }

    /// Rails `Base.shard_keys`: the shards a `connects_to shards:` named, without the default shard. Empty for a base
    /// that connects to one database.
    #[must_use]
    pub fn shard_keys(&self, base: Base) -> Vec<ShardKey> {
        self.shards(base)
            .into_iter()
            .filter(|s| *s != ShardKey::DEFAULT)
            .collect()
    }

    /// Rails `Base.sharded?`: the base connects to named shards.
    #[must_use]
    pub fn sharded(&self, base: Base) -> bool {
        !self.shard_keys(base).is_empty()
    }

    /// Rails `connected_to_all_shards`: the executor of every shard of `base` under `scope`, in shard order. A base with
    /// no named shard has none.
    ///
    /// # Errors
    /// As [`Registry::route`].
    pub fn route_all_shards(&self, base: Base, scope: &Scope) -> Result<Vec<Routed>> {
        self.shard_keys(base)
            .into_iter()
            .map(|shard| self.route(base, &scope.shard(shard)))
            .collect()
    }

    /// Whether anything was connected as `base`, on any shard and for any role.
    fn connects(&self, base: Base) -> bool {
        self.databases.keys().any(|(b, _)| *b == base)
            || self.named.keys().any(|(b, _, _)| *b == base)
    }

    /// The database of `role`, which is `kind` to Rails: the one [`connect_named`](Self::connect_named)
    /// registered under its name, else, for the writing and the reading role, the one
    /// [`connect`](Self::connect) registered for both. A role that `connect_named` gave a database
    /// anywhere has none where it did not.
    fn database(&self, base: Base, shard: ShardKey, role: Role, kind: Role) -> Option<Db> {
        if let Role::Named(name) = role {
            if let Some(db) = self.named.get(&(base, shard, name)) {
                return Some(db.clone());
            }
            if matches!(kind, Role::Named(_)) || self.named.keys().any(|(_, _, n)| *n == name) {
                return None;
            }
        }
        self.databases
            .get(&(base, shard))
            .filter(|_| kind == Role::Writing || !self.writing_only.contains(&(base, shard)))
            .cloned()
    }

    /// The executor `base` uses under `scope`. `Error::ConnectionNotDefined` when nothing is
    /// connected for the role and shard it resolves to, and `Error::Configuration` for a scope that
    /// names [`Base::ROOT`] among its bases (Rails' `NotImplementedError` of `connected_to_many`) or is for `base`
    /// alone when that never connected (Rails' of `connected_to`).
    pub fn route(&self, base: Base, scope: &Scope) -> Result<Routed> {
        let mut role = self.writing_role();
        let mut shard = self.default_shard(base);
        let named = base;
        let base = self.connection_specification_name(base);
        let mut prevent: Option<bool> = None;
        let mut prohibited = false;
        for layer in &scope.layers {
            if layer
                .bases
                .as_ref()
                .is_some_and(|b| b.contains(&Base::ROOT))
            {
                return Err(Error::Configuration(
                    "connected_to_many can only be called on ActiveRecord::Base. `Scope::on` takes the bases that swap, \
                     and every base is under `ActiveRecord::Base`: leave `on` out, as in \
                     `Scope::new().connected_to(role, shard)`"
                        .to_owned(),
                ));
            }
            if layer.bases.as_ref().is_some_and(|b| !b.contains(&named)) {
                continue;
            }
            let alone = !layer.prohibit_shard && layer.bases.as_ref().is_some_and(|b| b.len() == 1);
            if alone && !self.connects(base) {
                // Rails `connection_handling.rb:143`.
                return Err(Error::Configuration(
                    "calling `connected_to` is only allowed on the abstract class that established the connection."
                        .to_owned(),
                ));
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
        // The role as the behaviour sees it: the renamed writing / reading roles are `Writing` / `Reading`.
        let kind = if role == self.writing_role() {
            Role::Writing
        } else if role == self.reading_role() {
            Role::Reading
        } else {
            role
        };
        let db = self.database(base, shard, role, kind).ok_or_else(|| {
            // Rails `ConnectionNotDefined` (`connection_handler.rb:216-229`).
            Error::ConnectionNotDefined {
                connection_name: base.0.to_owned(),
                shard: shard.0.to_owned(),
                role: role_name(role).to_owned(),
            }
        })?;
        let prevent = prevent.unwrap_or(kind == Role::Reading);
        Ok(Routed {
            refusing: refuses_writes(prevent, kind).then(|| db.refusing_writes()),
            db,
            base: named,
            shard,
            role,
            kind,
            prevent,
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

    /// Every base switches to `role` with an explicit `preventing_writes` (Rails
    /// `ActiveRecord::Base.connected_to(role:, prevent_writes:)`).
    #[must_use]
    pub fn role_preventing(&self, role: Role, prevent: bool) -> Self {
        self.on_all().role_preventing(role, prevent)
    }

    /// Every base switches role and shard at once (Rails `ActiveRecord::Base.connected_to(role:, shard:)`).
    #[must_use]
    pub fn connected_to(&self, role: Role, shard: ShardKey) -> Self {
        self.on_all().connected_to(role, shard)
    }

    /// No base may switch shards from here on (Rails `ActiveRecord::Base.prohibit_shard_swapping`); see
    /// [`On::prohibit_shard_swapping`].
    #[must_use]
    pub fn prohibit_shard_swapping(&self) -> Self {
        self.on_all().prohibit_shard_swapping()
    }

    const fn on_all(&self) -> On<'_> {
        On {
            scope: self,
            bases: None,
        }
    }

    /// Only `bases` swap (Rails `PrimaryBase.connected_to` and `connected_to_many([..])`).
    /// [`Base::ROOT`] is not one of them: [`Registry::route`] refuses a scope that swaps it.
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
    /// is untouched, so there is nothing to recover. On [`Base::ROOT`] it holds for every base.
    #[must_use]
    pub fn prohibit_shard_swapping(&self) -> Scope {
        self.scope.with(Layer {
            bases: self
                .bases
                .clone()
                .filter(|bases| !bases.contains(&Base::ROOT)),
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

/// Rails `ActiveRecord::Middleware::ShardSelector`: the [`Scope`] a request runs under. The resolver names the
/// request's shard; with `lock` (the default) a shard swap inside the request is refused (Rails
/// `prohibit_shard_swapping`), and `on(&[..])` limits both to some bases (Rails `class_name:`).
pub struct ShardSelector<F> {
    resolver: F,
    lock: bool,
    bases: Option<Vec<Base>>,
}

impl<F: Fn() -> ShardKey> ShardSelector<F> {
    /// A selector whose `resolver` picks the shard of a request.
    #[must_use]
    pub const fn new(resolver: F) -> Self {
        Self {
            resolver,
            lock: true,
            bases: None,
        }
    }

    /// Rails `lock: false`: the request may swap shards itself.
    #[must_use]
    pub const fn lock(mut self, lock: bool) -> Self {
        self.lock = lock;
        self
    }

    /// Rails `class_name:`: only these bases switch shard; [`Base::ROOT`], Rails' default, is all of them.
    #[must_use]
    pub fn on(mut self, bases: &[Base]) -> Self {
        self.bases = (!bases.contains(&Base::ROOT)).then(|| bases.to_vec());
        self
    }

    /// Rails `middleware.call(env)`: run `app` under the request's scope and hand back what it returns.
    pub fn call<R>(&self, app: impl FnOnce(&Scope) -> R) -> R {
        app(&self.scope())
    }

    /// The scope the request runs under.
    #[must_use]
    pub fn scope(&self) -> Scope {
        let base = Scope::new();
        let on = On {
            scope: &base,
            bases: self.bases.clone(),
        };
        let selected = on.shard((self.resolver)());
        if self.lock {
            On {
                scope: &selected,
                bases: self.bases.clone(),
            }
            .prohibit_shard_swapping()
        } else {
            selected
        }
    }
}

impl Scope {
    /// Rails `Base.shard_swapping_prohibited?` for `base` under this scope.
    #[must_use]
    pub fn shard_swapping_prohibited(&self, base: Base) -> bool {
        self.layers.iter().any(|layer| {
            layer.prohibit_shard
                && layer
                    .bases
                    .as_ref()
                    .is_none_or(|bases| bases.contains(&base))
        })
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
    /// The role as the caller named it.
    role: Role,
    /// What it behaves as: `Writing`, `Reading` or a named role.
    kind: Role,
    prevent: bool,
    /// `db` refusing writes, when this role or scope refuses them: a write of several statements
    /// opens its own transaction on it.
    refusing: Option<Db>,
}

impl Routed {
    /// Run `fut` with this executor as the one statements use when none is named
    /// ([`Current`](crate::Current)), as [`Db::scope`] does for a database (Rails `connected_to(..) { .. }`).
    pub fn scope<F: std::future::IntoFuture>(
        &self,
        fut: F,
    ) -> impl Future<Output = F::Output> + use<F> {
        crate::exec::scoped(self, fut.into_future())
    }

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

    /// The configuration this role was registered with ([`Registry::with_config`]).
    #[must_use]
    pub fn db_config(&self, registry: &Registry) -> Option<RoleConfig> {
        registry
            .configs
            .get(&(
                registry.connection_specification_name(self.base),
                self.shard,
                role_name(self.role),
            ))
            .cloned()
    }

    /// The identity of the pool this executor sends to ([`Db::pool_id`] for its role).
    #[must_use]
    pub fn pool_id(&self) -> u64 {
        self.db.pool_id(self.kind)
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
    pub const fn is_preventing_writes(&self) -> bool {
        refuses_writes(self.prevent, self.kind)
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
            .begin_planned_on(&super::TxOptions::new(), true, self.kind == Role::Reading)
            .await?;
        let outcome = {
            let guard = super::guard::PreventWrites::over_if(&tx, self.is_preventing_writes());
            super::scoped(&guard, async { f(&guard).await }).await
        };
        self.db.end_block(tx, outcome.is_ok(), false).await?;
        outcome
    }
}

/// The one rule of which writes a role refuses: a reading role, or any scope that prevents writes.
/// `Routed` (run-time, `Primary`) and `RoleDb` (compile-time: not `Primary`) both use it; `RoleDb`
/// exists so `Db::connected_to(role)` rejects a typed write at compile time, `Routed` so a scope
/// stack of roles, shards and `preventing_writes` can route to the executor Rails would pick.
pub const fn refuses_writes(prevent: bool, role: Role) -> bool {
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

    /// Rails `reading_request?`: whether a request with the HTTP verb `method` only reads (`GET` and `HEAD`).
    #[must_use]
    pub fn is_reading_method(method: &str) -> bool {
        matches!(method, "GET" | "HEAD")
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

    /// The [`Scope`] for that role to pass to [`Registry::route`]: `prevent_writes` for every read request, also one that
    /// runs on the writing role because the session wrote a moment ago, and not for a write request (Rails'
    /// `Resolver#read` is `connected_to(role: .., prevent_writes: true)`, `#write` is `prevent_writes: false`).
    #[must_use]
    pub fn scope(&self, now: Timestamp, read_request: bool) -> Scope {
        let role = self.role(now, read_request);
        Scope::new().role(role).preventing_writes(read_request)
    }
}

/// What the selector reads and writes of a request's session (Rails `DatabaseSelector::Resolver::Session`, or a subclass of
/// it): the time of the last write, kept by the application wherever it keeps a session (a cookie, a cache, a hash).
/// `update_last_write` is called after every write request, also one that failed (Rails' `ensure`).
pub trait SelectorContext {
    /// The time of the last write; the epoch when there was none (Rails `Time.at(0)`).
    fn last_write(&self) -> Timestamp;
    /// Record a write at `now`.
    fn update_last_write(&mut self, now: Timestamp);
    /// Rails `context.save(response)`: copy what the session learned into the response.
    fn save(&mut self, _response: &mut serde_json::Map<String, serde_json::Value>) {}
}

/// Rails' `Session`: the last write in a store as milliseconds since the epoch (`session[:last_write]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session<S: SessionStore> {
    store: S,
}

/// The key-value store a [`Session`] keeps `last_write` in (Rails `session[:last_write]`).
pub trait SessionStore {
    /// The stored timestamp in milliseconds since the epoch, if any.
    fn last_write(&self) -> Option<i64>;
    /// Store it.
    fn set_last_write(&mut self, millis: i64);
}

impl SessionStore for Option<i64> {
    fn last_write(&self) -> Option<i64> {
        *self
    }
    fn set_last_write(&mut self, millis: i64) {
        *self = Some(millis);
    }
}

impl<S: SessionStore> Session<S> {
    /// A session over `store`.
    #[must_use]
    pub const fn new(store: S) -> Self {
        Self { store }
    }

    /// The store (Rails `session.session`).
    #[must_use]
    pub const fn store(&self) -> &S {
        &self.store
    }

    /// Rails `Session.convert_time_to_timestamp`: milliseconds since the epoch.
    #[must_use]
    pub(crate) const fn convert_time_to_timestamp(time: Timestamp) -> i64 {
        time.timestamp_millis()
    }

    /// Rails `Session.convert_timestamp_to_time`: the epoch for no timestamp.
    #[must_use]
    pub(crate) fn convert_timestamp_to_time(timestamp: Option<i64>) -> Timestamp {
        Timestamp::from_timestamp_millis(timestamp.unwrap_or(0)).unwrap_or_default()
    }
}

impl<S: SessionStore> SelectorContext for Session<S> {
    fn last_write(&self) -> Timestamp {
        Self::convert_timestamp_to_time(self.store.last_write())
    }
    fn update_last_write(&mut self, now: Timestamp) {
        self.store
            .set_last_write(Self::convert_time_to_timestamp(now));
    }
}

/// Rails `DatabaseSelector::Resolver` over a [`SelectorContext`]: `read` and `write` give the [`Scope`] the request runs
/// under, `write` records the time afterwards. Nothing is ambient: the caller routes the scope with a [`Registry`].
#[derive(Clone, Debug)]
pub struct Resolver<C: SelectorContext> {
    context: C,
    delay: std::time::Duration,
}

impl<C: SelectorContext> Resolver<C> {
    /// Rails `SEND_TO_REPLICA_DELAY`: 2 seconds.
    pub const SEND_TO_REPLICA_DELAY: std::time::Duration = std::time::Duration::from_secs(2);

    /// A resolver with Rails' default delay.
    #[must_use]
    pub const fn new(context: C) -> Self {
        Self {
            context,
            delay: Self::SEND_TO_REPLICA_DELAY,
        }
    }

    /// Rails `delay:`.
    #[must_use]
    pub const fn delay(mut self, delay: std::time::Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The context (Rails `resolver.context`).
    #[must_use]
    pub const fn context(&self) -> &C {
        &self.context
    }

    /// Rails `read_from_primary?`: the last write is less than `delay` ago.
    #[must_use]
    pub(crate) fn read_from_primary(&self, now: Timestamp) -> bool {
        now.signed_duration_since(self.context.last_write())
            .to_std()
            .map_or(true, |elapsed| elapsed < self.delay)
    }

    /// Rails `resolver.read { .. }`: the scope of a read request (the replica when the last write is older than
    /// the delay, else the primary; writes refused either way).
    #[must_use]
    pub fn read(&self, now: Timestamp) -> Scope {
        let role = if self.read_from_primary(now) {
            Role::Writing
        } else {
            Role::Reading
        };
        Scope::new().role(role).preventing_writes(true)
    }

    /// Rails `resolver.write { .. }`: run `body` with the writing scope (writes allowed), then record the write at
    /// `now`, also when `body` failed.
    pub async fn write<T, F, Fut>(&mut self, now: Timestamp, body: F) -> T
    where
        F: FnOnce(Scope) -> Fut,
        Fut: Future<Output = T>,
    {
        let out = body(Scope::new().role(Role::Writing).preventing_writes(false)).await;
        self.context.update_last_write(now);
        out
    }

    /// Rails `resolver.update_context(response)`.
    pub fn update_context(&mut self, response: &mut serde_json::Map<String, serde_json::Value>) {
        self.context.save(response);
    }
}

impl sealed::Sealed for Routed {}
impl Executor for Routed {
    type __At<'y> = Self;
    fn __at(&self) -> crate::exec::By<'_, Self::__At<'static>> {
        crate::exec::By::Ref(self)
    }
    fn __share(&self) -> crate::exec::erased::Slotted {
        crate::exec::erased::Slotted::of(self.clone())
    }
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
            match self.kind {
                Role::Writing | Role::Named(_) => self.db.__fetch(statement).await,
                Role::Reading => self.db.replica().__fetch(statement).await,
            }
        }
    }
    fn __execute(&self, statement: Statement) -> impl Future<Output = Result<u64>> + Send {
        let refused = refuses_writes(self.prevent, self.kind);
        async move {
            if refused && !is_read_statement(statement.sql.as_str()) {
                return Err(Error::read_only(statement.sql.as_str()));
            }
            match self.kind {
                Role::Writing | Role::Named(_) => self.db.__execute(statement).await,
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
    fn __destroyed(&self) -> Option<&DeletingRows> {
        self.db.__destroyed()
    }
    fn __later(
        &self,
        key: String,
        columns: Vec<&'static str>,
        own: bool,
        statement: Statement,
    ) -> bool {
        self.db.__later(key, columns, own, statement)
    }
    fn __take_later(&self, key: &str, for_good: bool) -> Option<Vec<&'static str>> {
        self.db.__take_later(key, for_good)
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
    fn __hooks(&self) -> Option<&Arc<super::instrument::Hooks>> {
        self.db.__hooks()
    }
    fn __pool(&self) -> Option<&Db> {
        self.refusing.as_ref().or_else(|| self.db.__pool())
    }
    fn __bulk_pool(&self) -> Option<&Db> {
        self.refusing.as_ref().or_else(|| self.db.__bulk_pool())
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

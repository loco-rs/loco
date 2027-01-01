//! This module contains the core components and traits for building a web
//! server application.
#[doc(hidden)]
pub mod object;
#[doc(hidden)]
pub mod scopes;

#[cfg(loco_db)]
use std::path::Path;

use std::{
    any::{Any, TypeId},
    future::Future,
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use async_trait::async_trait;
use axum::{extract::FromRef, Router as AxumRouter};
use dashmap::DashMap;
use futures_util::future::BoxFuture;

use crate::error_reporter::ErrorReporter;
#[cfg(feature = "mailer")]
use crate::mailer::EmailSender;

use crate::{
    bgworker,
    boot::{shutdown_signal, BootResult, ServeParams, StartMode},
    cache::{self},
    clock::Clock,
    config::Config,
    controller::{PathParams, RouteSet, RouteTable},
    environment::Environment,
    server,
    storage::{self, Storage},
    task::Tasks,
    Result,
};

/// Type-safe heterogeneous storage for arbitrary application data
#[derive(Default, Debug)]
pub struct SharedStore {
    // Use DashMap for concurrent access with fine-grained locking
    storage: DashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl SharedStore {
    /// Insert a value of type T into the shared store
    ///
    /// # Example
    /// ```
    /// # use loco_rs::app::SharedStore;
    /// let shared_store = SharedStore::default();
    ///
    /// #[derive(Debug)]
    /// struct TestService {
    ///     name: String,
    ///     value: i32,
    /// }
    ///
    /// let service = TestService {
    ///     name: "test".to_string(),
    ///     value: 100,
    /// };
    ///
    /// shared_store.insert(service);
    /// assert!(shared_store.contains::<TestService>());
    /// ```
    pub fn insert<T: 'static + Send + Sync>(&self, val: T) {
        self.storage.insert(TypeId::of::<T>(), Box::new(val));
    }

    /// Remove a value of type T from the shared store
    ///
    /// Returns `Some(T)` if the value was present and removed, `None` otherwise.
    ///
    /// # Example
    /// ```
    /// # use loco_rs::app::SharedStore;
    /// let shared_store = SharedStore::default();
    ///
    /// struct TestService {
    ///     name: String,
    ///     value: i32,
    /// }
    ///
    /// let service = TestService {
    ///     name: "test".to_string(),
    ///     value: 100,
    /// };
    ///
    /// shared_store.insert(service);
    /// assert!(shared_store.contains::<TestService>());
    ///
    /// // Remove and get the value
    /// let removed_service_opt = shared_store.remove::<TestService>();
    /// assert!(removed_service_opt.is_some(), "Service should be present");
    /// // Assert fields individually instead of comparing the whole struct
    /// if let Some(removed_service) = removed_service_opt {
    ///      assert_eq!(removed_service.name, "test");
    ///      assert_eq!(removed_service.value, 100);
    /// }
    /// // Ensure it's gone
    /// assert!(!shared_store.contains::<TestService>());
    ///
    /// // Trying to remove again returns None
    /// assert!(shared_store.remove::<TestService>().is_none());
    /// ```
    #[must_use]
    pub fn remove<T: 'static + Send + Sync>(&self) -> Option<T> {
        self.storage
            .remove(&TypeId::of::<T>())
            .map(|(_, v)| v) // Extract the Box<dyn Any>
            .and_then(|any| any.downcast::<T>().ok()) // Downcast to Box<T>
            .map(|boxed| *boxed) // Dereference the Box<T> to get T
    }

    /// Get a reference to a value of type T from the shared store.
    ///
    /// Returns `None` if the value doesn't exist.
    /// The reference is valid for as long as the returned `RefGuard` is held.
    /// If you need to clone the value, you can do so directly from the
    /// returned reference, or use the `get` method instead.
    ///
    /// # Example
    /// ```
    /// # use loco_rs::app::SharedStore;
    /// let shared_store = SharedStore::default();
    ///
    /// #[derive(Clone)]
    /// struct TestService {
    ///     name: String,
    ///     value: i32,
    /// }
    ///
    /// let service = TestService {
    ///     name: "test".to_string(),
    ///     value: 100,
    /// };
    ///
    /// shared_store.insert(service);
    ///
    /// // Get a reference to the service
    /// let service_ref = shared_store.get_ref::<TestService>().expect("Service not found");
    /// // Access fields directly
    /// assert_eq!(service_ref.name, "test");
    /// assert_eq!(service_ref.value, 100);
    ///
    /// // Clone if needed (the field itself)
    /// let name_clone = service_ref.name.clone();
    /// assert_eq!(name_clone, "test");
    ///
    /// // Compute values from the reference
    /// let name_len = service_ref.name.len();
    /// assert_eq!(name_len, 4);
    /// ```
    #[must_use]
    pub fn get_ref<T: 'static + Send + Sync>(&self) -> Option<RefGuard<'_, T>> {
        let type_id = TypeId::of::<T>();
        self.storage.get(&type_id).map(|r| RefGuard::<T> {
            inner: r,
            _phantom: std::marker::PhantomData,
        })
    }

    /// Get a clone of a value of type T from the shared store.
    /// Requires T to implement Clone.
    ///
    /// Returns `None` if the value doesn't exist.
    /// This method clones the stored value.
    /// If cloning is not desired or T does not implement Clone,
    /// use `get_ref` instead.
    ///
    /// # Example
    /// ```
    /// # use loco_rs::app::SharedStore;
    /// let shared_store = SharedStore::default();
    ///
    /// #[derive(Clone)]
    /// struct TestService {
    ///     name: String,
    ///     value: i32,
    /// }
    ///
    /// let service = TestService {
    ///     name: "test".to_string(),
    ///     value: 100,
    /// };
    ///
    /// shared_store.insert(service);
    ///
    /// // Get a clone of the service
    /// let service_clone_opt = shared_store.get::<TestService>();
    /// assert!(service_clone_opt.is_some(), "Service not found");
    /// // Assert fields individually
    /// if let Some(ref service_clone) = service_clone_opt {
    ///     assert_eq!(service_clone.name, "test");
    ///     assert_eq!(service_clone.value, 100);
    /// }
    /// ```
    #[must_use]
    pub fn get<T: 'static + Send + Sync + Clone>(&self) -> Option<T> {
        self.get_ref::<T>().map(|guard| (*guard).clone())
    }

    /// Check if the shared store contains a value of type T
    ///
    /// # Example
    /// ```
    /// # use loco_rs::app::SharedStore;
    /// let shared_store = SharedStore::default();
    ///
    /// struct TestService {
    ///     name: String,
    ///     value: i32,
    /// }
    ///
    /// let service = TestService {
    ///     name: "test".to_string(),
    ///     value: 100,
    /// };
    ///
    /// shared_store.insert(service);
    /// assert!(shared_store.contains::<TestService>());
    /// assert!(!shared_store.contains::<String>());
    /// ```
    #[must_use]
    pub fn contains<T: 'static + Send + Sync>(&self) -> bool {
        self.storage.contains_key(&TypeId::of::<T>())
    }
}

// A wrapper around DashMap's Ref type that erases the exact type
// but provides deref to the target type
pub struct RefGuard<'a, T: 'static + Send + Sync> {
    inner: dashmap::mapref::one::Ref<'a, TypeId, Box<dyn Any + Send + Sync>>,
    _phantom: std::marker::PhantomData<&'a T>,
}

impl<T: 'static + Send + Sync> std::ops::Deref for RefGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // This is safe because we only create a RefGuard for a specific type
        // after looking it up by its TypeId
        #[allow(clippy::coerce_container_to_any)]
        self.inner
            .value()
            .downcast_ref::<T>()
            .expect("Type mismatch in RefGuard")
    }
}

/// The application context: everything a handler, job or task reaches the app
/// through.
///
/// The parts are the fields of [`Components`], read as `ctx.db` or
/// `ctx.config`. They are shared, so cloning a context copies nothing, and
/// every request and every layer can hold one. Setting a field
/// (`ctx.config.server.port = 5150`) changes this context alone: other clones
/// keep the value they had.
///
/// A field is borrowed or cloned, not moved out: `ctx.config.clone()`.
#[derive(Clone)]
#[allow(clippy::module_name_repetitions)]
pub struct AppContext(Arc<Shared>);

/// What the clones of a context share.
#[derive(Clone)]
struct Shared {
    components: Components,
    /// The key of `auth.session.secret`, worked out when the first cookie is
    /// read ([`cookies::key`](crate::auth::cookies::key)).
    #[cfg(feature = "auth")]
    cookie_key: std::sync::OnceLock<crate::auth::cookies::Key>,
    /// The jobs this process runs at once. A changed context keeps it: the limit
    /// is the app's, not the clone's.
    job_slots: bgworker::in_process::Slots,
}

impl AppContext {
    pub(crate) fn job_slots(&self) -> &bgworker::in_process::Slots {
        &self.0.job_slots
    }

    #[cfg(feature = "auth")]
    pub(crate) fn cookie_key(&self) -> &std::sync::OnceLock<crate::auth::cookies::Key> {
        &self.0.cookie_key
    }
}

impl std::ops::Deref for AppContext {
    type Target = Components;

    fn deref(&self) -> &Components {
        &self.0.components
    }
}

impl std::ops::DerefMut for AppContext {
    fn deref_mut(&mut self) -> &mut Components {
        let shared = Arc::make_mut(&mut self.0);
        // The secret may be about to change.
        #[cfg(feature = "auth")]
        {
            shared.cookie_key = std::sync::OnceLock::new();
        }
        &mut shared.components
    }
}

impl From<Components> for AppContext {
    fn from(components: Components) -> Self {
        Self(Arc::new(Shared {
            components,
            #[cfg(feature = "auth")]
            cookie_key: std::sync::OnceLock::new(),
            job_slots: bgworker::in_process::Slots::default(),
        }))
    }
}

/// Lets a handler take one part of the context: `State(db): State<Db>`.
macro_rules! part_of_context {
    ($($(#[$cfg:meta])* $field:ident: $type:ty),* $(,)?) => {$(
        $(#[$cfg])*
        impl FromRef<AppContext> for $type {
            fn from_ref(ctx: &AppContext) -> Self {
                ctx.$field.clone()
            }
        }
    )*};
}

part_of_context! {
    environment: Environment,
    #[cfg(loco_db)]
    db: loco_orm::Db,
    queue_provider: Option<Arc<bgworker::Queue>>,
    config: Config,
    #[cfg(feature = "mailer")]
    mailer: EmailSender,
    storage: Arc<Storage>,
    cache: Arc<cache::Cache>,
    shared_store: Arc<SharedStore>,
    clock: Clock,
    routes: RouteTable,
    errors: ErrorReporter,
}

/// The parts of an [`AppContext`], which derefs to this struct. Built with
/// [`AppContext::builder`].
#[derive(Clone)]
#[non_exhaustive]
pub struct Components {
    /// The environment in which the application is running.
    pub environment: Environment,
    /// The database handle (loco-orm): a cloneable pool, also available to
    /// handlers as `State<Db>`.
    #[cfg(loco_db)]
    pub db: loco_orm::Db,
    /// Queue provider
    pub queue_provider: Option<Arc<bgworker::Queue>>,
    /// Configuration settings for the application
    pub config: Config,
    /// An optional email sender component that can be used to send email.
    #[cfg(feature = "mailer")]
    pub mailer: EmailSender,
    // An optional storage instance for the application
    pub storage: Arc<Storage>,
    // Cache instance for the application
    pub cache: Arc<cache::Cache>,
    /// Shared store for arbitrary application data
    pub shared_store: Arc<SharedStore>,
    /// The app's clock: read the time with `ctx.clock.now()`, and move it in
    /// tests with `ctx.clock.travel(..)` (feature `testing`). Requests run
    /// with it as the clock [`crate::clock::now`] reads.
    pub clock: Clock,
    /// Every route of the app and the handler that answers it, filled at
    /// boot (`create_context`) in every process: server, worker, task. Build URLs from it with
    /// [`AppContext::path`] and [`AppContext::url_for`]; in a handler the
    /// free function [`path`](crate::controller::path) does the same without
    /// a `ctx`.
    pub routes: RouteTable,
    /// Rails' `Rails.error`: `ctx.errors.report(&err, context!(..))` sends an
    /// error to the sinks `errors.sinks` names.
    pub errors: ErrorReporter,
}

/// Builder for [`AppContext`].
///
/// Because `AppContext` is `#[non_exhaustive]`,
/// external crates must construct it through this builder (or the framework's
/// boot path) rather than a struct literal — so new fields added in future
/// releases are non-breaking. Required components are constructor arguments;
/// optional components default to no-op providers unless set.
#[must_use]
pub struct AppContextBuilder {
    environment: Environment,
    #[cfg(loco_db)]
    db: loco_orm::Db,
    config: Config,
    queue_provider: Option<Arc<bgworker::Queue>>,
    #[cfg(feature = "mailer")]
    mailer: Option<EmailSender>,
    storage: Option<Arc<Storage>>,
    cache: Option<Arc<cache::Cache>>,
    shared_store: Option<Arc<SharedStore>>,
    clock: Option<Clock>,
    routes: Option<RouteTable>,
    errors: Option<ErrorReporter>,
}

impl AppContext {
    /// Whether `other` is a clone of this context with nothing changed since.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Start building an [`AppContext`] around a database handle.
    #[cfg(loco_db)]
    pub fn builder(
        environment: Environment,
        db: loco_orm::Db,
        config: Config,
    ) -> AppContextBuilder {
        AppContextBuilder {
            environment,
            db,
            config,
            queue_provider: None,
            #[cfg(feature = "mailer")]
            mailer: None,
            storage: None,
            cache: None,
            shared_store: None,
            clock: None,
            routes: None,
            errors: None,
        }
    }

    /// Start building an [`AppContext`]. (no-db)
    #[cfg(not(loco_db))]
    pub fn builder(environment: Environment, config: Config) -> AppContextBuilder {
        AppContextBuilder {
            environment,
            config,
            queue_provider: None,
            #[cfg(feature = "mailer")]
            mailer: None,
            storage: None,
            cache: None,
            shared_store: None,
            clock: None,
            routes: None,
            errors: None,
        }
    }

    /// Turn an existing context back into a builder, carrying **every**
    /// component over.
    ///
    /// This is the escape hatch for [`Hooks::after_context`]. Because
    /// `AppContext` is `#[non_exhaustive]`, functional-update syntax —
    /// `AppContext { storage, ..ctx }`, the idiom that hook was documented
    /// with — does not compile outside this crate. Starting over from
    /// [`AppContext::builder`] does compile, but silently discards whatever
    /// the boot sequence already placed on the context: the mailer, the queue
    /// provider, the cache, the shared store. Round-tripping through the
    /// builder replaces one component and keeps the rest.
    ///
    /// ```rust,ignore (needs an app)
    /// async fn after_context(ctx: AppContext) -> Result<AppContext> {
    ///     Ok(ctx
    ///         .into_builder()
    ///         .storage(Storage::single(storage::drivers::local::new()).into())
    ///         .build())
    /// }
    /// ```
    pub fn into_builder(self) -> AppContextBuilder {
        let parts = Arc::unwrap_or_clone(self.0).components;
        AppContextBuilder {
            environment: parts.environment,
            #[cfg(loco_db)]
            db: parts.db,
            config: parts.config,
            queue_provider: parts.queue_provider,
            #[cfg(feature = "mailer")]
            mailer: Some(parts.mailer),
            storage: Some(parts.storage),
            cache: Some(parts.cache),
            shared_store: Some(parts.shared_store),
            clock: Some(parts.clock),
            routes: Some(parts.routes),
            errors: Some(parts.errors),
        }
    }
}

/// Where [`AppContext::settings`] caches a parsed settings type. Private, so
/// no app entry in the shared store can collide with it.
struct SettingsCell<T>(Arc<T>);

/// The settings [`AppContext::settings`] already parsed as `T`, if any.
pub(crate) fn cached_settings<T>(store: &SharedStore) -> Option<Arc<T>>
where
    T: Send + Sync + 'static,
{
    store
        .get_ref::<SettingsCell<T>>()
        .map(|cell| cell.0.clone())
}

impl AppContext {
    /// The app the running code belongs to, for code that is handed no
    /// `ctx`: a model callback that queues a job or sends mail.
    ///
    /// ```rust,ignore (needs an app)
    /// impl Callbacks for Comment {
    ///     async fn after_commit_in(&self, op: Op, _db: &Db) -> orm::Result<()> {
    ///         if matches!(op, Op::Create) {
    ///             let ctx = AppContext::current().map_err(orm::Error::other)?;
    ///             NotifyJob::perform_later(&ctx, self).await.map_err(orm::Error::other)?;
    ///         }
    ///         Ok(())
    ///     }
    /// }
    /// ```
    ///
    /// Set while a request, job, task, seed, `cargo loco runner` script or
    /// `TestApp::scope` runs, and
    /// kept by [`loco_rs::spawn`](crate::spawn). Where a `ctx` is at hand,
    /// pass that.
    ///
    /// # Errors
    /// Outside all of those, such as in a bare `tokio::spawn`.
    pub fn current() -> crate::Result<Self> {
        crate::controller::scope::context()
            .map(|ctx| (*ctx).clone())
            .ok_or_else(|| {
                crate::Error::string(
                    "no app in scope: `AppContext::current()` works in a request, job, task or \
                     seed, in `app.scope(..)` of a test, and in what they start with \
                     `loco_rs::spawn` (a bare `tokio::spawn` loses it)",
                )
            })
    }

    /// Runs `fut` with this app's clock as the one [`crate::clock::now`] reads
    /// and this app's database as the one loco-orm statements use when none
    /// is named (`loco_orm::Current`), and its route table as the one
    /// [`path`](crate::controller::path) reads. Every task and worker job runs inside
    /// it, as every request does. `make` builds the future inside the scope.
    #[doc(hidden)]
    pub async fn db_scope<F: std::future::Future>(&self, make: impl FnOnce() -> F) -> F::Output {
        // Boxed: each scope below would otherwise hold the whole body again,
        // on the stack of a task, a job or a test.
        let make = || Box::pin(make());
        #[cfg(loco_db)]
        let run = self.db.scope_with(make);
        #[cfg(not(loco_db))]
        let run = make();
        let scope = crate::controller::scope::Scope {
            routes: Some(self.routes.clone()),
            context: Some(Arc::new(self.clone())),
            #[cfg(loco_db)]
            attachments: Some(crate::attachments::Service::of(self).into_arc()),
            ..crate::controller::scope::Scope::here()
        };
        self.clock.scope(Arc::new(scope).run(run)).await
    }

    /// [`Self::db_scope`], unless the caller's scope is already on this app's
    /// database: then `make`'s future runs in that one, so a job or task run
    /// inline from a request (or a test transaction) sees the caller's open rows. It
    /// gets a scope of its own there: a `begin()` guard the caller holds is not the
    /// job's. A scope on any other database is left for this app's own.
    pub(crate) async fn job_scope<F: std::future::Future>(
        &self,
        make: impl FnOnce() -> F,
    ) -> F::Output {
        #[cfg(loco_db)]
        if crate::db::own::runs_on(&self.db)
            && let Some(current) = crate::orm::Current::__peek()
        {
            let run = current.__scope_with(make);
            return crate::controller::scope::with_context(Arc::new(self.clone()), run).await;
        }
        self.db_scope(make).await
    }

    /// A credential by dotted name (`ctx.credential("smtp.password")`) from
    /// the environment's encrypted credentials, or `None`. See
    /// [`crate::credentials`].
    #[must_use]
    pub fn credential(&self, name: &str) -> Option<String> {
        self.config.credential(name)
    }
}

impl AppContext {
    /// The config's `settings:` block as `T`, parsed once per process and
    /// shared after that.
    ///
    /// Call it in [`Hooks::after_context`] so a malformed block fails boot
    /// rather than the first request that reads it, and read it in handlers
    /// with the [`Settings`](crate::controller::extractor::app::Settings)
    /// extractor.
    ///
    /// ```rust,ignore (needs an app)
    /// async fn after_context(ctx: AppContext) -> Result<AppContext> {
    ///     ctx.settings::<AppSettings>()?;
    ///     Ok(ctx)
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// When the `settings:` block does not deserialize into `T`; the message
    /// names the type and the field.
    pub fn settings<T>(&self) -> Result<Arc<T>>
    where
        T: serde::de::DeserializeOwned + Send + Sync + 'static,
    {
        if let Some(cached) = cached_settings::<T>(&self.shared_store) {
            return Ok(cached);
        }
        // Without the backtrace of `Config::settings`, so the message stays one line.
        let parsed: T = self.config.read_settings().map_err(|err| {
            crate::Error::Message(format!(
                "config `settings:` does not match `{}`: {err}",
                std::any::type_name::<T>()
            ))
        })?;
        let parsed = Arc::new(parsed);
        // Two first calls racing both parse; either result is the same.
        self.shared_store.insert(SettingsCell(parsed.clone()));
        Ok(parsed)
    }
}

impl AppContext {
    /// The path of the route `handler` answers, with its `{params}` filled:
    /// `ctx.path(posts::show, post.id)?` is `/posts/42`.
    ///
    /// In a handler, a job or a task, [`path`](crate::controller::path) from
    /// the prelude is the same without a `ctx`; this one works wherever there
    /// is a context, because every process has the table, not just the
    /// server. A context made with [`AppContext::builder`] has an empty table
    /// unless you set one.
    ///
    /// # Errors
    ///
    /// See [`RouteTable::path`].
    pub fn path<H, T>(&self, handler: H, params: impl PathParams) -> Result<String>
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.routes.path(handler, params)
    }

    /// The absolute URL of the route `handler` answers: the app's public URL
    /// ([`Server::full_url`](crate::config::Server::full_url), from
    /// `server.host`), then [`AppContext::path`].
    ///
    /// ```rust,ignore (needs an app)
    /// // server: { host: https://example.com }
    /// let link = ctx.url_for(auth::verify, token)?; // "https://example.com/verify/abc"
    /// ```
    ///
    /// # Errors
    ///
    /// See [`RouteTable::path`].
    pub fn url_for<H, T>(&self, handler: H, params: impl PathParams) -> Result<String>
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        Ok(format!(
            "{}{}",
            self.config.server.full_url(),
            self.routes.path(handler, params)?
        ))
    }
}

impl AppContextBuilder {
    /// Set the background-queue provider (default: none).
    pub fn queue_provider(mut self, queue_provider: Arc<bgworker::Queue>) -> Self {
        self.queue_provider = Some(queue_provider);
        self
    }
    /// Set the email sender (default: none).
    #[cfg(feature = "mailer")]
    pub fn mailer(mut self, mailer: EmailSender) -> Self {
        self.mailer = Some(mailer);
        self
    }
    /// Set the storage (default: single null driver).
    pub fn storage(mut self, storage: Arc<Storage>) -> Self {
        self.storage = Some(storage);
        self
    }
    /// Set the cache (default: null cache).
    pub fn cache(mut self, cache: Arc<cache::Cache>) -> Self {
        self.cache = Some(cache);
        self
    }
    /// Set the shared store (default: empty).
    pub fn shared_store(mut self, shared_store: Arc<SharedStore>) -> Self {
        self.shared_store = Some(shared_store);
        self
    }
    /// Set the clock (default: the system clock).
    ///
    /// The cache drivers built at boot read the clock they were built with;
    /// a cache set on this builder keeps whichever clock it has.
    pub fn clock(mut self, clock: Clock) -> Self {
        self.clock = Some(clock);
        self
    }
    /// Set the route table (default: an empty one, which the boot replaces
    /// with the table of `Hooks::routes`).
    pub fn routes(mut self, routes: RouteTable) -> Self {
        self.routes = Some(routes);
        self
    }
    /// Set the error reporter (default: the `log` sink alone).
    pub fn errors(mut self, errors: ErrorReporter) -> Self {
        self.errors = Some(errors);
        self
    }
    /// Finalize the [`AppContext`], filling any unset optional component with a
    /// no-op default.
    #[must_use]
    pub fn build(self) -> AppContext {
        Components {
            environment: self.environment,
            #[cfg(loco_db)]
            db: self.db,
            queue_provider: self.queue_provider,
            config: self.config,
            #[cfg(feature = "mailer")]
            mailer: self.mailer.unwrap_or_else(EmailSender::unconfigured),
            storage: self
                .storage
                .unwrap_or_else(|| Storage::single(storage::drivers::null::new()).into()),
            cache: self
                .cache
                .unwrap_or_else(|| cache::Cache::new(cache::drivers::null::new()).into()),
            shared_store: self
                .shared_store
                .unwrap_or_else(|| Arc::new(SharedStore::default())),
            clock: self.clock.unwrap_or_default(),
            routes: self.routes.unwrap_or_default(),
            errors: self.errors.unwrap_or_default(),
        }
        .into()
    }
}

/// A trait that defines hooks for customizing and extending the behavior of a
/// web server application.
///
/// Users of the web server application should implement this trait to customize
/// the application's routing, worker connections, task registration, and
/// database actions according to their specific requirements and use cases.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Hooks`",
    label = "the app type passed here must implement `Hooks`",
    note = "`Hooks` is implemented once for your app struct in `src/app.rs` (`loco new` writes it); pass that type, e.g. `create_app::<App>`"
)]
pub trait Hooks: Send + 'static {
    /// Defines the composite app version
    #[must_use]
    fn app_version() -> String {
        "dev".to_string()
    }
    /// Defines the crate name
    ///
    /// Example
    /// ```rust
    /// fn app_name() -> &'static str {
    ///     env!("CARGO_CRATE_NAME")
    /// }
    /// ```
    fn app_name() -> &'static str;

    /// Initializes and boots the application based on the specified mode and
    /// environment.
    ///
    /// The default is [`create_app`](crate::boot::create_app), which builds the
    /// context, converges the database (migrate, truncate, seed as configured)
    /// and the queue, then runs the app. Override it only to boot differently.
    ///
    /// # Errors
    /// Could not boot the application
    fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> impl Future<Output = Result<BootResult>> + Send
    where
        Self: Sized,
    {
        async move {
            crate::boot::create_app_of(object::hooks_of::<Self>(), mode, environment, config).await
        }
    }

    /// Start serving the Axum web application on the specified address and
    /// port.
    ///
    /// On a shutdown signal this runs [`Hooks::on_shutdown`], then ends the
    /// open streams of the shared store's
    /// [`Broadcaster`](crate::controller::turbo::Broadcaster), if any, so
    /// connected browsers do not keep the server from stopping. An override
    /// should do the same.
    ///
    /// # Returns
    /// A Result indicating success () or an error if the server fails to start.
    fn serve(
        app: AxumRouter,
        ctx: &AppContext,
        serve_params: &ServeParams,
    ) -> impl Future<Output = Result<()>> + Send {
        serve_app(object::hooks_of::<Self>(), app, ctx, serve_params)
    }

    /// Override and return `Ok(true)` to provide an alternative logging and
    /// tracing stack of your own.
    /// When returning `Ok(true)`, Loco will *not* initialize its own logger,
    /// so you should set up a complete tracing and logging stack.
    ///
    /// # Errors
    /// If fails returns an error
    fn init_logger(_ctx: &AppContext) -> Result<bool> {
        Ok(false)
    }

    /// More tracing layers next to Loco's own, such as an OpenTelemetry
    /// exporter reading the `process_action.controller`, `sql.orm`,
    /// `perform.job` and `deliver.mailer` spans. The `logger:` level and
    /// filter apply to them too, but `logger.filter_parameters` does not: they
    /// get log lines as your code wrote them, unless they write through
    /// [`Filtered`](crate::logger::filter::Filtered).
    ///
    /// # Errors
    /// When a layer cannot be built.
    fn log_layers(_ctx: &AppContext) -> Result<Vec<crate::logger::BoxedLayer>> {
        Ok(Vec::new())
    }

    /// Loads the configuration settings for the application based on the given environment.
    ///
    /// This function is responsible for retrieving the configuration for the application
    /// based on the current environment.
    fn load_config(env: &Environment) -> impl Future<Output = Result<Config>> + Send {
        async move { env.load() }
    }

    /// Returns the initial Axum router for the application, allowing the user
    /// to control the construction of the Axum router. This is where a fallback
    /// handler can be installed before middleware or other routes are added.
    ///
    /// # Errors
    /// Return an [`Result`] when the router could not be created
    fn before_routes(
        _ctx: &AppContext,
    ) -> impl Future<Output = Result<AxumRouter<AppContext>>> + Send {
        async { Ok(AxumRouter::new()) }
    }

    /// Invoke this function after the Loco routers have been constructed. This
    /// function enables you to configure custom Axum logics, such as layers,
    /// that are compatible with Axum.
    ///
    /// # Errors
    /// Axum router error
    fn after_routes(
        router: AxumRouter,
        _ctx: &AppContext,
    ) -> impl Future<Output = Result<AxumRouter>> + Send {
        async move { Ok(router) }
    }

    /// Provide a list of initializers
    /// An initializer can be used to seamlessly add functionality to your app
    /// or to initialize some aspects of it.
    fn initializers(
        _ctx: &AppContext,
    ) -> impl Future<Output = Result<Vec<Box<dyn Initializer>>>> + Send {
        async { Ok(vec![]) }
    }

    /// Calling the function before run the app
    /// You can now code some custom loading of resources or other things before
    /// the app runs
    fn before_run(_app_context: &AppContext) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }

    /// The user model behind
    /// [`RequireAuthentication`](crate::auth::RequireAuthentication):
    /// `Authentication::by::<User>()`. The default takes the id in the
    /// session as it is.
    #[cfg(feature = "auth")]
    #[must_use]
    fn authentication() -> crate::auth::Authentication {
        crate::auth::Authentication::default()
    }

    /// Draws the app's routes.
    ///
    /// ```rust,ignore (needs an app)
    /// fn routes(routes: &mut RouteSet) {
    ///     routes.root(home::index);
    ///     routes.resources(resources!(posts));
    /// }
    /// ```
    ///
    /// Loco adds its own `/_ping`, `/_health`, `/_readiness`, `/up` and the
    /// development jobs dashboard under `/_loco/jobs`, except at a
    /// path drawn here.
    fn routes(routes: &mut RouteSet);

    // Provides the options to change Loco [`AppContext`] after initialization.
    fn after_context(ctx: AppContext) -> impl Future<Output = Result<AppContext>> + Send {
        async move { Ok(ctx) }
    }

    /// Lists the app's [`Task`](crate::task::Task)s (`tasks.register(PublishPost)`),
    /// so `cargo loco task <name>` can run them. Defaults to none.
    fn tasks(_tasks: &mut Tasks) {}

    /// Lists the app's [`Job`](crate::jobs::Job) types (`jobs.register::<NotifyCommentersJob>()`),
    /// so a worker can run what `perform_later` queued. Defaults to none.
    ///
    /// `perform_later` refuses a job that is not listed, with an error that
    /// names the line to add.
    fn jobs(_jobs: &mut crate::jobs::Jobs) {}

    /// Lists the app's models (`models.register::<Post>()`): what `cargo loco
    /// console` and `cargo loco eval` can name, and what `cargo loco describe`
    /// prints. At boot, the app also checks that the keys decrypt the
    /// `#[encrypts]` columns of these models. Defaults to none.
    fn models(_models: &mut crate::describe::Models) {}

    /// Changes the order of the middleware and adds the app's own layers, by
    /// type, as Rails' `config.middleware.insert_after` / `delete`. The stack
    /// arrives holding the built-in middleware, outermost first; the default
    /// leaves it as is.
    ///
    /// ```rust,ignore (needs an app)
    /// fn middleware(stack: &mut MiddlewareStack) {
    ///     stack.insert_after::<RequestId>(Tenant::layer());
    ///     stack.remove::<PoweredBy>();
    /// }
    /// ```
    ///
    /// An anchor that is not in the stack fails boot with every such name in
    /// one error.
    fn middleware(_stack: &mut crate::controller::middleware::MiddlewareStack) {}

    /// The app's migrations, in order: `crate::migrations::all()` (built with
    /// `loco_orm::migrations!`). None by default, for an app whose only database
    /// is the one of its queue. `cargo loco doctor --wiring` reports a migration
    /// file that is not in the list.
    #[cfg(loco_db)]
    fn migrations() -> loco_orm::migrate::Migrations {
        loco_orm::migrate::Migrations::new()
    }

    /// The schema `cargo loco db schema load` builds the database from (Rails'
    /// `db/schema.rb`): the `schema` function of the file `cargo loco db schema dump`
    /// writes, compiled into the app. The first dump adds this to `src/app.rs`:
    ///
    /// ```rust,ignore (needs an app)
    /// mod schema {
    ///     #[allow(unused_imports)]
    ///     use loco_rs::orm as loco_orm;
    ///
    ///     include!("../db/schema.rs");
    /// }
    ///
    /// fn schema() -> Option<fn(&mut Schema)> {
    ///     Some(schema::schema)
    /// }
    /// ```
    ///
    /// `None` (the default): `db schema load` refuses, and `db prepare` migrates a new
    /// database instead.
    #[cfg(loco_db)]
    fn schema() -> Option<fn(&mut loco_orm::migrate::Schema)> {
        None
    }

    /// Empties the database: at boot when `database.dangerously_truncate` is
    /// set, and for `cargo loco db truncate`. A boot with
    /// `database.dangerously_recreate`, as in the test config `loco new`
    /// writes, makes the tables anew and does not call it.
    ///
    /// The default empties every table except `schema_migrations` and
    /// `ar_internal_metadata` (Rails' `truncate_all`). Override it to keep some tables, or to empty them in a
    /// particular way.
    #[cfg(loco_db)]
    fn truncate(ctx: &AppContext) -> impl Future<Output = Result<()>> + Send {
        truncate_all(ctx)
    }

    /// Seeds the database with initial data from the files under `path`
    /// (`cargo loco db seed`).
    ///
    /// The default seeds nothing. Override it to load `db/seeds` model by model,
    /// with [`crate::db::seed`]:
    ///
    /// ```rust,ignore (needs an app)
    /// async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
    ///     db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?;
    ///     Ok(())
    /// }
    /// ```
    #[cfg(loco_db)]
    fn seed(_ctx: &AppContext, path: &Path) -> impl Future<Output = Result<()>> + Send {
        async move {
            tracing::info!(
                path = %path.display(),
                "Hooks::seed is not overridden; nothing to seed"
            );
            Ok(())
        }
    }

    /// Dumps database tables to YAML files under `base`, the counterpart to
    /// [`Hooks::seed`] used by `cargo loco db seed --dump`.
    ///
    /// There is no default: override it to write the models you want dumped, with
    /// [`crate::db::dump`]:
    ///
    /// ```rust,ignore (needs an app)
    /// async fn dump(ctx: &AppContext, base: &Path) -> Result<()> {
    ///     db::dump::<User>(&ctx.db, &base.join("users.yaml")).await?;
    ///     Ok(())
    /// }
    /// ```
    #[cfg(loco_db)]
    fn dump(_ctx: &AppContext, _base: &Path) -> impl Future<Output = Result<()>> + Send {
        async {
            Err(crate::Error::coded(
                "no_dump",
                "`db seed --dump` is not implemented for this app",
                "override Hooks::dump in src/app.rs, with a line for each model: \
                 `db::dump::<User>(&ctx.db, &base.join(\"users.yaml\")).await?`",
            ))
        }
    }

    /// Called when the application is shutting down.
    /// This function allows users to perform any necessary cleanup or final
    /// actions before the application stops completely.
    fn on_shutdown(_ctx: &AppContext) -> impl Future<Output = ()> + Send {
        async {}
    }
}

/// An initializer.
/// Initializers should be kept in `src/initializers/`
///
/// Initializers can provide health checks by implementing the `check` method.
/// These checks will be run during the `cargo loco doctor` command to validate
/// the initializer's configuration and test its connections.
#[async_trait]
// <snip id="initializers-trait">
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Initializer`",
    label = "this type must implement `Initializer`",
    note = "implement `Initializer` (`name` and the hooks you need) on a struct, then return it from `Hooks::initializers` in `src/app.rs`"
)]
pub trait Initializer: Sync + Send {
    /// The initializer name or identifier
    fn name(&self) -> String;

    /// Occurs after the app's `before_run`.
    /// Use this to for one-time initializations, load caches, perform web
    /// hooks, etc.
    async fn before_run(&self, _app_context: &AppContext) -> Result<()> {
        Ok(())
    }

    /// Occurs after the app's `after_routes`.
    /// Use this to compose additional functionality and wire it into an Axum
    /// Router
    async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
        Ok(router)
    }

    /// Perform health checks for this initializer.
    /// This method is called during the doctor command to validate the initializer's configuration.
    /// Return `None` if no check is needed, or `Some(Check)` if a check should be performed.
    async fn check(&self, _app_context: &AppContext) -> Result<Option<crate::doctor::Check>> {
        Ok(None)
    }
}
// </snip>

/// The default [`Hooks::serve`].
fn serve_app<'a>(
    hooks: object::AnyApp,
    app: AxumRouter,
    ctx: &AppContext,
    serve_params: &'a ServeParams,
) -> BoxFuture<'a, Result<()>> {
    let ctx = ctx.clone();
    Box::pin(async move {
        serve_router(
            app,
            &ctx.clone(),
            serve_params,
            Box::pin(async move {
                ctx.db_scope(|| hooks.on_shutdown(&ctx)).await;
                crate::controller::turbo::Broadcaster::shutdown_in(&ctx.shared_store);
            }),
        )
        .await
    })
}

/// The default [`Hooks::truncate`].
#[cfg(loco_db)]
fn truncate_all(ctx: &AppContext) -> BoxFuture<'_, Result<()>> {
    Box::pin(async move {
        loco_orm::migrate::DatabaseTasks::truncate_all(&ctx.db).await?;
        Ok(())
    })
}

/// What the error of an address that cannot be served starts with.
pub(crate) const CANNOT_LISTEN: &str = "cannot listen on";

/// Serves `app` until a shutdown signal arrives, then runs `on_shutdown` while
/// the requests in progress finish.
///
/// From the signal on, new connections are refused and connections without a
/// request are closed. Requests in progress have the config's
/// [`shutdown_timeout`](crate::config::Config::shutdown_timeout) to finish;
/// what is left then is closed and logged. A second signal closes it at once.
/// The limits on slow clients are
/// [`server.timeouts`](crate::config::Timeouts).
///
/// The default [`Hooks::serve`] calls this. It takes the hook as a boxed
/// future so the server stack compiles once in Loco instead of once per app.
///
/// # Errors
/// Fails if the listener cannot bind.
pub async fn serve_router(
    app: AxumRouter,
    ctx: &AppContext,
    serve_params: &ServeParams,
    on_shutdown: Pin<Box<dyn Future<Output = ()> + Send>>,
) -> Result<()> {
    let address = format!("{}:{}", serve_params.binding, serve_params.port);
    let listener = server::listen(&address).await.map_err(|err| {
        std::io::Error::new(err.kind(), format!("{CANNOT_LISTEN} {address}: {err}"))
    })?;

    let limits = server::Limits {
        timeouts: ctx.config.server.timeouts.clone(),
        max_connections: ctx.config.server.max_connections.filter(|max| *max > 0),
        shutdown: Duration::from_millis(ctx.config.shutdown_timeout),
    };
    server::serve(
        listener,
        app,
        limits,
        shutdown_signal(),
        on_shutdown,
        shutdown_signal(),
    )
    .await;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_cfg::app::get_app_context;

    struct TestService {
        name: String,
        value: i32,
    }

    #[derive(Clone)]
    struct CloneableTestService {
        name: String,
        value: i32,
    }

    #[test]
    fn test_extensions_insert_and_get() {
        // Setup
        let shared_store = SharedStore::default();

        shared_store.insert(42i32);
        assert_eq!(shared_store.get::<i32>().expect("Value should exist"), 42);

        let service = TestService {
            name: "test".to_string(),
            value: 100,
        };

        shared_store.insert(service);

        let service_ref_opt = shared_store.get_ref::<TestService>();
        assert!(service_ref_opt.is_some(), "Service ref should exist");
        if let Some(service_ref) = service_ref_opt {
            assert_eq!(service_ref.name, "test");
            assert_eq!(service_ref.value, 100);
            let name_clone = service_ref.name.clone();
            assert_eq!(name_clone, "test");
        } else {
            panic!("Should have gotten Some(service_ref)");
        }
    }

    #[test]
    fn test_extensions_get_without_clone() {
        let shared_store = SharedStore::default();

        let service = TestService {
            name: "test_direct".to_string(),
            value: 100,
        };
        shared_store.insert(service);

        let service_ref_opt = shared_store.get_ref::<TestService>();
        assert!(service_ref_opt.is_some(), "Service ref should exist");
        if let Some(service_ref) = service_ref_opt {
            assert_eq!(service_ref.name, "test_direct");
            assert_eq!(service_ref.value, 100);
        } else {
            panic!("Should have gotten Some(service_ref)");
        }

        let name_len_opt = shared_store.get_ref::<TestService>().map(|r| r.name.len());
        assert!(
            name_len_opt.is_some(),
            "Service ref should exist for len check"
        );
        assert_eq!(name_len_opt.unwrap(), 11);

        let value_opt = shared_store.get_ref::<TestService>().map(|r| r.value);
        assert!(
            value_opt.is_some(),
            "Service ref should exist for value check"
        );
        assert_eq!(value_opt.unwrap(), 100);
    }

    #[test]
    fn test_extensions_remove() {
        let shared_store = SharedStore::default();

        shared_store.insert(42i32);
        assert!(shared_store.contains::<i32>());
        assert_eq!(shared_store.remove::<i32>(), Some(42));
        assert!(!shared_store.contains::<i32>());
        assert_eq!(shared_store.remove::<i32>(), None);

        let service = TestService {
            name: "rem".to_string(),
            value: 50,
        };
        shared_store.insert(service);
        assert!(shared_store.contains::<TestService>());
        let removed_opt = shared_store.remove::<TestService>();
        assert!(removed_opt.is_some());
        if let Some(removed) = removed_opt {
            assert_eq!(removed.name, "rem");
            assert_eq!(removed.value, 50);
        } else {
            panic!("Removed option should be Some");
        }
        assert!(!shared_store.contains::<TestService>());
        assert!(shared_store.remove::<TestService>().is_none());
    }

    #[test]
    fn test_extensions_contains() {
        let shared_store = SharedStore::default();

        shared_store.insert(42i32);
        shared_store.insert(TestService {
            name: "contains".to_string(),
            value: 1,
        });

        assert!(shared_store.contains::<i32>());
        assert!(shared_store.contains::<TestService>());
        assert!(!shared_store.contains::<String>());
        assert!(!shared_store.contains::<CloneableTestService>());
    }

    #[test]
    fn test_extensions_get_cloned() {
        let shared_store = SharedStore::default();

        shared_store.insert(42i32);
        assert_eq!(shared_store.get::<i32>(), Some(42));
        assert!(shared_store.contains::<i32>());

        let service = CloneableTestService {
            name: "cloned_test".to_string(),
            value: 200,
        };
        shared_store.insert(service.clone());

        let service_clone_opt = shared_store.get::<CloneableTestService>();
        assert!(service_clone_opt.is_some(), "Cloned service should exist");
        if let Some(ref service_clone) = service_clone_opt {
            assert_eq!(service_clone.name, "cloned_test");
            assert_eq!(service_clone.value, 200);
        } else {
            panic!("Should have gotten Some(service_clone)");
        }

        assert!(shared_store.contains::<CloneableTestService>());
        let original_ref_opt = shared_store.get_ref::<CloneableTestService>();
        assert!(original_ref_opt.is_some(), "Original ref should exist");
        if let Some(original_ref) = original_ref_opt {
            assert_eq!(original_ref.name, "cloned_test");
            assert_eq!(original_ref.value, 200);
        } else {
            panic!("Should have gotten Some(original_ref)");
        }

        assert_eq!(shared_store.get::<String>(), None);
        assert!(shared_store.get::<CloneableTestService>().is_some());
        // The following line correctly fails to compile because TestService doesn't impl Clone,
        // which is required by the `get` method.
        // let non_existent_clone = shared_store.get::<TestService>();
    }

    #[tokio::test]
    async fn test_app_context_extensions() {
        let ctx = get_app_context().await;

        let service_cloneable = CloneableTestService {
            name: "app_context_test_cloneable".to_string(),
            value: 42,
        };
        ctx.shared_store.insert(service_cloneable.clone());

        let ref_opt = ctx.shared_store.get_ref::<CloneableTestService>();
        assert!(ref_opt.is_some(), "Cloneable service ref should exist");
        if let Some(service_ref) = ref_opt {
            assert_eq!(service_ref.name, "app_context_test_cloneable");
            assert_eq!(service_ref.value, 42);
        } else {
            panic!("Should have gotten Some(service_ref)");
        }

        let clone_opt = ctx.shared_store.get::<CloneableTestService>();
        assert!(clone_opt.is_some(), "Should get cloned service");
        if let Some(service_clone) = clone_opt {
            assert_eq!(service_clone.name, "app_context_test_cloneable");
            assert_eq!(service_clone.value, 42);
        } else {
            panic!("Should have gotten Some(service_clone)");
        }

        assert!(ctx.shared_store.contains::<CloneableTestService>());
        assert!(!ctx.shared_store.contains::<String>());

        let removed_cloneable_opt = ctx.shared_store.remove::<CloneableTestService>();
        assert!(removed_cloneable_opt.is_some());
        if let Some(removed) = removed_cloneable_opt {
            assert_eq!(removed.name, "app_context_test_cloneable");
            assert_eq!(removed.value, 42);
        } else {
            panic!("Removed cloneable option should be Some");
        }
        assert!(!ctx.shared_store.contains::<CloneableTestService>());

        let service_non_cloneable = TestService {
            name: "app_context_test_non_cloneable".to_string(),
            value: 99,
        };
        ctx.shared_store.insert(service_non_cloneable);

        let non_clone_ref_opt = ctx.shared_store.get_ref::<TestService>();
        assert!(
            non_clone_ref_opt.is_some(),
            "Non-cloneable service ref should exist"
        );
        if let Some(service_ref) = non_clone_ref_opt {
            assert_eq!(service_ref.name, "app_context_test_non_cloneable");
            assert_eq!(service_ref.value, 99);
        } else {
            panic!("Should have gotten Some(service_ref)");
        }

        assert!(ctx.shared_store.contains::<TestService>());

        let removed_non_cloneable_opt = ctx.shared_store.remove::<TestService>();
        assert!(removed_non_cloneable_opt.is_some());
        if let Some(removed) = removed_non_cloneable_opt {
            assert_eq!(removed.name, "app_context_test_non_cloneable");
            assert_eq!(removed.value, 99);
        } else {
            panic!("Removed non-cloneable option should be Some");
        }
        assert!(!ctx.shared_store.contains::<TestService>());
    }

    /// Every request clones the context several times, so a clone must share
    /// the config, not copy it; setting a field must not reach other clones.
    #[tokio::test]
    async fn clones_share_the_parts_until_one_is_changed() {
        let ctx = get_app_context().await;
        let mut changed = ctx.clone();
        assert!(std::ptr::eq(
            &raw const ctx.config,
            &raw const changed.config
        ));

        let port = ctx.config.server.port;
        changed.config.server.port = port + 1;
        changed.environment = Environment::Production;
        assert_eq!(ctx.config.server.port, port);
        assert_eq!(ctx.environment, Environment::Test);
        assert_eq!(changed.config.server.port, port + 1);
        assert_eq!(changed.environment, Environment::Production);
        assert!(Arc::ptr_eq(&ctx.shared_store, &changed.shared_store));
    }

    /// `after_context` is documented as the way to swap a component — storage,
    /// most often — on the booted context. Since `AppContext` was sealed
    /// `#[non_exhaustive]`, `AppContext { storage, ..ctx }` no longer compiles
    /// in a user's app, and rebuilding from `AppContext::builder` silently
    /// drops everything boot already attached. This asserts the round trip
    /// keeps every component, so replacing one is not a way to lose the rest.
    #[tokio::test]
    async fn into_builder_carries_every_component_over() {
        #[cfg_attr(not(feature = "mailer"), allow(unused_mut))]
        let mut ctx = get_app_context().await;
        #[cfg(feature = "mailer")]
        {
            ctx.mailer = crate::mailer::EmailSender::stub();
        }
        ctx.shared_store.insert(TestService {
            name: "attached-at-boot".to_string(),
            value: 7,
        });

        let before = ctx.clone();
        let after = ctx
            .into_builder()
            .storage(Storage::single(storage::drivers::null::new()).into())
            .build();

        // The one component we asked to replace:
        assert!(
            !Arc::ptr_eq(&before.storage, &after.storage),
            "storage should be the one we set"
        );

        // Everything else survives, by identity — not merely by being non-None.
        assert!(
            Arc::ptr_eq(&before.cache, &after.cache),
            "cache was dropped"
        );
        assert!(
            Arc::ptr_eq(&before.shared_store, &after.shared_store),
            "shared store was dropped"
        );
        #[cfg(feature = "mailer")]
        assert!(after.mailer.is_configured(), "mailer was dropped");
        assert_eq!(after.environment, before.environment);
        assert!(
            after
                .shared_store
                .get_ref::<TestService>()
                .is_some_and(|service| service.value == 7),
            "shared store contents were dropped"
        );
    }
}

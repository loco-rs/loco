//! The app a test runs against: [`boot_test`].
//!
//! As in Rails, each test runs inside a database transaction that is rolled
//! back when the test ends (`use_transactional_tests`). The test database is
//! prepared (migrated) once per test binary; each test then boots the app with
//! `ctx.db` pinned to one connection inside a `BEGIN` that is never committed.
//! The test, the handlers its requests reach and the jobs they run inline all
//! share that connection, so they see each other's writes and nothing is left
//! behind for the next test.

#[cfg(loco_db)]
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};
use std::{
    future::{Future, IntoFuture},
    marker::PhantomData,
    net::SocketAddr,
    path::PathBuf,
    pin::Pin,
};

use axum::Router;
use axum_test::TestServer;
#[cfg(loco_db)]
use tokio::sync::OnceCell;

#[cfg(loco_db)]
use loco_orm::fixtures::FixtureFolder;

#[cfg(loco_db)]
use super::db::TestSupport;
use super::request::RequestConfig;
use crate::{
    app::{AppContext, Hooks},
    bgworker, boot,
    config::Config,
    environment::Environment,
    Error, Result,
};

/// A booted app for one test: its context and an in-process HTTP client.
///
/// Dropping it rolls back everything the test wrote (unless it was booted
/// [`isolated`](BootTest::isolated)).
pub struct TestApp {
    /// The app's context. `ctx.db` runs every statement in this test's
    /// transaction.
    pub ctx: AppContext,
    /// Requests to the app's routes, served in process.
    pub request: TestServer,
    /// The same context as [`TestApp::ctx`].
    pub app_context: AppContext,
    /// The app's router, as the test server serves it.
    pub router: Option<Router>,
    #[cfg(loco_db)]
    fixtures: Arc<FixtureFolder>,
    #[cfg(loco_db)]
    _db: Option<TestDb>,
}

impl TestApp {
    /// Run `fut` with this test's database as the one statements use when
    /// none is named: `app.scope(async { Post::published().count().await })`.
    #[cfg(loco_db)]
    pub async fn scope<F: Future>(&self, fut: F) -> F::Output {
        self.ctx.db.scope(fut).await
    }

    /// The `M` fixture labelled `label`, as this test sees it (Rails'
    /// `users(:ann)`): `app.fixture::<User>("ann").await?`.
    ///
    /// Fixtures are the `*.yml` files under `tests/fixtures`, one per table,
    /// loaded once per test binary.
    ///
    /// # Errors
    /// No such label in `M`'s fixture file, or the row is gone.
    #[cfg(loco_db)]
    pub async fn fixture<M>(&self, label: &str) -> Result<M>
    where
        M: loco_orm::model::Keyed<Key = loco_orm::Id<M>>,
    {
        Ok(self.fixtures.get::<M>(label).on(&self.ctx.db).await?)
    }
}

impl TestApp {
    /// `callback` with the test server and the context, inside the test's
    /// database scope.
    #[allow(clippy::future_not_send)]
    pub(crate) async fn serve<F, Fut>(self, callback: F)
    where
        F: FnOnce(TestServer, AppContext) -> Fut,
        Fut: Future<Output = ()>,
    {
        let Self {
            ctx,
            request,
            #[cfg(loco_db)]
            _db,
            ..
        } = self;
        ctx.db_scope(|| callback(request, ctx.clone())).await;
    }
}

/// Boots the app `H` for a test. Await it for a [`TestApp`] whose database
/// changes are rolled back when the test ends:
///
/// ```rust,ignore
/// use myapp::app::App;
/// use loco_rs::testing::prelude::*;
///
/// #[tokio::test]
/// async fn lists_posts() -> Result<()> {
///     let app = boot_test::<App>().await?;
///     let res = app.request.get("/api/posts").await;
///     res.assert_status_ok();
///     Ok(())
/// }
/// ```
///
/// A test that needs real commits (one that checks what another connection
/// sees, or `after_commit` work) boots with
/// [`isolated`](BootTest::isolated) instead.
pub fn boot_test<H: Hooks>() -> BootTest<H> {
    BootTest {
        isolated: false,
        config: None,
        request: None,
        fixtures: PathBuf::from(FIXTURES),
        app: PhantomData,
    }
}

/// [`boot_test`]'s options; `.await` it to boot.
#[must_use = "a test app boots only when awaited"]
pub struct BootTest<H> {
    isolated: bool,
    config: Option<Config>,
    request: Option<RequestConfig>,
    fixtures: PathBuf,
    app: PhantomData<fn() -> H>,
}

impl<H: Hooks> BootTest<H> {
    /// Run without the wrapping transaction (Rails
    /// `self.use_transactional_tests = false`): the test's writes are
    /// committed, to a database of its own that is dropped when the test ends.
    pub fn isolated(mut self) -> Self {
        self.isolated = true;
        self
    }

    /// Boot with this configuration instead of `config/test.yaml`.
    pub fn config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
    }

    /// Read the fixtures from `dir` instead of `tests/fixtures` (Rails
    /// `fixture_paths`).
    pub fn fixture_path(mut self, dir: impl Into<PathBuf>) -> Self {
        self.fixtures = dir.into();
        self
    }

    /// Settings of the test server behind [`TestApp::request`].
    pub fn request_config(mut self, config: RequestConfig) -> Self {
        self.request = Some(config);
        self
    }

    async fn boot(self) -> Result<TestApp> {
        let environment = Environment::Test;
        #[cfg_attr(not(loco_db), allow(unused_mut))]
        let mut config = match self.config {
            Some(config) => config,
            None => H::load_config(&environment).await?,
        };
        #[cfg(loco_db)]
        let db = test_database::<H>(&mut config, self.isolated, &self.fixtures).await?;
        #[cfg(not(loco_db))]
        let db = Database {
            pinned: false,
            fresh: true,
        };
        let ctx = Box::pin(boot::create_context_on::<H>(
            &environment,
            config,
            db.pinned,
        ))
        .await?;
        if db.fresh {
            Box::pin(converge::<H>(&ctx)).await?;
            #[cfg(loco_db)]
            load_fixtures(&ctx.db, &self.fixtures).await?;
        }
        let booted = Box::pin(boot::run_app::<H>(&boot::StartMode::ServerOnly, ctx)).await?;
        let router = booted.router.clone().unwrap_or_default();
        let request = TestServer::new_with_config(
            router.into_make_service_with_connect_info::<SocketAddr>(),
            self.request.unwrap_or_default(),
        )
        .map_err(|err| Error::string(&format!("could not start the test server: {err}")))?;
        Ok(TestApp {
            ctx: booted.app_context.clone(),
            request,
            app_context: booted.app_context,
            router: booted.router,
            #[cfg(loco_db)]
            fixtures: Arc::new(FixtureFolder::read(&self.fixtures)?),
            #[cfg(loco_db)]
            _db: db.made,
        })
    }
}

impl<H: Hooks> IntoFuture for BootTest<H> {
    type Output = Result<TestApp>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<TestApp>>>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.boot())
    }
}

/// The database one test runs on.
struct Database {
    /// Made for this test alone, and removed when it ends.
    #[cfg(loco_db)]
    made: Option<TestDb>,
    /// Run in a transaction that is never committed.
    pinned: bool,
    /// Empty: the app's migrations still have to run on it.
    fresh: bool,
}

/// A database made for one test, removed when the test ends.
#[cfg(loco_db)]
struct TestDb {
    support: Box<dyn TestSupport>,
}

#[cfg(loco_db)]
impl Drop for TestDb {
    fn drop(&mut self) {
        self.support.cleanup_db();
    }
}

/// Points `config` at the database this test runs on, and says whether to pin
/// it. The configured test database is prepared once per test binary. A
/// transactional test runs on it, pinned; on SQLite, where one open write
/// transaction locks the whole file, each test runs on a copy of it instead.
/// An isolated test gets a database of its own.
#[cfg(loco_db)]
async fn test_database<H: Hooks>(
    config: &mut Config,
    isolated: bool,
    fixtures: &Path,
) -> Result<Database> {
    let uri = config.database.uri.clone();
    if let Some(sqlite) = SqliteFile::parse(&uri) {
        if sqlite.in_memory() {
            // Every boot opens a new, empty database: nothing to roll back.
            return Ok(Database {
                made: None,
                pinned: false,
                fresh: true,
            });
        }
        prepare::<H>(config, fixtures).await?;
        let support = super::db::SqliteTest::new(&uri)?;
        let copy = SqliteFile::parse(support.get_connection_str())
            .ok_or_else(|| Error::string("the SQLite test database has no file"))?;
        std::fs::copy(&sqlite.path, &copy.path)?;
        config.database.uri = support.get_connection_str().to_string();
        return Ok(Database {
            made: Some(TestDb {
                support: Box::new(support),
            }),
            pinned: !isolated,
            fresh: false,
        });
    }
    if !isolated {
        prepare::<H>(config, fixtures).await?;
        return Ok(Database {
            made: None,
            pinned: true,
            fresh: false,
        });
    }
    let support = super::db::init_test_db_creation(&uri)?;
    support.init_db().await;
    config.database.uri = support.get_connection_str().to_string();
    Ok(Database {
        made: Some(TestDb { support }),
        pinned: false,
        fresh: true,
    })
}

/// The configured test databases this binary prepared, by URI and fixture
/// folder.
#[cfg(loco_db)]
static PREPARED: Mutex<Option<Prepared>> = Mutex::new(None);

#[cfg(loco_db)]
type Prepared = HashMap<(String, PathBuf), Arc<OnceCell<()>>>;

/// Brings the configured test database up to date once per test binary
/// (Rails `db:test:prepare`): creates it when missing and applies what the
/// config asks for at boot (`auto_migrate`, `dangerously_truncate`, ...),
/// then loads the fixtures.
#[cfg(loco_db)]
async fn prepare<H: Hooks>(config: &Config, fixtures: &Path) -> Result<()> {
    let once = {
        let mut prepared = PREPARED.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(
            prepared
                .get_or_insert_with(HashMap::new)
                .entry((config.database.uri.clone(), fixtures.to_path_buf()))
                .or_default(),
        )
    };
    once.get_or_try_init(|| async {
        let uri = &config.database.uri;
        if SqliteFile::parse(uri).is_none() && !loco_orm::Db::database_exists(uri).await? {
            loco_orm::Db::create_database(uri, None).await?;
        }
        let ctx = Box::pin(boot::create_context::<H>(
            &Environment::Test,
            config.clone(),
        ))
        .await?;
        Box::pin(converge::<H>(&ctx)).await?;
        load_fixtures(&ctx.db, fixtures).await?;
        // Closed before any test copies the file or opens its own pool.
        ctx.db.close().await;
        Ok::<(), Error>(())
    })
    .await?;
    Ok(())
}

/// Where a test binary's fixtures are, relative to the crate (Rails'
/// `test/fixtures`).
const FIXTURES: &str = "tests/fixtures";

/// Writes every fixture under `dir` in one transaction (Rails'
/// `fixtures :all`), replacing what their tables held.
#[cfg(loco_db)]
async fn load_fixtures(db: &loco_orm::Db, dir: &Path) -> Result<()> {
    let fixtures = FixtureFolder::read(dir)?;
    if fixtures.table_names().is_empty() {
        return Ok(());
    }
    db.transaction(async |tx| fixtures.load().on(tx).await)
        .await?;
    Ok(())
}

/// What `create_app` does to the database, the cache and the queue at boot.
#[cfg_attr(not(loco_db), allow(clippy::extra_unused_type_parameters))]
async fn converge<H: Hooks>(ctx: &AppContext) -> Result<()> {
    #[cfg(loco_db)]
    Box::pin(crate::db::converge::<H>(ctx, &ctx.config.database)).await?;
    #[cfg(loco_db)]
    Box::pin(crate::cache::converge(ctx)).await?;
    if let (Some(queue), Some(config)) = (&ctx.queue_provider, &ctx.config.queue) {
        Box::pin(bgworker::converge(queue, config)).await?;
    }
    Ok(())
}

/// The file behind a `sqlite:` URI.
#[cfg(loco_db)]
struct SqliteFile {
    path: PathBuf,
    memory: bool,
}

#[cfg(loco_db)]
impl SqliteFile {
    fn parse(uri: &str) -> Option<Self> {
        let rest = uri
            .strip_prefix("sqlite://")
            .or_else(|| uri.strip_prefix("sqlite:"))?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        Some(Self {
            path: PathBuf::from(path),
            memory: path.is_empty() || path == ":memory:" || query.contains("mode=memory"),
        })
    }

    const fn in_memory(&self) -> bool {
        self.memory
    }
}

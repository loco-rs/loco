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
use super::db::prepare::{Kind, Turn};
#[cfg(loco_db)]
use super::db::TestSupport;
use super::{
    jobs::{EnqueuedJob, TestQueue},
    request::RequestConfig,
};
use crate::{
    app::{
        object::{hooks_of, AnyApp},
        AppContext, Hooks,
    },
    bgworker::{self, Queue},
    boot,
    config::{Config, WorkerMode},
    environment::Environment,
    jobs::{Job, JobArgs},
    task::{Tasks, Vars},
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
    queue: std::sync::Arc<TestQueue>,
    tasks: std::sync::Arc<Tasks>,
    _handlers: ReleaseHandlers,
    #[cfg(loco_db)]
    fixtures: Arc<FixtureFolder>,
    #[cfg(loco_db)]
    _db: Option<TestDb>,
}

/// Drops the queue's job handlers with the app. Each handler holds the app's
/// context and the context holds the queue, so without this the context, and
/// with it the test's open transaction, would outlive the test.
///
/// It also ends the test's transaction, whoever still has a handle on it: a
/// task the test left running gets an error from its next statement.
struct ReleaseHandlers {
    queue: std::sync::Arc<TestQueue>,
    #[cfg(loco_db)]
    db: loco_orm::Db,
}

impl Drop for ReleaseHandlers {
    fn drop(&mut self) {
        self.queue.release_handlers();
        #[cfg(loco_db)]
        self.db.__end_pin();
    }
}

impl TestApp {
    /// Run `fut` as app code runs: this test's database is the one statements
    /// use when none is named, and attachments go to this app's storage:
    /// `app.scope(async { Post::published().count().await })`, or for one call
    /// `app.scope(Post::count())`.
    #[cfg(loco_db)]
    pub fn scope<F: IntoFuture>(&self, fut: F) -> impl Future<Output = F::Output> {
        super::scope::run(&self.ctx, || fut.into_future())
    }

    /// Without a database there is nothing to scope: `fut` runs as it is, so
    /// one test reads the same in every app.
    #[cfg(not(loco_db))]
    pub async fn scope<F: IntoFuture>(&self, fut: F) -> F::Output {
        fut.await
    }

    /// The fixture labelled `label`, as this test sees it (Rails'
    /// `users(:ann)`): `app.fixture::<User>("ann").await?`.
    ///
    /// Fixtures are the `*.yml` files under `tests/fixtures`, one per table,
    /// loaded once per test binary. Strict loading is off for the record: for a
    /// model declared `strict_loading_by_default` the type is
    /// `<Model as loco_orm::Model>::OfFixture`.
    ///
    /// # Errors
    /// No such label in the model's fixture file, or the row is gone.
    #[cfg(loco_db)]
    pub async fn fixture<R>(&self, label: &str) -> Result<R>
    where
        R: loco_orm::fixtures::FixtureRecord,
        R::Model: loco_orm::model::Keyed<Key = loco_orm::Id<R::Model>>,
    {
        Ok(self.fixtures.get::<R>(label).on(&self.ctx.db).await?)
    }
}

/// Jobs (Rails' `ActiveJob::TestHelper`). Every job the app queues lands on
/// an in-memory test queue. Under `workers.mode: ForegroundBlocking` it also
/// runs before `perform_later` returns; under `BackgroundQueue` it waits for
/// [`TestApp::perform_enqueued_jobs`].
impl TestApp {
    /// Every job queued since boot (or the last
    /// [`clear_enqueued_jobs`](TestApp::clear_enqueued_jobs)), oldest first.
    #[must_use]
    pub fn enqueued_jobs(&self) -> Vec<EnqueuedJob> {
        self.queue.enqueued()
    }

    /// The queued jobs of `J`, oldest first.
    #[must_use]
    pub fn enqueued_jobs_of<J: Job>(&self) -> Vec<EnqueuedJob> {
        self.enqueued_jobs()
            .into_iter()
            .filter(|job| job.name == J::job_name())
            .collect()
    }

    /// Every job run so far, oldest first.
    #[must_use]
    pub fn performed_jobs(&self) -> Vec<EnqueuedJob> {
        self.queue.performed()
    }

    /// Runs the jobs waiting on the queue, and the jobs they queue in turn,
    /// until none is left; how many ran (Rails' `perform_enqueued_jobs`).
    ///
    /// # Errors
    /// The first job that fails, or one whose type is not registered.
    pub async fn perform_enqueued_jobs(&self) -> Result<usize> {
        self.ctx.db_scope(|| self.queue.perform_enqueued()).await
    }

    /// Forgets the jobs queued and run so far; the waiting ones are dropped.
    pub fn clear_enqueued_jobs(&self) {
        self.queue.clear_recorded();
    }

    /// Fails the test unless exactly `count` jobs were queued.
    ///
    /// # Panics
    /// When the number differs.
    #[track_caller]
    pub fn assert_enqueued_jobs(&self, count: usize) {
        let jobs = self.enqueued_jobs();
        assert!(
            jobs.len() == count,
            "expected {count} enqueued jobs, got {}: {}",
            jobs.len(),
            names(&jobs)
        );
    }

    /// Fails the test if any job was queued.
    #[track_caller]
    pub fn assert_no_enqueued_jobs(&self) {
        self.assert_enqueued_jobs(0);
    }

    /// Fails the test unless exactly `count` jobs ran.
    ///
    /// # Panics
    /// When the number differs.
    #[track_caller]
    pub fn assert_performed_jobs(&self, count: usize) {
        let jobs = self.performed_jobs();
        assert!(
            jobs.len() == count,
            "expected {count} performed jobs, got {}: {}",
            jobs.len(),
            names(&jobs)
        );
    }

    /// Fails the test unless a `J` was queued with `args` (Rails'
    /// `assert_enqueued_with(job:, args:)`); a record matches by its id.
    ///
    /// # Panics
    /// When no such job was queued, or `args` cannot be serialized.
    #[track_caller]
    pub fn assert_enqueued_with<J: Job>(&self, args: &J::Args) {
        let want = match args.serialize_args() {
            Ok(want) => want,
            Err(err) => panic!("cannot serialize the arguments of {}: {err}", J::job_name()),
        };
        let jobs = self.enqueued_jobs_of::<J>();
        assert!(
            jobs.iter().any(|job| job.args == want),
            "no {} was enqueued with {want}; enqueued: {:?}",
            J::job_name(),
            jobs.iter().map(|job| &job.args).collect::<Vec<_>>()
        );
    }
}

/// Mail (Rails' `ActionMailer::TestHelper`). A test app sends through the
/// test transport, whatever `config/test.yaml` says.
#[cfg(feature = "mailer")]
impl TestApp {
    /// The mails sent so far (Rails' `ActionMailer::Base.deliveries`).
    #[must_use]
    pub fn deliveries(&self) -> crate::mailer::Deliveries {
        self.ctx.mailer.deliveries()
    }

    /// Fails the test unless exactly `count` mails were sent.
    ///
    /// # Panics
    /// When the number differs.
    #[track_caller]
    pub fn assert_emails(&self, count: usize) {
        let sent = self.deliveries().count;
        assert!(sent == count, "expected {count} emails sent, got {sent}");
    }

    /// Fails the test if any mail was sent.
    #[track_caller]
    pub fn assert_no_emails(&self) {
        self.assert_emails(0);
    }

    /// Fails the test unless exactly `count` mails were queued with
    /// `deliver_later`.
    ///
    /// # Panics
    /// When the number differs.
    #[track_caller]
    pub fn assert_enqueued_emails(&self, count: usize) {
        let queued = self
            .enqueued_jobs()
            .iter()
            .filter(|job| MAIL_JOBS.contains(&job.name.as_str()))
            .count();
        assert!(
            queued == count,
            "expected {count} enqueued emails, got {queued}"
        );
    }
}

/// The jobs that deliver a mail queued with `deliver_later`.
#[cfg(feature = "mailer")]
const MAIL_JOBS: [&str; 3] = ["DeliverMailJob", "MailerWorker", "MultiMailerWorker"];

/// Tasks.
impl TestApp {
    /// Runs the task `name` with `vars` (`[("dry_run", "true")]`) as
    /// `cargo loco task name dry_run:true` would, in this test's database.
    ///
    /// # Errors
    /// No such task, or what the task returns.
    pub async fn run_task(&self, name: &str, vars: &[(&str, &str)]) -> Result<()> {
        let vars = Vars::from_cli_args(
            vars.iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
        );
        self.ctx
            .db_scope(|| self.tasks.run(&self.ctx, name, &vars))
            .await
    }
}

fn names(jobs: &[EnqueuedJob]) -> String {
    jobs.iter()
        .map(|job| job.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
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
        super::scope::run(&ctx, || callback(request, ctx.clone())).await;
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
        with: Setup {
            isolated: false,
            config: None,
            request: None,
            fixtures: PathBuf::from(FIXTURES),
        },
        app: PhantomData,
    }
}

/// [`boot_test`]'s options; `.await` it to boot.
#[must_use = "a test app boots only when awaited"]
pub struct BootTest<H> {
    with: Setup,
    app: PhantomData<fn() -> H>,
}

struct Setup {
    isolated: bool,
    config: Option<Config>,
    request: Option<RequestConfig>,
    fixtures: PathBuf,
}

impl<H: Hooks> BootTest<H> {
    /// Run without the wrapping transaction (Rails
    /// `self.use_transactional_tests = false`): the test's writes are
    /// committed, to a database of its own that is dropped when the test ends.
    pub const fn isolated(mut self) -> Self {
        self.with.isolated = true;
        self
    }

    /// Boot with this configuration instead of `config/test.yaml`.
    pub fn config(mut self, config: Config) -> Self {
        self.with.config = Some(config);
        self
    }

    /// Read the fixtures from `dir` instead of `tests/fixtures` (Rails
    /// `fixture_paths`).
    pub fn fixture_path(mut self, dir: impl Into<PathBuf>) -> Self {
        self.with.fixtures = dir.into();
        self
    }

    /// Settings of the test server behind [`TestApp::request`].
    pub fn request_config(mut self, config: RequestConfig) -> Self {
        self.with.request = Some(config);
        self
    }
}

impl<H: Hooks> IntoFuture for BootTest<H> {
    type Output = Result<TestApp>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<TestApp>>>>;

    fn into_future(self) -> Self::IntoFuture {
        boot_of(hooks_of::<H>(), self.with)
    }
}

fn boot_of(hooks: AnyApp, with: Setup) -> Pin<Box<dyn Future<Output = Result<TestApp>>>> {
    Box::pin(boot_in(hooks, with))
}

async fn boot_in(hooks: AnyApp, with: Setup) -> Result<TestApp> {
    let environment = Environment::Test;
    let mut config = match with.config {
        Some(config) => config,
        None => hooks.load_config(&environment).await?,
    };
    // The test queue below replaces whatever queue the config names.
    let inline = config.workers.mode != WorkerMode::BackgroundQueue;
    config.workers.mode = WorkerMode::ForegroundBlocking;
    #[cfg(loco_db)]
    let db = test_database(hooks, &mut config, with.isolated, &with.fixtures).await?;
    #[cfg(not(loco_db))]
    let db = Database { fresh: true };
    #[cfg(loco_db)]
    let pinned = if db.pinned {
        boot::Pinned::Yes
    } else {
        boot::Pinned::No
    };
    #[cfg(not(loco_db))]
    let pinned = boot::Pinned::No;
    let mut ctx = Box::pin(boot::create_context_on(hooks, &environment, config, pinned)).await?;
    if db.fresh {
        Box::pin(converge(hooks, &ctx)).await?;
        #[cfg(loco_db)]
        crate::db::load_fixtures(&ctx.db, &with.fixtures).await?;
    }
    // Rails' `:test` queue adapter and `:test` delivery method.
    let queue = std::sync::Arc::new(TestQueue::new(inline));
    ctx.config.workers.mode = WorkerMode::BackgroundQueue;
    ctx.queue_provider = Some(std::sync::Arc::new(Queue::from_provider(queue.clone())));
    #[cfg(feature = "mailer")]
    {
        ctx.mailer = crate::mailer::EmailSender::stub();
    }
    let handlers = ReleaseHandlers {
        queue: queue.clone(),
        #[cfg(loco_db)]
        db: ctx.db.clone(),
    };
    Box::pin(boot::register_workers(hooks, &ctx)).await?;
    let mut tasks = Tasks::default();
    hooks.tasks(&mut tasks);
    let booted = Box::pin(boot::run_app_of(hooks, &boot::StartMode::ServerOnly, ctx)).await?;
    let router = booted.router.clone().unwrap_or_default();
    let request = TestServer::new_with_config(
        router.into_make_service_with_connect_info::<SocketAddr>(),
        with.request.unwrap_or_default(),
    )
    .map_err(|err| Error::string(&format!("could not start the test server: {err}")))?;
    Ok(TestApp {
        ctx: booted.app_context.clone(),
        request,
        app_context: booted.app_context,
        router: booted.router,
        queue,
        tasks: std::sync::Arc::new(tasks),
        _handlers: handlers,
        #[cfg(loco_db)]
        fixtures: Arc::new(FixtureFolder::read(&with.fixtures)?),
        #[cfg(loco_db)]
        _db: db.made,
    })
}

/// The database one test runs on.
struct Database {
    /// Made for this test alone, and removed when it ends.
    #[cfg(loco_db)]
    made: Option<TestDb>,
    /// Run in a transaction that is never committed.
    #[cfg(loco_db)]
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
async fn test_database(
    hooks: AnyApp,
    config: &mut Config,
    isolated: bool,
    fixtures: &Path,
) -> Result<Database> {
    let uri = config.database.uri.clone();
    super::db::remove_stale(&uri).await;
    if let Some(sqlite) = SqliteFile::parse(&uri) {
        if sqlite.in_memory() {
            // Every boot opens a new, empty database: nothing to roll back.
            return Ok(Database {
                made: None,
                pinned: false,
                fresh: true,
            });
        }
        prepare(hooks, config, fixtures).await?;
        let support = super::db::SqliteTest::new(&uri)?;
        let copy = SqliteFile::parse(support.get_connection_str())
            .ok_or_else(|| Error::string("the SQLite test database has no file"))?;
        {
            let _turn = Turn::on_file(&sqlite.path, Kind::Copy).await;
            sqlite.copy_to(&uri, &copy.path).await?;
        }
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
        prepare(hooks, config, fixtures).await?;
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

/// A database the app opens besides its own, for the test that runs on `test`:
/// pinned until `test` is unpinned.
#[cfg(loco_db)]
async fn named_database(
    test: &loco_orm::Db,
    mut config: crate::config::Database,
    clock: &crate::clock::Clock,
) -> Result<loco_orm::Db> {
    let on_file = SqliteFile::parse(&config.uri).filter(|file| !file.in_memory());
    let made = if let Some(sqlite) = on_file {
        let support = super::db::SqliteTest::new(&config.uri)?;
        let uri = support.get_connection_str().to_string();
        if let Some(copy) = SqliteFile::parse(&uri).filter(|_| sqlite.path.exists()) {
            sqlite.copy_to(&config.uri, &copy.path).await?;
        }
        config.uri = uri;
        Some(TestDb {
            support: Box::new(support),
        })
    } else {
        None
    };
    let db = crate::db::open(&config, clock).await?.pinned().await?;
    let pinned = db.clone();
    if !test.__at_end(move || {
        pinned.__end_pin();
        drop(made);
    }) {
        db.__end_pin();
    }
    Ok(db)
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
async fn prepare(hooks: AnyApp, config: &Config, fixtures: &Path) -> Result<()> {
    crate::db::NAMED.get_or_init(|| {
        |test, config, clock| Box::pin(async move { named_database(&test, config, &clock).await })
    });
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
        // Until the database is ready: other test processes may want it too.
        let _turn = match SqliteFile::parse(uri) {
            Some(file) if file.in_memory() => Turn::None,
            Some(file) => Turn::on_file(&file.path, Kind::Prepare).await,
            #[cfg(feature = "postgres")]
            None => Turn::on_server(uri).await,
            #[cfg(not(feature = "postgres"))]
            None => Turn::None,
        };
        if SqliteFile::parse(uri).is_none() && !loco_orm::Db::database_exists(uri).await? {
            loco_orm::Db::create_database(uri, None).await?;
        }
        crate::db::create_queue_database(config).await?;
        let ctx = Box::pin(boot::create_context_of(
            hooks,
            &Environment::Test,
            config.clone(),
        ))
        .await?;
        #[cfg(feature = "postgres")]
        let source = (config.database.dangerously_recreate && SqliteFile::parse(uri).is_none())
            .then(|| super::db::as_prepared::source(hooks, &ctx.db, fixtures))
            .flatten();
        #[cfg(feature = "postgres")]
        if let Some(source) = &source
            && super::db::as_prepared::is_current(&ctx.db, source).await
        {
            // The tests of another process may be running on it.
            let mut kept = ctx.config.database.clone();
            kept.dangerously_recreate = false;
            kept.dangerously_truncate = false;
            Box::pin(crate::db::converge_of(hooks, &ctx, &kept)).await?;
            Box::pin(converge_loco(&ctx)).await?;
            ctx.db.close().await;
            return Ok(());
        }
        Box::pin(converge(hooks, &ctx)).await?;
        crate::db::load_fixtures(&ctx.db, fixtures).await?;
        #[cfg(feature = "postgres")]
        if let Some(source) = &source {
            super::db::as_prepared::note(&ctx.db, source).await;
        }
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

/// What `create_app` does to the database, the cache and the queue at boot.
#[cfg_attr(not(loco_db), allow(unused_variables))]
async fn converge(hooks: AnyApp, ctx: &AppContext) -> Result<()> {
    #[cfg(loco_db)]
    Box::pin(crate::db::converge_of(hooks, ctx, &ctx.config.database)).await?;
    converge_loco(ctx).await
}

/// The tables Loco keeps for itself.
async fn converge_loco(ctx: &AppContext) -> Result<()> {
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

    /// Copies the database to `to`. While another connection has the file
    /// open, its latest commits are in the write-ahead log beside it and not
    /// in the file, so then `SQLite` writes the copy.
    async fn copy_to(&self, uri: &str, to: &Path) -> Result<()> {
        let mut log = self.path.clone().into_os_string();
        log.push("-wal");
        if std::fs::metadata(log).map_or(true, |log| log.len() == 0) {
            std::fs::copy(&self.path, to)?;
            return Ok(());
        }
        let to = to.to_string_lossy().replace('\'', "''");
        let db = loco_orm::Db::connect(uri).await?;
        let copied = db
            .raw_connection()
            .execute(&format!("VACUUM INTO '{to}'"))
            .await;
        db.close().await;
        copied?;
        Ok(())
    }
}

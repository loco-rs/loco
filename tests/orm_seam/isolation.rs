//! What Rails' transactional tests promise, under load: whatever a test's code does, the
//! other tests do not see it, and the shared database holds the fixtures afterwards.

use std::collections::BTreeMap;
use std::io::{BufRead, Read};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use loco_orm::Current;
use loco_rs::config::WorkerMode;
use loco_rs::testing::prelude::{boot_test, TestApp};

use super::*;

const FIXTURES: [&str; 3] = ["fixture_1", "fixture_2", "fixture_3"];

/// `SeamApp` with a second, named database and a handler per way of writing a row.
struct IsoApp;

impl Hooks for IsoApp {
    fn app_name() -> &'static str {
        "orm_seam_isolation"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    async fn initializers(ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        let named = ctx.config.initializers.is_some();
        Ok(if named {
            vec![Box::new(
                loco_rs::initializers::multi_db::MultiDbInitializer,
            )]
        } else {
            vec![]
        })
    }

    fn routes(routes: &mut RouteSet) {
        routes.post("/write/{how}", write);
        routes.post("/named", write_named);
        routes.get("/slugs", slugs);
    }

    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {
        jobs.register::<MakeNoteJob>();
    }

    fn migrations() -> Migrations {
        SeamApp::migrations()
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &FsPath) -> Result<()> {
        Ok(())
    }
}

async fn note(slug: impl Into<String>) -> Result<()> {
    Note::new()
        .set(Note::slug, slug.into())
        .set(Note::title, "Isolated")
        .create()
        .await?;
    Ok(())
}

async fn all_slugs() -> Result<Vec<String>> {
    let notes = Note::query().order(Note::slug).all().await?;
    Ok(notes.into_iter().map(|note| note.slug).collect())
}

fn give_up() -> Error {
    Error::string("on purpose")
}

async fn write(
    State(ctx): State<AppContext>,
    Path(how): Path<String>,
    Json(slug): Json<String>,
) -> Result<Response> {
    match how.as_str() {
        "create" => note(slug).await?,
        "spawn" => loco_rs::spawn(note(slug)).await.expect("join")?,
        "spawn_and_answer" => drop(loco_rs::spawn(note(slug))),
        "spawn_late" => drop(loco_rs::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            note(slug).await
        })),
        // The task's write is not part of the transaction.
        "spawn_in_transaction" => {
            let mut task = None;
            let rolled_back: Result<()> = ctx
                .db
                .transaction(async |_tx| {
                    note(format!("{slug}_gone")).await?;
                    task = Some(loco_rs::spawn(note(slug.clone())));
                    Err(give_up())
                })
                .await;
            assert!(rolled_back.is_err());
            task.expect("spawned").await.expect("join")?;
        }
        "nested" => {
            ctx.db
                .transaction(async |tx| {
                    note(slug.clone()).await?;
                    let inner: Result<()> = tx
                        .transaction(async |_tx| {
                            note(format!("{slug}_gone")).await?;
                            Err(give_up())
                        })
                        .await;
                    assert!(inner.is_err());
                    Ok::<_, Error>(())
                })
                .await?;
        }
        "begin" => {
            for (slug, commit) in [(slug.clone(), true), (format!("{slug}_gone"), false)] {
                let tx = ctx.db.begin().await?;
                Note::find_by(Note::slug.eq(FIXTURES[0])).on(&tx).await?;
                Note::new()
                    .set(Note::slug, slug)
                    .set(Note::title, "Isolated")
                    .create()
                    .on(&tx)
                    .await?;
                if commit {
                    tx.commit().await?;
                } else {
                    tx.rollback().await?;
                }
            }
        }
        "job" => {
            use loco_rs::jobs::Job;
            MakeNoteJob::perform_later(&ctx, &loco_rs::jobs::Json(slug)).await?;
        }
        #[cfg(feature = "mailer")]
        "mail" => {
            use loco_rs::mailer::Mailer;
            let email = loco_rs::mailer::Email {
                to: format!("{slug}@example.com"),
                subject: slug,
                text: "Hello".to_string(),
                ..Default::default()
            };
            SeamMailer::deliver_email(&ctx, &email).await?;
        }
        _ => return Err(Error::NotFound),
    }
    Ok(StatusCode::OK.into_response())
}

async fn write_named(
    axum::Extension(databases): axum::Extension<db::MultiDb>,
    Json(slug): Json<String>,
) -> Result<Response> {
    databases.get("other")?.scope(note(slug)).await?;
    Ok(StatusCode::OK.into_response())
}

async fn slugs(State(_ctx): State<AppContext>) -> Result<Response> {
    Ok(Json(all_slugs().await?).into_response())
}

// ---------------------------------------------------------------- one database for many tests

#[derive(Clone)]
struct Shared {
    config: Config,
    fixtures: PathBuf,
}

impl Shared {
    fn new(test_db: &TestDb) -> Self {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let fixtures =
            std::env::temp_dir().join(format!("seam_isolation_{}_{unique}", std::process::id()));
        std::fs::create_dir_all(&fixtures).unwrap();
        let rows = FIXTURES.map(|label| format!("{label}: {{ slug: $LABEL, title: Fixture }}\n"));
        std::fs::write(fixtures.join("seam_notes.yml"), rows.concat()).unwrap();
        let mut config = test_db.config();
        config.workers.mode = WorkerMode::ForegroundBlocking;
        Self { config, fixtures }
    }

    async fn boot(&self) -> TestApp {
        boot_test::<IsoApp>()
            .config(self.config.clone())
            .fixture_path(&self.fixtures)
            .await
            .expect("boot")
    }

    async fn boot_isolated(&self) -> TestApp {
        boot_test::<IsoApp>()
            .config(self.config.clone())
            .fixture_path(&self.fixtures)
            .isolated()
            .await
            .expect("boot")
    }

    /// What is committed in the shared database.
    async fn committed(&self) -> Vec<String> {
        let db = Db::connect(&self.config.database.uri)
            .await
            .expect("connect");
        let slugs = db.scope(all_slugs()).await.expect("slugs");
        db.close().await;
        slugs
    }

    async fn drop_with(self, test_db: TestDb) {
        std::fs::remove_dir_all(&self.fixtures).ok();
        test_db.drop_db().await;
    }
}

async fn send(app: &TestApp, how: &str, slug: &str) -> StatusCode {
    app.request
        .post(&format!("/write/{how}"))
        .json(&slug)
        .await
        .status_code()
}

/// The app sees the fixtures and `own`, nothing else.
async fn sees(app: &TestApp, own: &[&str]) {
    let seen: Vec<String> = app.request.get("/slugs").await.json();
    let mut expected = [&FIXTURES[..], own].concat();
    expected.sort_unstable();
    assert_eq!(seen, expected);
}

/// Boot, write one row, and check that the test starts and ends with what it should see.
async fn one_test(shared: Shared, how: &'static str, me: String) {
    let app = if how == "isolated" {
        shared.boot_isolated().await
    } else {
        shared.boot().await
    };
    let now = app.ctx.clock.now();
    assert!((chrono::Utc::now() - now).num_seconds().abs() < 60, "{now}");
    sees(&app, &[]).await;
    app.assert_no_enqueued_jobs();

    let (first, second) = (format!("{me}_1"), format!("{me}_2"));
    assert_eq!(send(&app, "create", &first).await, StatusCode::OK);
    match how {
        "panic" => std::panic::panic_any("on purpose"),
        "isolated" => sees(&app, &[&first]).await,
        "unique" => {
            for taken in [first.as_str(), FIXTURES[0]] {
                assert_eq!(send(&app, "create", taken).await, StatusCode::CONFLICT);
            }
            sees(&app, &[&first]).await;
            let again = app.scope(note(&first)).await;
            assert!(again.is_err());
            assert_eq!(send(&app, "create", &second).await, StatusCode::OK);
            sees(&app, &[&first, &second]).await;
        }
        "travel" => {
            app.ctx.clock.travel(chrono::Duration::days(400));
            assert_eq!(send(&app, "spawn", &second).await, StatusCode::OK);
            let row = Note::find_by(Note::slug.eq(second.as_str()))
                .on(&app.ctx.db)
                .await
                .unwrap()
                .expect("the row");
            let ahead = (row.created_at - chrono::Utc::now()).num_days();
            assert!((399..=400).contains(&ahead), "{ahead}");
        }
        "spawn_and_answer" => {
            assert_eq!(send(&app, how, &second).await, StatusCode::OK);
            tokio::time::timeout(Duration::from_secs(5), async {
                while !app.scope(all_slugs()).await.unwrap().contains(&second) {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await
            .expect("the task's row");
            sees(&app, &[&first, &second]).await;
        }
        // Still running when the test ends.
        "spawn_late" => assert_eq!(send(&app, how, &second).await, StatusCode::OK),
        "mail" => {
            assert_eq!(send(&app, how, &second).await, StatusCode::OK);
            #[cfg(feature = "mailer")]
            {
                app.assert_emails(1);
                assert!(app.deliveries().messages[0].contains(&second));
            }
            sees(&app, &[&first]).await;
        }
        _ => {
            assert_eq!(send(&app, how, &second).await, StatusCode::OK);
            sees(&app, &[&first, &second]).await;
        }
    }
}

const WAYS: [&str; 14] = [
    "create",
    "unique",
    "nested",
    "begin",
    "spawn",
    "spawn_and_answer",
    "spawn_late",
    "spawn_in_transaction",
    "job",
    #[cfg(feature = "mailer")]
    "mail",
    #[cfg(not(feature = "mailer"))]
    "create",
    "travel",
    "panic",
    "isolated",
    "begin",
];

/// Sixteen threads take tests from one list, each on a runtime of its own as `#[tokio::test]`
/// gives it one, some with worker threads.
#[tokio::test]
async fn parallel_tests_leave_only_the_fixtures() {
    on_each_dialect(|test_db| async move {
        let shared = Shared::new(&test_db);
        let queue: Mutex<Vec<_>> = Mutex::new(
            (0..4)
                .flat_map(|round| {
                    WAYS.iter()
                        .enumerate()
                        .map(move |(n, how)| (round, n, *how))
                })
                .collect(),
        );
        let failed = Mutex::new(BTreeMap::new());
        std::thread::scope(|threads| {
            for _ in 0..16 {
                threads.spawn(|| loop {
                    let Some((round, n, how)) = queue.lock().unwrap().pop() else {
                        break;
                    };
                    let me = format!("t{round}_{n}");
                    let test = shared.clone();
                    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        runtime(round % 2 == 1).block_on(one_test(test, how, me.clone()));
                    }));
                    let on_purpose = |panic: &Box<dyn std::any::Any + Send>| {
                        how == "panic" && panic.downcast_ref() == Some(&"on purpose")
                    };
                    if let Err(panic) = ended.as_ref()
                        && !on_purpose(panic)
                    {
                        let why = panic
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string));
                        failed.lock().unwrap().insert(format!("{me} {how}"), why);
                    }
                });
            }
        });
        assert_eq!(shared.committed().await, FIXTURES);
        assert_eq!(failed.into_inner().unwrap(), BTreeMap::new());
        shared.drop_with(test_db).await;
    })
    .await;
}

fn runtime(threads: bool) -> tokio::runtime::Runtime {
    if threads {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
    } else {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
    }
    .expect("runtime")
}

/// A task that outlives its test gets an error, whether it was between two statements or had a
/// transaction open, and nothing of it is written.
#[tokio::test]
#[allow(
    clippy::async_yields_async,
    reason = "the task is joined after the test ends"
)]
async fn a_task_still_running_when_the_test_ends_writes_nothing() {
    on_each_dialect(|test_db| async move {
        let shared = Shared::new(&test_db);
        for open_transaction in [false, true] {
            let app = shared.boot().await;
            let (started, has_started) = tokio::sync::oneshot::channel();
            let (end, ended) = tokio::sync::oneshot::channel::<()>();
            let task = app
                .scope(async {
                    loco_rs::spawn(async move {
                        note("before").await?;
                        let db = Current::db().expect("the test's database");
                        let tx = if open_transaction {
                            Some(db.begin().await?)
                        } else {
                            None
                        };
                        started.send(()).ok();
                        ended.await.ok();
                        if let Some(tx) = tx {
                            Note::new()
                                .set(Note::slug, "in_transaction")
                                .set(Note::title, "Late")
                                .create()
                                .on(&tx)
                                .await
                                .expect_err("the transaction is gone");
                            tx.commit().await.expect_err("nothing to commit");
                        }
                        assert!(
                            all_slugs().await.is_err(),
                            "a read reaches no other database"
                        );
                        note("after").await
                    })
                })
                .await;
            has_started.await.expect("started");
            drop(app);
            end.send(()).ok();
            let error = task.await.expect("join").expect_err("the test has ended");
            assert!(error.to_string().contains("has ended"), "{error}");
            assert_eq!(shared.committed().await, FIXTURES);
        }
        shared.drop_with(test_db).await;
    })
    .await;
}

/// A database the `multi_db` initializer opens is part of the test too.
#[tokio::test]
async fn a_named_database_is_rolled_back_with_the_test() {
    on_each_dialect(|test_db| async move {
        let mut shared = Shared::new(&test_db);
        // The same tables, on another pool.
        let other = shared.boot().await;
        drop(other);
        let mut named = shared.config.database.clone();
        named.max_connections = 2;
        shared.config.initializers = Some(
            std::iter::once((
                "multi_db".to_string(),
                serde_json::json!({ "other": named }),
            ))
            .collect(),
        );

        for _ in 0..2 {
            let app = shared.boot().await;
            for (slug, status) in [
                ("named", StatusCode::OK),
                ("named", StatusCode::CONFLICT),
                ("named_too", StatusCode::OK),
            ] {
                let sent = app.request.post("/named").json(&slug).await;
                assert_eq!(sent.status_code(), status, "{slug}");
            }
            drop(app);
            assert_eq!(shared.committed().await, FIXTURES);
        }
        shared.drop_with(test_db).await;
    })
    .await;
}

/// Both spellings of the scheme give an `.isolated()` test a database of its own.
#[tokio::test]
async fn an_isolated_test_leaves_the_shared_database_alone_whatever_the_scheme() {
    on_each_dialect(|test_db| async move {
        let mut shared = Shared::new(&test_db);
        drop(shared.boot().await);
        shared.config.database.uri = test_db.uri.replacen("postgres://", "postgresql://", 1);
        let app = shared.boot_isolated().await;
        assert_eq!(send(&app, "create", "own").await, StatusCode::OK);
        sees(&app, &["own"]).await;
        assert_eq!(shared.committed().await, FIXTURES);
        drop(app);
        shared.drop_with(test_db).await;
    })
    .await;
}

// ---------------------------------------------------------------- killed runs

/// Set for a child process: the database URI, the fixture folder, and whether it waits.
const CHILD: &str = "SEAM_ISOLATION_CHILD";

/// Not a test of its own: `killed_runs_leave_nothing_for_long` runs it in another process.
#[tokio::test]
async fn an_isolated_test_in_another_process() {
    let Ok(child) = std::env::var(CHILD) else {
        return;
    };
    let (uri, fixtures, wait): (String, PathBuf, bool) = serde_json::from_str(&child).unwrap();
    let test_db = TestDb {
        uri,
        cleanup: Cleanup::File(PathBuf::new()),
    };
    let shared = Shared {
        config: test_db.config(),
        fixtures,
    };
    let app = shared.boot_isolated().await;
    println!("\nRUNS ON {}", app.ctx.config.database.uri);
    if wait {
        std::future::pending::<()>().await;
    }
}

struct OtherRun {
    process: std::process::Child,
    /// Kept: a test binary fails when it cannot print.
    _out: std::io::BufReader<std::process::ChildStdout>,
    uri: String,
}

impl Drop for OtherRun {
    fn drop(&mut self) {
        self.kill();
    }
}

impl OtherRun {
    /// SIGKILL on Unix.
    fn kill(&mut self) {
        self.process.kill().ok();
        self.process.wait().ok();
    }

    fn start(shared: &Shared, wait: bool) -> Self {
        let child = (&shared.config.database.uri, &shared.fixtures, wait);
        let mut process = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("isolation::an_isolated_test_in_another_process")
            .env(CHILD, serde_json::to_string(&child).unwrap())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("start the test binary");
        let mut out = std::io::BufReader::new(process.stdout.take().unwrap());
        let uri = out
            .by_ref()
            .lines()
            .map_while(std::result::Result::ok)
            .find_map(|line| line.strip_prefix("RUNS ON ").map(ToString::to_string))
            .expect("the other run's database");
        Self {
            process,
            _out: out,
            uri,
        }
    }

    async fn has_database(&self) -> bool {
        Db::database_exists(&self.uri).await.unwrap()
    }
}

/// The databases of a killed run are removed when the next run starts. Those of a run in
/// progress are not.
#[tokio::test]
async fn killed_runs_leave_nothing_for_long() {
    on_each_dialect(|test_db| async move {
        let shared = Shared::new(&test_db);
        let mut running = OtherRun::start(&shared, true);
        let mut killed = OtherRun::start(&shared, true);
        // Asked while it runs: from its end on, any test process that starts may remove it.
        assert!(killed.has_database().await);
        killed.kill();

        let mut next = OtherRun::start(&shared, false);
        assert!(next.process.wait().unwrap().success());
        assert!(!killed.has_database().await, "left: {}", killed.uri);
        assert!(!next.has_database().await, "left: {}", next.uri);
        assert!(running.has_database().await, "removed: {}", running.uri);

        running.kill();
        let mut last = OtherRun::start(&shared, false);
        assert!(last.process.wait().unwrap().success());
        assert!(!running.has_database().await, "left: {}", running.uri);
        shared.drop_with(test_db).await;
    })
    .await;
}

// ---------------------------------------------------------------- the first run

/// Set for a child process: the database URI, the fixture folder, and when to begin.
const FIRST: &str = "SEAM_FIRST_RUN";

/// Not a test of its own: `test_processes_started_together_prepare_the_database_once` runs it.
#[tokio::test]
async fn a_test_of_one_of_several_processes() {
    let Ok(child) = std::env::var(FIRST) else {
        return;
    };
    let (uri, fixtures, at): (String, PathBuf, std::time::SystemTime) =
        serde_json::from_str(&child).unwrap();
    let test_db = TestDb {
        uri,
        cleanup: Cleanup::File(PathBuf::new()),
    };
    let shared = Shared {
        config: test_db.config(),
        fixtures,
    };
    let left = at.duration_since(std::time::SystemTime::now());
    tokio::time::sleep(left.unwrap_or_default()).await;
    let app = shared.boot().await;
    sees(&app, &[]).await;
}

/// `cargo nextest`, or two `cargo test` side by side, on a machine that never ran the tests.
#[tokio::test]
async fn test_processes_started_together_prepare_the_database_once() {
    on_each_dialect(|mut test_db| async move {
        for round in 0..3 {
            // Not there yet: `on_each_dialect` made the PostgreSQL one.
            if let Cleanup::Postgres { admin_uri, name } = &test_db.cleanup {
                let admin = Db::connect(admin_uri).await.expect("admin connection");
                loco_orm::raw::execute(&format!("DROP DATABASE IF EXISTS \"{name}\""))
                    .run()
                    .on(&admin)
                    .await
                    .expect("drop");
                admin.close().await;
            }
            if let Cleanup::File(path) = &mut test_db.cleanup {
                path.set_extension(format!("{round}.db"));
                test_db.uri = format!("sqlite://{}?mode=rwc", path.display());
            }
            let shared = Shared::new(&test_db);
            let at = std::time::SystemTime::now() + Duration::from_millis(300);
            let child = (&shared.config.database.uri, &shared.fixtures, at);
            let child = serde_json::to_string(&child).unwrap();
            let processes = [(); 4].map(|()| {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "--nocapture"])
                    .arg("isolation::a_test_of_one_of_several_processes")
                    .env(FIRST, &child)
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("start the test binary")
            });
            for process in processes {
                let out = process.wait_with_output().unwrap();
                assert!(
                    out.status.success(),
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            std::fs::remove_dir_all(&shared.fixtures).ok();
            if let Cleanup::File(path) = &test_db.cleanup {
                for end in ["", "-wal", "-shm"] {
                    std::fs::remove_file(format!("{}{end}", path.display())).ok();
                }
            }
        }
        test_db.drop_db().await;
    })
    .await;
}

/// The configuration `loco new` writes recreates the schema: a process that begins must not take the
/// tables of those that run (`cargo nextest`, two `cargo test` side by side).
#[tokio::test]
async fn a_process_that_starts_later_leaves_the_tables_of_the_others() {
    on_each_dialect(|test_db| async move {
        let shared = Shared::new(&test_db);
        let child = (&shared.config.database.uri, &shared.fixtures);
        let child = serde_json::to_string(&child).unwrap();
        let one_process = || {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--nocapture"])
                .arg("isolation::one_process_of_tests")
                .env(PROCESS, &child)
                .output()
                .unwrap();
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| (0..5).for_each(|_| one_process()));
            }
        });

        // What somebody else wrote is gone for the next one.
        let db = Db::connect(&shared.config.database.uri).await.unwrap();
        db.scope(note("left over")).await.expect("a row");
        db.close().await;
        one_process();
        shared.drop_with(test_db).await;
    })
    .await;
}

/// Set for a child process: the database URI and the fixture folder.
const PROCESS: &str = "SEAM_PROCESS_OF_TESTS";

/// Not a test of its own: `a_process_that_starts_later_leaves_the_tables_of_the_others` runs it.
#[tokio::test]
async fn one_process_of_tests() {
    let Ok(child) = std::env::var(PROCESS) else {
        return;
    };
    let (uri, fixtures): (String, PathBuf) = serde_json::from_str(&child).unwrap();
    let test_db = TestDb {
        uri,
        cleanup: Cleanup::File(PathBuf::new()),
    };
    let mut config = test_db.config();
    config.database.dangerously_recreate = true;
    let shared = Shared { config, fixtures };
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_millis(400) {
        let app = shared.boot().await;
        sees(&app, &[]).await;
        app.scope(note("mine")).await.unwrap();
        sees(&app, &["mine"]).await;
    }
}

/// Whether an app's database was in scope when the value was dropped.
struct InScope(std::sync::Arc<Mutex<Vec<bool>>>);

impl Drop for InScope {
    fn drop(&mut self) {
        self.0.lock().unwrap().push(Current::db().is_some());
    }
}

/// The scope of a test is one from its first poll to its last, and its body is dropped in it.
#[tokio::test]
async fn a_scope_lasts_from_the_first_poll_to_the_drop() {
    on_each_dialect(|test_db| async move {
        let shared = Shared::new(&test_db);
        let app = shared.boot_isolated().await;

        app.scope(async {
            let tx = app.ctx.db.begin().await.unwrap();
            tokio::time::sleep(Duration::from_millis(1)).await;
            let err = note("beside").await.expect_err("outside the transaction");
            assert!(err.to_string().contains("begin()"), "{err}");
            tokio::time::sleep(Duration::from_millis(1)).await;
            tx.rollback().await.unwrap();
            note("after").await.unwrap();
        })
        .await;
        sees(&app, &["after"]).await;

        let drops = std::sync::Arc::default();
        let body = |cut: bool| {
            let held = InScope(std::sync::Arc::clone(&drops));
            app.scope(async move {
                let _held = held;
                if cut {
                    std::future::pending::<()>().await;
                }
            })
        };
        body(false).await;
        tokio::time::timeout(Duration::from_millis(5), body(true))
            .await
            .expect_err("cut short");
        assert_eq!(*drops.lock().unwrap(), [true, true]);
        assert!(Current::db().is_none());

        drop(app);
        shared.drop_with(test_db).await;
    })
    .await;
}

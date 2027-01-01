//! Secret values stay out of everything the framework prints or stores for a
//! person to read: the log, stderr, the error page, the error reporter, a
//! job's last error and `cargo loco jobs`.
//!
//! The test runs a small app as a process of its own, because the log, the
//! panic hook, the encryption keys and the filtered columns belong to the
//! process. This binary is both: started with `REDACTION_APP` set it is the
//! app's command line, otherwise it is the test. It runs on `SQLite`, and on
//! PostgreSQL when `ORM_PG_URL` names one.

#![cfg(not(windows))] // never tried there

use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path as FsPath, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use axum::extract::{Path, Query, State};
use futures_util::{FutureExt as _, StreamExt as _};
use loco_rs::{
    app::{AppContext, Hooks},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    environment::Environment,
    error_reporter::{ErrorReport, ErrorSink},
    jobs::{Job, Jobs, Json},
    prelude::*,
};
use serde::{Deserialize, Serialize};

mod migrations {
    loco_rs::orm::migrations!(crate = loco_rs::orm; m20260101_000001_create_tables,);
}

// ---------------------------------------------------------------- the app

/// Not listed in `Hooks::models`: its columns must be filtered all the same.
#[model]
pub struct Patient {
    pub id: Id<Patient>,
    pub name: String,
    #[encrypts]
    pub diagnosis: Option<String>,
    #[encrypts(deterministic)]
    pub phone: Option<String>,
    pub api_key: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Card {
    pub id: Id<Card>,
    #[encrypts]
    pub holder: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(FilteredDebug, Serialize, Deserialize)]
struct PatientParams {
    name: String,
    diagnosis: Option<String>,
    phone: Option<String>,
    api_key: String,
}

/// Prints itself with the standard `Debug`, as an app's own type may.
#[derive(Debug, Serialize, Deserialize)]
struct Letter {
    name: String,
    token: String,
    to: Vec<Recipient>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Recipient {
    password: String,
}

#[derive(Debug, Deserialize)]
struct Lookup {
    secret: String,
}

async fn create(Json(p): Json<PatientParams>) -> Result<Response> {
    Patient::new()
        .set(Patient::name, p.name)
        .set(Patient::diagnosis, p.diagnosis)
        .set(Patient::phone, p.phone)
        .set(Patient::api_key, p.api_key)
        .create()
        .await?;
    format::empty()
}

async fn create_card(Json(p): Json<serde_json::Value>) -> Result<Response> {
    let holder = p["holder"].as_str().unwrap_or_default().to_string();
    Card::new().set(Card::holder, holder).create().await?;
    format::empty()
}

async fn panic_filtered(Json(p): Json<PatientParams>) -> Result<Response> {
    panic!("unexpected params {p:?}")
}

async fn panic_plain(Json(p): Json<Letter>) -> Result<Response> {
    panic!("unexpected letter {p:?}")
}

/// The value alone, without the name that would give it away.
async fn panic_value(Query(p): Query<Lookup>) -> Result<Response> {
    panic!("cannot use {} here", p.secret)
}

/// PostgreSQL quotes the value it cannot cast; `SQLite` the name it lacks.
async fn cast(State(ctx): State<AppContext>, Query(p): Query<Lookup>) -> Result<Response> {
    run_cast(&ctx, p.secret).await?;
    format::empty()
}

/// Answers with the text of the error, which no log filter sees.
async fn cast_shown(State(ctx): State<AppContext>, Query(p): Query<Lookup>) -> Result<Response> {
    let error = run_cast(&ctx, p.secret).await.expect_err("a failing cast");
    format::text(&error.to_string())
}

/// Breaks off after its first piece, once the status is sent.
async fn cast_in_body(State(ctx): State<AppContext>, Query(p): Query<Lookup>) -> Result<Response> {
    let failing = async move {
        // While it waits, the server sends the head and the first piece.
        tokio::task::yield_now().await;
        let done = run_cast(&ctx, p.secret).await;
        done.map(|()| "").map_err(|err| format!("cut off: {err}"))
    };
    let pieces = [async { Ok("first") }.boxed(), failing.boxed()];
    let body = futures_util::stream::iter(pieces).then(|piece| piece);
    Ok(axum::body::Body::from_stream(body).into_response())
}

async fn run_cast(ctx: &AppContext, secret: String) -> loco_rs::orm::Result<()> {
    let sql = if ctx.db.dialect() == loco_rs::orm::Dialect::Postgres {
        "UPDATE patients SET id = id WHERE api_key = $1 AND id = ($1::text)::bigint"
    } else {
        "SELECT json_extract('{}', ?1)"
    };
    loco_rs::orm::raw::execute(sql).bind(secret).run().await?;
    Ok(())
}

async fn enqueue(State(ctx): State<AppContext>, Json(p): Json<Letter>) -> Result<Response> {
    let letter = Json(p);
    ErrJob::perform_later(&ctx, &letter).await?;
    PanicJob::perform_later(&ctx, &letter).await?;
    format::empty()
}

async fn reset(Path(_token): Path<String>) -> Result<Response> {
    format::empty()
}

struct ErrJob;

impl Job for ErrJob {
    type Args = Json<Letter>;

    async fn perform(_ctx: &AppContext, Json(letter): Self::Args) -> Result<()> {
        Err(Error::string(&format!("cannot send {letter:?}")))
    }
}

struct PanicJob;

impl Job for PanicJob {
    type Args = Json<Letter>;

    async fn perform(_ctx: &AppContext, Json(letter): Self::Args) -> Result<()> {
        panic!("cannot process {letter:?}")
    }
}

/// Appends every report, whole, to `reports.txt`.
struct FileSink;

impl ErrorSink for FileSink {
    fn name(&self) -> &'static str {
        "file"
    }

    fn report(&self, report: &ErrorReport) {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("reports.txt")
            .expect("open the report file");
        writeln!(file, "{report:?}").expect("write the report");
    }
}

struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        "redaction"
    }

    async fn boot(mode: StartMode, env: &Environment, config: Config) -> Result<BootResult> {
        create_app::<Self>(mode, env, config).await
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        ctx.errors.register(FileSink);
        Ok(ctx)
    }

    fn routes(routes: &mut RouteSet) {
        routes.post("/patients", create);
        routes.post("/cards", create_card);
        routes.post("/panic/filtered", panic_filtered);
        routes.post("/panic/plain", panic_plain);
        routes.get("/panic/value", panic_value);
        routes.get("/cast", cast);
        routes.get("/cast/shown", cast_shown);
        routes.get("/cast/body", cast_in_body);
        routes.post("/letters", enqueue);
        routes.get("/passwords/{token}", reset);
    }

    fn jobs(jobs: &mut Jobs) {
        jobs.register::<ErrJob>();
        jobs.register::<PanicJob>();
    }

    fn models(models: &mut loco_rs::describe::Models) {
        models.register::<Card>();
    }

    fn migrations() -> loco_rs::orm::migrate::Migrations {
        migrations::all()
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &FsPath) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------- harness

const KEY: &str = "3ebe7e9931ab771abad6d8f53c9666fb";
const SESSION_SECRET: &str = "5e0c9f1ab27d4836905cfe1284ab37d65e0c9f1ab27d4836905cfe1284ab37d6";
const OTHER_KEY: &str = "2bcdaf8052b58c30c7ff10155625cda4";

/// One database, one folder for the config, the logs and the reports.
struct Site {
    folder: PathBuf,
    uri: String,
    environment: &'static str,
    port: u16,
    _held: Option<tokio::net::TcpSocket>,
}

/// A free port, and on Linux the socket that keeps it: it never listens, the server started on
/// the port can, and the kernel gives it to nobody else.
fn held_port() -> (u16, Option<tokio::net::TcpSocket>) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_reuseaddr(true).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = socket.local_addr().unwrap().port();
    // Elsewhere a second socket cannot use the port.
    (port, cfg!(target_os = "linux").then_some(socket))
}

impl Site {
    fn new(uri: &str, folder: PathBuf, environment: &'static str) -> Self {
        fs::create_dir_all(&folder).unwrap();
        let (port, held) = held_port();
        let site = Self {
            folder,
            uri: uri.to_string(),
            environment,
            port,
            _held: held,
        };
        fs::write(
            site.folder.join(format!("{environment}.yaml")),
            site.config(),
        )
        .unwrap();
        site
    }

    fn config(&self) -> String {
        let format = if self.environment == "production" {
            "json"
        } else {
            "rails"
        };
        let kind = if self.uri.starts_with("sqlite") {
            "Sqlite"
        } else {
            "Postgres"
        };
        let (port, uri) = (self.port, &self.uri);
        format!(
            r#"
logger:
  enable: true
  pretty_backtrace: false
  level: debug
  format: {format}
  file_appender:
    enable: true
    non_blocking: false
    level: debug
    format: json
    rotation: never
    dir: logs
    filename_prefix: app
    max_log_files: 1
server:
  port: {port}
  binding: 127.0.0.1
  host: http://127.0.0.1
  hosts: ["*"]
auth:
  session:
    secret: {SESSION_SECRET}
workers:
  mode: BackgroundQueue
queue:
  kind: {kind}
  uri: "{uri}"
  poll_interval_sec: 1
  num_workers: 1
errors:
  sinks: [log, file]
database:
  uri: "{uri}"
  enable_logging: true
  connect_timeout: 5000
  idle_timeout: 5000
  min_connections: 1
  max_connections: 4
  auto_migrate: true
"#
        )
    }

    /// The app's command line in a process of its own.
    fn command(&self, key: &str, args: &[&str]) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(args)
            .current_dir(&self.folder)
            .env("REDACTION_APP", "1")
            .env("LOCO_ENV", self.environment)
            .env("LOCO_CONFIG_FOLDER", &self.folder)
            .env("LOCO_MASTER_KEY", key)
            .stdin(Stdio::null());
        command
    }

    /// Waits on another thread: the sites are checked at once in one task, and
    /// a connect in another would time out meanwhile.
    async fn run(&self, args: &[&str]) -> String {
        let mut command = self.command(KEY, args);
        let out = tokio::task::spawn_blocking(move || command.output())
            .await
            .unwrap()
            .expect("run the app");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{args:?} failed: {text}");
        text
    }

    async fn start(&self, key: &str) -> Server<'_> {
        let open = |name: &str| fs::File::create(self.folder.join(name)).unwrap();
        let child = self
            .command(key, &["start", "--server-and-worker"])
            .stdout(open("stdout.txt"))
            .stderr(open("stderr.txt"))
            .spawn()
            .expect("start the app");
        let mut server = Server { site: self, child };
        let deadline = Instant::now() + Duration::from_secs(30);
        while std::net::TcpStream::connect(("127.0.0.1", self.port)).is_err() {
            let exited = server.child.try_wait().unwrap();
            assert!(
                exited.is_none() && Instant::now() < deadline,
                "the app did not start:\n{}",
                server.printed()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        server
    }
}

struct Server<'a> {
    site: &'a Site,
    child: Child,
}

impl Server<'_> {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.site.port)
    }

    async fn post(&self, path: &str, body: serde_json::Value) -> (u16, String) {
        let sent = reqwest::Client::new()
            .post(self.url(path))
            .json(&body)
            .send();
        let response = sent.await.expect("a response");
        (response.status().as_u16(), response.text().await.unwrap())
    }

    async fn get(&self, path: &str) -> (u16, String) {
        let response = reqwest::get(self.url(path)).await.expect("a response");
        (response.status().as_u16(), response.text().await.unwrap())
    }

    /// Everything the process wrote so far: stdout, stderr, log files, reports.
    fn printed(&self) -> String {
        let mut all = String::new();
        let logs = fs::read_dir(self.site.folder.join("logs"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path());
        let named = ["stdout.txt", "stderr.txt", "reports.txt"].map(|n| self.site.folder.join(n));
        for path in named.into_iter().chain(logs) {
            if let Ok(text) = fs::read_to_string(&path) {
                writeln!(all, "=== {}\n{text}", path.display()).unwrap();
            }
        }
        all
    }
}

impl Drop for Server<'_> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn assert_hidden(what: &str, text: &str, secrets: &[&str]) {
    for secret in secrets {
        let lines: Vec<&str> = text.lines().filter(|l| l.contains(secret)).collect();
        assert!(
            lines.is_empty(),
            "{what} shows `{secret}`:\n{}",
            lines.join("\n")
        );
    }
}

fn assert_shown(what: &str, text: &str, values: &[&str]) {
    for value in values {
        assert!(
            text.contains(value),
            "{what} does not show `{value}`:\n{text}"
        );
    }
}

// ---------------------------------------------------------------- the test

const SECRETS: [&str; 12] = [
    "qz-diagnosis-untouched",
    "qz-diagnosis-first",
    "+4915550001",
    "qz-api-key",
    "qz-diagnosis-panic",
    "qz-letter-token",
    "qz-letter-password",
    "qz-panic-value",
    "qz-cast-value",
    "qz-cast-shown",
    "qz-cast-body",
    "qz-card-holder",
];

async fn secrets_stay_hidden(site: &Site) {
    let server = site.start(KEY).await;

    // The first request of the process names an encrypted column and runs no model code.
    let (status, _) = server
        .get("/passwords/first?diagnosis=qz-diagnosis-untouched&page=visible-page")
        .await;
    assert_eq!(status, 200);

    // The first use of the model is an insert.
    let (status, body) = server
        .post(
            "/patients",
            serde_json::json!({
                "name": "visible-name", "diagnosis": "qz-diagnosis-first",
                "phone": "+4915550001", "api_key": "qz-api-key",
            }),
        )
        .await;
    assert_eq!(status, 200, "{body}\n{}", server.printed());
    let (status, _) = server
        .post("/cards", serde_json::json!({ "holder": "qz-card-holder" }))
        .await;
    assert_eq!(status, 200);

    // A panic that prints its params, through a filtered and a plain `Debug`.
    let mut pages = String::new();
    let (status, body) = server
        .post(
            "/panic/filtered",
            serde_json::json!({
                "name": "visible-panic", "diagnosis": "qz-diagnosis-panic",
                "phone": null, "api_key": "qz-api-key",
            }),
        )
        .await;
    assert_eq!(status, 500);
    pages += &body;
    let letter = serde_json::json!({
        "name": "visible-letter", "token": "qz-letter-token",
        "to": [{ "password": "qz-letter-password" }],
    });
    let (status, body) = server.post("/panic/plain", letter.clone()).await;
    assert_eq!(status, 500);
    pages += &body;

    // A panic that prints the value of a filtered param without its name.
    let (status, body) = server.get("/panic/value?secret=qz-panic-value").await;
    assert_eq!(status, 500);
    pages += &body;

    // A database error that quotes the bound value.
    let (status, body) = server.get("/cast?secret=qz-cast-value").await;
    assert_eq!(status, 500, "{}", server.printed());
    pages += &body;

    // The message itself, before any log filter has seen it.
    let (status, body) = server.get("/cast/shown?secret=qz-cast-shown").await;
    assert_eq!(status, 200, "{body}");
    pages += &body;

    // The same in a body that is already on its way.
    let cut = reqwest::get(server.url("/cast/body?secret=qz-cast-body")).await;
    let cut = cut.expect("a response");
    assert_eq!(cut.status().as_u16(), 200);
    assert!(cut.text().await.is_err());

    // The same token in a routed path and in one no route takes.
    server.get("/passwords/qz-routed-token").await;
    let (status, _) = server.get("/passwords/visible-unrouted/nope").await;
    assert_eq!(status, 404);

    // Two failing jobs, and what the command line says about them.
    let (status, body) = server.post("/letters", letter).await;
    assert_eq!(status, 200, "{body}\n{}", server.printed());
    let deadline = Instant::now() + Duration::from_secs(30);
    let list = loop {
        let list = site.run(&["jobs", "list", "--json"]).await;
        if list.matches("\"failed\"").count() >= 2 {
            break list;
        }
        assert!(Instant::now() < deadline, "the jobs did not fail: {list}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let mut commands = site.run(&["jobs", "list"]).await;
    let start = list.find('{').expect("a JSON object");
    let parsed: serde_json::Value =
        serde_json::from_str(list[start..].lines().next().unwrap()).expect("one JSON object");
    commands += &list;
    let jobs = parsed["jobs"].as_array().expect("the jobs");
    assert_eq!(jobs.len(), 2, "{list}");
    for job in jobs {
        let id = job["id"].as_str().expect("a job id");
        commands += &site.run(&["jobs", "show", id]).await;
        commands += &site.run(&["jobs", "show", id, "--json"]).await;
    }

    let printed = server.printed();
    drop(server);
    assert_hidden("the process", &printed, &SECRETS);
    assert_hidden("the process", &printed, &["qz-routed-token"]);
    assert_hidden("a response", &pages, &SECRETS);
    assert_hidden("cargo loco jobs", &commands, &SECRETS);

    // Values that are not filtered stay, so the errors remain useful.
    assert_shown(
        "the process",
        &printed,
        &[
            "visible-name",
            "visible-page",
            "visible-panic",
            "visible-letter",
            "response failed",
            "cut off: ",
            "/passwords/visible-unrouted/nope",
        ],
    );
    assert_shown(
        "cargo loco jobs",
        &commands,
        &["visible-letter", "cannot send", "cannot process"],
    );
    if site.uri.starts_with("postgres") {
        assert_shown(
            "the process",
            &printed,
            &["invalid input syntax for type bigint"],
        );
    }
    assert!(
        !printed.contains("do not decrypt"),
        "the right key is reported as wrong"
    );
}

/// The stored rows were written with [`KEY`].
async fn a_wrong_key_is_reported_at_boot(site: &Site) {
    let server = site.start(OTHER_KEY).await;
    let printed = fs::read_to_string(site.folder.join("stdout.txt")).unwrap();
    drop(server);
    let report = printed
        .lines()
        .find(|line| line.contains("do not decrypt"))
        .unwrap_or_else(|| panic!("no report of the wrong key:\n{printed}"));
    assert_shown("the report", report, &["cards", "holder"]);
}

async fn check(uri: &str, folder: &FsPath, environment: &'static str) {
    let site = Site::new(uri, folder.join(environment), environment);
    secrets_stay_hidden(&site).await;
    a_wrong_key_is_reported_at_boot(&site).await;
}

async fn on_postgres(folder: &FsPath, environment: &'static str) {
    let Ok(base) = std::env::var("ORM_PG_URL") else {
        eprintln!("skipping PostgreSQL: ORM_PG_URL is not set");
        return;
    };
    let (server, _) = base.rsplit_once('/').expect("ORM_PG_URL has a database");
    let name = format!("redaction_{}_{environment}", std::process::id());
    let uri = format!("{server}/{name}");
    loco_rs::db::create(&uri).await.expect("create a database");
    check(&uri, folder, environment).await;
    let admin = loco_rs::orm::Db::connect(&format!("{server}/postgres"))
        .await
        .expect("connect");
    let sql = format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)");
    loco_rs::orm::raw::execute(&sql)
        .run()
        .on(&admin)
        .await
        .expect("drop the database");
}

#[tokio::main]
async fn main() {
    if std::env::var_os("REDACTION_APP").is_some() {
        loco_rs::cli::main::<App>().await.expect("the command");
        return;
    }
    let folder = std::env::temp_dir().join(format!("loco-redaction-{}", std::process::id()));
    let (sqlite, postgres) = (folder.join("sqlite"), folder.join("postgres"));
    let uri = |environment: &str| {
        format!(
            "sqlite://{}/{environment}.db?mode=rwc",
            sqlite.join(environment).display()
        )
    };
    let (development, production) = (uri("development"), uri("production"));
    tokio::join!(
        check(&development, &sqlite, "development"),
        check(&production, &sqlite, "production"),
        on_postgres(&postgres, "development"),
        on_postgres(&postgres, "production"),
    );
    fs::remove_dir_all(&folder).expect("remove the folder");
    println!("redaction: ok");
}

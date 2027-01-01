//! Sessions over an in-memory SQLite database and, with `ORM_PG_URL` set,
//! PostgreSQL.

use loco_orm::{
    console::{self},
    prelude::*,
};
use serde_json::{json, Value};

use super::{
    console_mode, on_console_thread,
    repl::{read_lines, End, Input},
    session::{Prepared, Session},
    Mode,
};
use crate::{
    app::{AppContext, Hooks},
    cli::output::{CliError, ExitCode},
    controller::RouteSet,
    describe::Models,
    environment::Environment,
    tests_cfg::app::get_app_context,
};

#[model]
pub struct ConsolePost {
    pub id: Id<ConsolePost>,
    pub title: String,
}

#[scopes]
impl ConsolePost {
    #[scope]
    pub fn titled(q: Query<Self>) -> Query<Self> {
        q.filter(Self::title.ne(""))
    }
}

#[console]
impl ConsolePost {
    #[console]
    pub fn shout(&self) -> String {
        self.title.to_uppercase()
    }

    pub fn whisper(&self) -> String {
        self.title.to_lowercase()
    }
}

mod handlers {
    use loco_orm::prelude::*;
    use serde_json::Value;

    use super::ConsolePost;

    pub async fn show(axum::extract::Path(id): axum::extract::Path<i64>) -> crate::Result<String> {
        Ok(ConsolePost::find(id).await?.title)
    }

    pub async fn create(body: axum::Json<Value>) -> crate::Result<String> {
        let title = body["title"].as_str().unwrap_or_default().to_string();
        let post = ConsolePost::new().set(ConsolePost::title, title);
        Ok(post.create().await?.title)
    }

    /// Uses everything of `ctx` that a read should leave alone.
    pub async fn report(
        axum::extract::State(ctx): axum::extract::State<crate::app::AppContext>,
        axum::extract::Path(what): axum::extract::Path<String>,
    ) -> crate::Result<String> {
        use crate::jobs::Job;
        let path = std::path::Path::new("kept.txt");
        match what.as_str() {
            "mail" => {
                ctx.mailer
                    .mail(&crate::mailer::Email {
                        to: "ann@example.com".to_string(),
                        ..Default::default()
                    })
                    .await?;
            }
            "job" => {
                super::NoteJob::perform_later(&ctx, &crate::jobs::Json(1)).await?;
            }
            "store" => ctx.storage.upload(path, &"new".into()).await?,
            "unstore" => ctx.storage.delete(path).await?,
            "cache" => ctx.cache.insert("kept", &"new").await?,
            "uncache" => {
                ctx.cache.remove("kept").await?;
            }
            _ => {
                let stored: String = ctx.storage.download(path).await?;
                let cached = ctx.cache.get::<String>("kept").await?;
                return Ok(format!("{stored} {}", cached.unwrap_or_default()));
            }
        }
        Ok("done".to_string())
    }

    async fn add(title: &str) -> crate::Result<()> {
        let post = ConsolePost::new().set(ConsolePost::title, title.to_string());
        post.create().await?;
        Ok(())
    }

    /// Reaches the database each way a handler can, and commits a row there.
    pub async fn way(
        axum::extract::State(ctx): axum::extract::State<crate::app::AppContext>,
        axum::extract::Path(way): axum::extract::Path<String>,
    ) -> crate::Result<String> {
        use crate::jobs::Job;
        let insert = "INSERT INTO console_posts (title) VALUES ('w')";
        match way.as_str() {
            "begin" => {
                let tx = ctx.db.begin().await?;
                raw::execute(insert).run().on(&tx).await?;
                tx.commit().await?;
            }
            "nested" => {
                let tx = ctx.db.begin().await?;
                let inner = tx.begin_savepoint().await?;
                raw::execute(insert).run().on(&inner).await?;
                inner.commit().await?;
                tx.commit().await?;
            }
            "transaction" => {
                ctx.db
                    .transaction(async |tx| raw::execute(insert).run().on(tx).await)
                    .await?;
            }
            "free" => loco_orm::transaction(async |_| add("w").await).await?,
            "scope" => ctx.db.scope(add("w")).await?,
            "named" => {
                raw::execute(insert).run().on(&ctx.db).await?;
            }
            "acquire" => {
                let conn = ctx.db.acquire().await?;
                raw::execute(insert).run().on(&conn).await?;
            }
            "stream" => {
                let mut rows = ConsolePost::query().stream().on(&ctx.db).await?;
                while rows.next().await?.is_some() {}
                add("w").await?;
            }
            "job" => {
                super::PostJob::perform_later(&ctx, &crate::jobs::Json(1)).await?;
            }
            _ => return Err(crate::Error::NotFound),
        }
        Ok("done".to_string())
    }

    /// Writes to a database besides the app's own, which the app opened as `multi_db` does.
    pub async fn other(
        axum::Extension(others): axum::Extension<crate::db::MultiDb>,
        axum::extract::Path(way): axum::extract::Path<String>,
    ) -> crate::Result<String> {
        let other = others.get("other")?;
        let insert = "INSERT INTO console_posts (title) VALUES ('w')";
        match way.as_str() {
            "count" => {}
            "swallowed" => {
                let _ = raw::execute(insert).run().on(other).await;
            }
            "transaction" => {
                other
                    .transaction(async |tx| raw::execute(insert).run().on(tx).await)
                    .await?;
            }
            _ => other.scope(add("w")).await?,
        }
        Ok(ConsolePost::count().on(other).await?.to_string())
    }

    pub async fn sign_in(
        session: crate::auth::session::Session,
    ) -> impl axum::response::IntoResponse {
        (session.renew().set_user_id("7"), "in")
    }

    pub async fn me(session: crate::auth::session::Session) -> String {
        session.user_id().unwrap_or_default()
    }

    pub async fn login() -> ([(&'static str, &'static str); 1], &'static str) {
        ([("set-cookie", "sid=abc; HttpOnly; Path=/")], "in")
    }

    pub async fn whoami(headers: axum::http::HeaderMap) -> String {
        let read = |name: &str| {
            let value = headers.get(name).and_then(|v| v.to_str().ok());
            value.unwrap_or("-").to_string()
        };
        format!("{} {}", read("cookie"), read("x-token"))
    }
}

struct NoteJob;

impl crate::jobs::Job for NoteJob {
    type Args = crate::jobs::Json<i64>;

    async fn perform(ctx: &AppContext, _: Self::Args) -> crate::Result<()> {
        ctx.cache.insert("job", &"ran").await?;
        Ok(())
    }
}

struct PostJob;

impl crate::jobs::Job for PostJob {
    type Args = crate::jobs::Json<i64>;

    async fn perform(ctx: &AppContext, _: Self::Args) -> crate::Result<()> {
        let tx = ctx.db.begin().await?;
        let insert = raw::execute("INSERT INTO console_posts (title) VALUES ('w')");
        insert.run().on(&tx).await?;
        Ok(tx.commit().await?)
    }
}

struct App;

#[async_trait::async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        "console_test"
    }

    fn routes(routes: &mut RouteSet) {
        routes.get("/posts/{id}", handlers::show);
        routes.post("/posts", handlers::create);
        routes.get("/report/{what}", handlers::report);
        routes.get("/way/{way}", handlers::way);
        routes.get("/other/{way}", handlers::other);
        routes.get("/sign_in", handlers::sign_in);
        routes.get("/me", handlers::me);
        routes.get("/login", handlers::login);
        routes.get("/whoami", handlers::whoami);
    }

    fn models(models: &mut Models) {
        models.register::<ConsolePost>();
    }

    fn initializers(
        ctx: &AppContext,
    ) -> impl Future<Output = crate::Result<Vec<Box<dyn crate::app::Initializer>>>> + Send {
        let configured = ctx.config.initializers.is_some();
        std::future::ready(Ok(configured
            .then(|| Box::new(crate::initializers::multi_db::MultiDbInitializer) as _)
            .into_iter()
            .collect()))
    }

    fn migrations() -> loco_orm::migrate::Migrations {
        loco_orm::migrate::Migrations::default()
    }
}

async fn context(db: Db) -> AppContext {
    let mut ctx = get_app_context().await;
    ctx.db = db;
    let id = match ctx.db.dialect() {
        loco_orm::Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY",
    };
    for sql in [
        "DROP TABLE IF EXISTS console_posts".to_string(),
        format!("CREATE TABLE console_posts (id {id}, title text NOT NULL)"),
        "INSERT INTO console_posts (title) VALUES ('first')".to_string(),
    ] {
        raw::execute(&sql).run().on(&ctx.db).await.expect("schema");
    }
    ctx
}

/// The databases a test runs on. PostgreSQL gets a schema per test.
async fn databases(test: &str) -> Vec<AppContext> {
    let mut all = vec![context(Db::connect("sqlite::memory:").await.expect("sqlite")).await];
    if cfg!(feature = "postgres")
        && let Ok(url) = std::env::var("ORM_PG_URL")
    {
        let schema = format!("console_{test}");
        let admin = Db::connect(&url).await.expect("postgres");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.expect("schema");
        }
        let url = format!("{url}?options=-csearch_path%3D{schema}");
        all.push(context(Db::connect(&url).await.expect("postgres")).await);
    }
    all
}

#[test]
fn routes_are_described_with_their_action() {
    let app = crate::describe::describe::<App>();
    let show = app.routes.iter().find(|r| r.path == "/posts/{id}").unwrap();
    assert_eq!(show.method, "GET");
    assert_eq!(show.to.as_deref(), Some("handlers#show"));
    assert!(show.handler.unwrap().ends_with("handlers::show"));
    assert!(app.routes.iter().any(|r| r.path == "/_ping"));
}

/// Runs `f` with a session of `ctx` on the console's thread.
async fn with_session<T: Send + 'static>(
    ctx: &AppContext,
    mode: Mode,
    f: impl FnOnce(&mut Session) -> T + Send + 'static,
) -> T {
    let prepared = Prepared::new(ctx.clone(), mode).await.expect("prepares");
    on_console_thread(move || {
        let mut session = prepared.session(crate::app::object::hooks_of::<App>());
        let out = f(&mut session);
        session.close();
        out
    })
    .await
    .expect("runs")
}

fn eval(session: &mut Session, source: &str) -> Result<Value, String> {
    let done = session.eval(source, console::json);
    done.value.map_err(|e| e.to_string())
}

fn posts(session: &mut Session) -> i64 {
    eval(session, "ConsolePost::count()")
        .unwrap()
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn a_line_gives_its_value_its_sql_and_its_time() {
    for ctx in databases("value").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            let done = s.eval("ConsolePost::count()", console::json);
            assert_eq!(done.value.unwrap(), json!(1));
            assert_eq!(done.sql.len(), 1, "{:?}", done.sql);
            assert!(done.sql[0].sql.contains("COUNT(*)"), "{:?}", done.sql);
            assert_eq!(
                eval(s, "ConsolePost::all()").unwrap(),
                json!([{"id": 1, "title": "first"}])
            );
        })
        .await;
    }
}

#[tokio::test]
async fn variables_functions_and_the_last_value_live_on() {
    for ctx in databases("variables").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            eval(s, "let posts = ConsolePost::all();").unwrap();
            eval(s, "fn twice(x) { x * 2 }").unwrap();
            assert_eq!(eval(s, "twice(posts.len())").unwrap(), json!(2));
            assert_eq!(eval(s, "last + 1").unwrap(), json!(3));
            assert_eq!(eval(s, "posts[0].title").unwrap(), json!("first"));
        })
        .await;
    }
}

#[tokio::test]
async fn scopes_queries_and_marked_methods_are_callable() {
    for ctx in databases("scopes").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            assert_eq!(eval(s, "ConsolePost::titled().count()").unwrap(), json!(1));
            assert_eq!(
                eval(s, "ConsolePost::titled().limit(1)").unwrap(),
                json!([{"id": 1, "title": "first"}])
            );
            assert_eq!(
                eval(s, "ConsolePost::find(1).title").unwrap(),
                json!("first")
            );
            assert_eq!(
                eval(s, "ConsolePost::first().shout()").unwrap(),
                json!("FIRST")
            );
            let e = s.eval("ConsolePost::first().whisper()", console::json);
            let shown = super::message(&e.value.unwrap_err());
            assert!(shown.contains("mark it #[console]"), "{shown}");
            assert!(!shown.contains("sql("), "{shown}");
            let e = s.eval("ConsolePost::titled().grouped()", console::json);
            let shown = super::message(&e.value.unwrap_err());
            assert!(
                shown.contains("mark it #[console], or ask with sql("),
                "{shown}"
            );
        })
        .await;
    }
}

#[tokio::test]
async fn sql_gives_rows_or_a_count() {
    for ctx in databases("sql").await {
        let postgres = ctx.db.dialect() == loco_orm::Dialect::Postgres;
        with_session(&ctx, Mode::ReadWrite, move |s| {
            assert_eq!(
                eval(s, r#"sql("SELECT id, title FROM console_posts")"#).unwrap(),
                json!([{"id": 1, "title": "first"}])
            );
            assert_eq!(
                eval(s, r#"sql("UPDATE console_posts SET title = 'x'")"#).unwrap(),
                json!(1)
            );
            if postgres {
                let text = "SELECT true AS b, 1.50::numeric AS n, \
                     '2026-01-02 03:04:05+00'::timestamptz AS t, NULL::boolean AS z";
                assert_eq!(
                    eval(s, &format!(r#"sql("{text}")"#)).unwrap(),
                    json!([{"b": "true", "n": "1.50", "t": "2026-01-02 03:04:05+00", "z": null}])
                );
            }
            // Not the count of the statement before it.
            assert_eq!(
                eval(s, r#"sql("CREATE TABLE console_extra (id INTEGER)")"#).unwrap(),
                json!(0)
            );
        })
        .await;
    }
}

#[tokio::test]
async fn a_failed_line_reports_and_the_next_one_runs() {
    for ctx in databases("failed").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            assert!(eval(s, r#"sql("SELECT * FROM missing")"#).is_err());
            assert!(eval(s, "ConsolePost::nope()").is_err());
            let unlisted = s.eval("Tag::count()", console::json).value.unwrap_err();
            let hint = super::hint(&unlisted).unwrap();
            assert!(hint.contains("models.register::<Tag>()"), "{hint}");
            assert_eq!(posts(s), 1);
        })
        .await;
    }
}

#[tokio::test]
async fn app_answers_requests_and_keeps_cookies() {
    for ctx in databases("app").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            assert_eq!(
                eval(s, r#"app.get("/posts/1").status"#).unwrap(),
                json!(200)
            );
            assert_eq!(
                eval(s, r#"app.get("/posts/1").body"#).unwrap(),
                json!("first")
            );
            assert_eq!(
                eval(s, r#"app.get("/posts/9").status"#).unwrap(),
                json!(404)
            );
            assert_eq!(
                eval(s, r#"app.post("/posts", #{title: "second"}).body"#).unwrap(),
                json!("second")
            );
            assert_eq!(posts(s), 2);
            eval(s, r#"app.get("/login")"#).unwrap();
            assert_eq!(
                eval(s, r#"app.get("/whoami", #{"x-token": "t"}).body"#).unwrap(),
                json!("sid=abc t")
            );
        })
        .await;
    }
}

/// Makes `ctx` that of a production app which starts.
fn in_production(ctx: &mut AppContext) {
    ctx.environment = Environment::Production;
    ctx.config.server.host = "https://shop.example.com".to_string();
    let auth = ctx.config.auth.get_or_insert_with(Default::default);
    auth.jwt = None;
    auth.session.get_or_insert_with(Default::default).secret =
        Some("kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO".to_string());
}

/// The host a production app answers for is the one the console asks for.
#[tokio::test]
async fn app_asks_for_a_host_the_app_answers_for() {
    let hosts = |list: &[&str]| Some(list.iter().map(ToString::to_string).collect::<Vec<_>>());
    for (host, hosts) in [
        ("https://shop.example.com", None),
        ("https://shop.example.com:8443", None),
        ("http://localhost:5150", hosts(&["shop.example.com:8443"])),
        (
            "http://localhost:5150",
            hosts(&["10.0.0.0/8", ".example.com"]),
        ),
        ("https://shop.example.com", hosts(&["api.example.com"])),
        ("https://shop.example.com", hosts(&["*"])),
    ] {
        for mut ctx in databases("hosts").await {
            in_production(&mut ctx);
            ctx.config.server.host = host.to_string();
            ctx.config.server.hosts.clone_from(&hosts);
            let status = with_session(&ctx, Mode::ReadOnly, |s| {
                eval(s, r#"app.get("/posts/1").status"#).unwrap()
            })
            .await;
            assert_eq!(status, json!(200), "{host} {hosts:?}");
        }
    }
}

/// A database besides the app's own is held like the app's.
#[tokio::test]
async fn a_second_database_is_protected_too() {
    let folder = tree_fs::TreeBuilder::default().create().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        folder.root.join("other.sqlite").display()
    );
    let other = Db::connect(&url).await.unwrap();
    let schema = "CREATE TABLE console_posts (id integer PRIMARY KEY, title text NOT NULL)";
    raw::execute(schema).run().on(&other).await.unwrap();
    let config = json!({ "other": {
        "uri": url, "enable_logging": false, "connect_timeout": 1000, "idle_timeout": 1000,
        "min_connections": 1, "max_connections": 2,
    }});
    for mut ctx in databases("second").await {
        ctx.config.initializers = Some([("multi_db".to_string(), config.clone())].into());
        for production in [false, true] {
            if production {
                in_production(&mut ctx);
            }
            for way in ["scope", "transaction", "swallowed"] {
                let get = format!(r#"app.get("/other/{way}").body"#);
                let sandboxed = get.clone();
                with_session(&ctx, Mode::ReadOnly, move |s| {
                    let count = r#"app.get("/other/count").body"#;
                    assert_eq!(eval(s, count).unwrap(), json!("0"));
                    let done = s.eval(&get, console::json);
                    assert!(!done.refusals.is_empty(), "{get} {:?}", done.value);
                    assert!(s.refused(), "{get}");
                })
                .await;
                with_session(&ctx, Mode::Sandbox, move |s| {
                    assert_eq!(eval(s, &sandboxed).unwrap(), json!("1"));
                })
                .await;
                assert_eq!(ConsolePost::count().on(&other).await.unwrap(), 0, "{way}");
            }
        }
        // Nothing holds a session that writes.
        with_session(&ctx, Mode::ReadWrite, |s| {
            assert_eq!(
                eval(s, r#"app.get("/other/scope").body"#).unwrap(),
                json!("1")
            );
        })
        .await;
        assert_eq!(
            ConsolePost::filter(ConsolePost::title.eq("w"))
                .delete_all()
                .on(&other)
                .await
                .unwrap(),
            1
        );
    }
}

#[tokio::test]
async fn a_sandbox_rolls_back_on_exit() {
    for ctx in databases("sandbox").await {
        with_session(&ctx, Mode::Sandbox, |s| {
            eval(s, r#"ConsolePost::create(#{title: "a"})"#).unwrap();
            eval(s, r#"app.post("/posts", #{title: "b"})"#).unwrap();
            assert_eq!(posts(s), 3);
            // A failed statement undoes its own line, not the session.
            assert!(eval(
                s,
                r#"ConsolePost::create(#{title: "c"}); sql("SELECT * FROM missing")"#
            )
            .is_err());
            assert_eq!(posts(s), 3);
            let ended = eval(s, r#"sql("COMMIT")"#).unwrap_err();
            assert!(ended.contains("one transaction"), "{ended}");
        })
        .await;
        with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
    }
}

#[tokio::test]
async fn a_read_only_session_refuses_every_write() {
    for ctx in databases("read_only").await {
        with_session(&ctx, Mode::ReadOnly, |s| {
            for write in [
                r#"ConsolePost::create(#{title: "a"})"#,
                r#"sql("INSERT INTO console_posts (title) VALUES ('a')")"#,
            ] {
                let e = eval(s, write).unwrap_err();
                assert!(super::session::is_write_refusal(&e), "{e}");
            }
            assert_ne!(
                eval(s, r#"app.post("/posts", #{title: "b"}).status"#).unwrap(),
                json!(200)
            );
            assert_eq!(posts(s), 1);
        })
        .await;
        // The connection takes writes again once the session is closed.
        with_session(&ctx, Mode::ReadWrite, |s| {
            eval(s, r#"ConsolePost::create(#{title: "a"})"#).unwrap();
            assert_eq!(posts(s), 2);
        })
        .await;
    }
}

/// Text in front of a statement does not change what the statement is.
#[tokio::test]
async fn a_disguised_statement_is_refused_too() {
    for ctx in databases("disguised").await {
        for mode in [Mode::ReadOnly, Mode::Sandbox] {
            with_session(&ctx, mode, |s| {
                for end in [
                    "/* a /* b */ */ COMMIT",
                    "/* a /* b */ COMMIT; --*/",
                    "\u{feff}COMMIT",
                    "SELECT 1; COMMIT",
                ] {
                    let line = format!("sql({})", json!(end));
                    let done = s.eval(&line, console::json);
                    assert!(done.value.is_err(), "{end:?}");
                    let write = r#"sql("INSERT INTO console_posts (title) VALUES ('a')")"#;
                    let _ = eval(s, write);
                }
                assert!(s.refused());
                assert_eq!(s.protection_lost(), None);
            })
            .await;
        }
        with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
    }
}

#[tokio::test]
async fn a_function_that_acts_outside_the_transaction_is_refused() {
    for ctx in databases("functions").await {
        let calls: &[&str] = match ctx.db.dialect() {
            loco_orm::Dialect::Postgres => &[
                "SELECT pg_advisory_lock(1)",
                "SELECT pg_notify('a', 'b')",
                "SELECT nextval('console_posts_id_seq')",
                "SELECT set_config('transaction_read_only', 'off', false)",
                "COPY console_posts TO '/tmp/console_posts'",
            ],
            _ => &["ATTACH 'other.sqlite' AS other", "PRAGMA query_only = 0"],
        };
        with_session(&ctx, Mode::ReadOnly, move |s| {
            for call in calls {
                let done = s.eval(&format!("sql({})", json!(call)), console::json);
                assert!(done.value.is_err(), "{call}");
                assert!(!done.refusals.is_empty(), "{call}");
            }
        })
        .await;
    }
}

#[tokio::test]
async fn only_reading_requests_are_sent() {
    for mut ctx in databases("requests").await {
        for (mode, environment) in [
            (Mode::ReadOnly, Environment::Test),
            (Mode::Sandbox, Environment::Production),
        ] {
            ctx.environment = environment;
            // Production serves nothing with an unsafe config.
            ctx.config.server.hosts = Some(vec!["*".to_string()]);
            ctx.config.auth = Some(crate::config::Auth {
                session: Some(crate::config::SessionConfig {
                    secret: Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822c".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            });
            with_session(&ctx, mode, |s| {
                for send in [
                    r#"app.post("/posts", #{title: "b"})"#,
                    r#"app.put("/posts/1", #{title: "b"})"#,
                    r#"app.patch("/posts/1", #{title: "b"})"#,
                    r#"app.delete("/posts/1")"#,
                ] {
                    let done = s.eval(&format!("{send}.status"), console::json);
                    assert_eq!(done.value.unwrap(), json!(403), "{send}");
                    assert_eq!(done.refusals.len(), 1, "{send}: {:?}", done.refusals);
                }
                assert_eq!(
                    eval(s, r#"app.get("/posts/1").body"#).unwrap(),
                    json!("first")
                );
                assert_eq!(posts(s), 1);
            })
            .await;
        }
    }
}

#[tokio::test]
async fn a_get_leaves_mail_jobs_files_and_the_cache_alone() {
    for mut ctx in databases("contained").await {
        ctx.mailer = crate::mailer::EmailSender::stub();
        let path = std::path::Path::new("kept.txt");
        ctx.storage.upload(path, &"old".into()).await.unwrap();
        ctx.cache.insert("kept", &"old").await.unwrap();
        with_session(&ctx, Mode::ReadOnly, |s| {
            // The handler was told that the mail is sent.
            let done = s.eval(r#"app.get("/report/mail").status"#, console::json);
            assert_eq!(
                done.held_mail.as_deref(),
                Some("the session is read-only: 1 mail was not sent")
            );
            assert_eq!(s.eval("1", console::json).held_mail, None);
            let mut get = |what: &str| {
                let line = format!(r#"app.get("/report/{what}")"#);
                let status = s.eval(&format!("{line}.status"), console::json);
                (status.value.unwrap(), status.refusals)
            };
            assert_eq!(get("mail"), (json!(200), vec![]));
            assert_eq!(get("read"), (json!(200), vec![]));
            for what in ["job", "store", "unstore", "cache", "uncache"] {
                let (status, refusals) = get(what);
                assert_eq!(status, json!(500), "{what}");
                assert!(!refusals.is_empty(), "{what}");
            }
            assert_eq!(
                eval(s, r#"app.get("/report/read").body"#).unwrap(),
                json!("old old")
            );
        })
        .await;
        assert_eq!(ctx.mailer.deliveries().count, 0);
        assert_eq!(ctx.cache.get::<String>("job").await.unwrap(), None);
        assert_eq!(
            ctx.cache.get::<String>("kept").await.unwrap().as_deref(),
            Some("old")
        );
    }
}

const WAYS: [&str; 7] = [
    "begin",
    "nested",
    "transaction",
    "free",
    "scope",
    "named",
    "stream",
];

/// A handler that opens a transaction of its own is in the session's too, and
/// does not wait for the connection the session holds.
#[tokio::test]
async fn a_sandbox_holds_whatever_way_a_handler_writes() {
    for ctx in databases("ways").await {
        with_session(&ctx, Mode::Sandbox, |s| {
            for (at, way) in WAYS.into_iter().enumerate() {
                let started = std::time::Instant::now();
                let got = eval(s, &format!(r#"app.get("/way/{way}").body"#));
                assert_eq!(got, Ok(json!("done")), "{way}");
                assert!(started.elapsed().as_secs() < 3, "{way} waited");
                assert_eq!(posts(s), 2 + i64::try_from(at).unwrap(), "{way}");
            }
            // A connection of its own cannot be in the transaction, so there is none.
            let done = s.eval(r#"app.get("/way/acquire").status"#, console::json);
            assert_eq!(done.value.unwrap(), json!(500));
            assert!(!done.refusals.is_empty(), "acquire gives no reason");
        })
        .await;
        with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
    }
}

/// The handler answers 500; the reason is with the line, and is what `eval`
/// fails with.
#[tokio::test]
async fn read_only_refuses_whatever_way_a_handler_writes_and_says_why() {
    for ctx in databases("ways_refused").await {
        with_session(&ctx, Mode::ReadOnly, |s| {
            for way in WAYS.into_iter().chain(["acquire"]) {
                let line = format!(r#"app.get("/way/{way}").status"#);
                let done = s.eval(&line, console::json);
                assert_eq!(done.value.unwrap(), json!(500), "{way}");
                assert!(!done.refusals.is_empty(), "{way} gives no reason");
                let mut input = Input::Pipe(Box::new(std::io::Cursor::new(line)));
                let mut out = Vec::new();
                read_lines(s, &mut input, "> ", None, None, &mut |_| Ok(()), &mut out).unwrap();
                let out = String::from_utf8(out).unwrap();
                assert!(out.contains("refused: "), "{way}: {out}");
                assert_eq!(posts(s), 1, "{way}");
            }
        })
        .await;
        let source = r#"app.get("/way/begin").status"#.to_string();
        let format = crate::cli::output::OutputFormat::Json;
        let error = super::eval(
            crate::app::object::hooks_of::<App>(),
            ctx.clone(),
            source,
            Mode::ReadOnly,
            None,
            format,
        )
        .await
        .err()
        .expect("refused");
        assert_eq!(error.exit, ExitCode::NeedsConfirmation);
        assert!(error.message.contains("INSERT"), "{}", error.message);
        with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
    }
}

/// A job that runs in the app's process runs in the sandbox's transaction; one
/// for a queue is held.
#[tokio::test]
async fn a_job_of_a_sandbox_stays_inside_it() {
    use crate::config::WorkerMode;
    for mut ctx in databases("jobs").await {
        for (mode, rows) in [
            (WorkerMode::BackgroundAsync, 2),
            (WorkerMode::ForegroundBlocking, 2),
            (WorkerMode::BackgroundQueue, 1),
        ] {
            ctx.config.workers.mode = mode;
            with_session(&ctx, Mode::Sandbox, move |s| {
                let got = eval(s, r#"app.get("/way/job").body"#);
                assert_eq!(got, Ok(json!("done")));
                assert_eq!(posts(s), rows);
            })
            .await;
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
        }
        ctx.config.workers.mode = WorkerMode::BackgroundAsync;
        with_session(&ctx, Mode::ReadOnly, |s| {
            let done = s.eval(r#"app.get("/way/job").status"#, console::json);
            assert_eq!(done.value.unwrap(), json!(500));
            assert!(!done.refusals.is_empty());
        })
        .await;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
    }
}

/// The database session store opens transactions of its own.
#[tokio::test]
async fn signing_in_works_with_the_database_session_store() {
    use crate::config::{Auth, SessionConfig, SessionStoreKind};
    for mut ctx in databases("sign_in").await {
        ctx.config.auth = Some(Auth {
            session: Some(SessionConfig {
                secret: Some("a-secret-of-the-console-tests-long-enough".to_string()),
                store: SessionStoreKind::Database,
                ..Default::default()
            }),
            ..Default::default()
        });
        for mode in [Mode::Sandbox, Mode::ReadWrite] {
            // Each session has a process of its own, so nothing is built yet.
            ctx.shared_store = std::sync::Arc::default();
            with_session(&ctx, mode, move |s| {
                let got = eval(s, r#"app.get("/sign_in").body"#);
                assert_eq!(got, Ok(json!("in")), "{mode:?}");
                assert_eq!(eval(s, r#"app.get("/me").body"#), Ok(json!("7")));
                let rows = eval(s, r#"sql("SELECT count(*) AS n FROM loco_sessions")[0].n"#);
                assert_eq!(rows, Ok(json!(1)), "{mode:?}");
            })
            .await;
            let kept = raw::select_all("SELECT id_hash FROM loco_sessions");
            let kept = kept.run().on(&ctx.db).await;
            assert_eq!(kept.is_ok(), mode == Mode::ReadWrite, "{mode:?}");
        }
    }
}

/// The database cache writes on the session's connection as well.
#[tokio::test]
async fn a_sandbox_holds_the_database_cache() {
    for mut ctx in databases("db_cache").await {
        let prepared = |ctx: &AppContext| {
            crate::cache::drivers::db::new(&crate::config::DatabaseCacheConfig::default(), &ctx.db)
        };
        ctx.cache = prepared(&ctx).into();
        ctx.cache.insert("kept", &"old").await.unwrap();
        // As at boot: the cache is built over the pinned database.
        let outside = ctx.clone();
        ctx.db = ctx
            .db
            .pinned_protected(loco_orm::Protection::Sandbox)
            .await
            .unwrap();
        let cache = prepared(&ctx);
        cache.insert("kept", &"new").await.unwrap();
        assert_eq!(
            cache.get::<String>("kept").await.unwrap().as_deref(),
            Some("new")
        );
        ctx.db.unpin().await.unwrap();
        let after = prepared(&outside).get::<String>("kept").await.unwrap();
        assert_eq!(after.as_deref(), Some("old"));
    }
}

/// Ctrl-C ends the line, not the session: its variables and connection live on.
#[tokio::test]
async fn an_interrupt_stops_the_line_and_keeps_the_session() {
    for ctx in databases("interrupt").await {
        let slow = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT 1 FROM n) \
                    SELECT count(*) AS s FROM n";
        for mode in [Mode::ReadWrite, Mode::Sandbox, Mode::ReadOnly] {
            let query = format!(r#"sql("{slow}")"#);
            with_session(&ctx, mode, move |s| {
                let interrupt = s.interruptible().unwrap();
                eval(s, "let keep = 41;").unwrap();
                if mode == Mode::Sandbox {
                    eval(s, r#"ConsolePost::create(#{title: "kept"})"#).unwrap();
                }
                let rows = posts(s);
                for (line, after) in [
                    (query.clone(), 300),
                    (format!("try {{ {query} }} catch {{ 1 }}"), 300),
                    // Short, as a script may only take so many steps.
                    ("loop {}".to_string(), 30),
                ] {
                    let interrupt = interrupt.clone();
                    let presses = std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(after));
                        interrupt.set();
                    });
                    let started = std::time::Instant::now();
                    let error = s.eval(&line, console::json).value.unwrap_err();
                    let error = super::message(&error);
                    assert!(error.contains("interrupted"), "{mode:?} {line}: {error}");
                    assert!(started.elapsed().as_secs() < 5, "{mode:?} {line}");
                    presses.join().unwrap();
                    assert_eq!(eval(s, "keep + 1"), Ok(json!(42)), "{mode:?} {line}");
                    assert_eq!(posts(s), rows, "{mode:?} {line}");
                }
            })
            .await;
        }
    }
}

/// The line editor puts back what handled the signal before it opened, so the signal must be taken
/// by then and not some time later.
#[cfg(target_os = "linux")] // reads `/proc`
#[tokio::test]
async fn ctrl_c_is_taken_before_the_line_editor_opens() {
    let ctx = databases("ctrl_c").await.remove(0);
    let runtime = tokio::runtime::Handle::current();
    let caught = with_session(&ctx, Mode::ReadWrite, move |s| {
        // Keeps the runtime's only thread busy, so nothing else can take the signal meanwhile.
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let (busy, is_busy) = std::sync::mpsc::channel();
        runtime.spawn(async move {
            busy.send(()).unwrap();
            let _ = wait.recv_timeout(std::time::Duration::from_secs(10));
        });
        is_busy.recv().unwrap();
        s.stop_line_on_ctrl_c().unwrap();
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        done.send(()).unwrap();
        let mask = status
            .lines()
            .find_map(|line| line.strip_prefix("SigCgt:"))
            .unwrap();
        u64::from_str_radix(mask.trim(), 16).unwrap()
    })
    .await;
    // Bit 1 is signal 2, SIGINT.
    assert_ne!(caught & 0b10, 0, "{caught:x}");
}

/// `eval` fails with status 3 for whatever it refused, also when the script
/// caught the error or got a response for it.
#[tokio::test]
async fn a_refusal_of_eval_exits_3() {
    for ctx in databases("exits").await {
        for source in [
            r#"ConsolePost::create(#{title: "a"})"#,
            r#"sql("DELETE FROM console_posts")"#,
            r#"sql("COMMIT")"#,
            r#"try { sql("DELETE FROM console_posts") } catch { 1 }"#,
            r#"app.post("/posts", #{title: "b"}).status"#,
            // The handler was told that its mail is sent.
            r#"app.get("/report/mail").status"#,
        ] {
            let error = super::eval(
                crate::app::object::hooks_of::<App>(),
                ctx.clone(),
                source.to_string(),
                Mode::ReadOnly,
                None,
                crate::cli::output::OutputFormat::Json,
            )
            .await
            .err()
            .unwrap_or_else(|| panic!("{source} ran"));
            assert_eq!(error.exit, ExitCode::NeedsConfirmation, "{source}");
            assert_eq!(error.code, "read_only", "{source}");
        }
    }
}

/// `INSERT OR ROLLBACK` ends the transaction from inside a statement that a
/// sandbox allows; another connection can end a PostgreSQL one.
#[tokio::test]
async fn a_session_without_its_transaction_stops() {
    for ctx in databases("stops").await {
        let postgres = ctx.db.dialect() == loco_orm::Dialect::Postgres;
        let other = ctx.db.clone();
        let runtime = tokio::runtime::Handle::current();
        with_session(&ctx, Mode::Sandbox, move |s| {
            let ends = if postgres {
                let pid = eval(s, r#"sql("SELECT pg_backend_pid() AS pid")[0].pid"#).unwrap();
                let sql = format!("SELECT pg_terminate_backend({pid})");
                let ended = async { raw::execute(&sql).run().on(&other).await };
                runtime.block_on(ended).unwrap();
                "1"
            } else {
                r#"sql("INSERT OR ROLLBACK INTO console_posts (id, title) VALUES (1, 'a')")"#
            };
            let typed = format!("{ends}\nsql(\"SELECT 1\")\nsql(\"SELECT 2\")\n");
            let mut input = Input::Pipe(Box::new(std::io::Cursor::new(typed)));
            let mut out = Vec::new();
            let end =
                read_lines(s, &mut input, "> ", None, None, &mut |_| Ok(()), &mut out).unwrap();
            assert!(
                matches!(end, End::ProtectionLost(_)),
                "{end:?} {postgres} {}",
                String::from_utf8_lossy(&out)
            );
        })
        .await;
        if !postgres {
            with_session(&ctx, Mode::ReadWrite, |s| assert_eq!(posts(s), 1)).await;
        }
    }
}

#[tokio::test]
async fn a_line_that_cannot_be_recorded_does_not_run() {
    for ctx in databases("recorded").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            let create = r#"ConsolePost::create(#{title: "a"})"#;
            let typed = format!("{create}\n{create}\n{create}\n");
            let mut input = Input::Pipe(Box::new(std::io::Cursor::new(typed)));
            let mut recorded = Vec::new();
            let mut record = |line: &str| {
                if recorded.len() == 1 {
                    return Err(CliError::new("audit_failed", "full"));
                }
                recorded.push(line.to_string());
                Ok(())
            };
            let end = read_lines(
                s,
                &mut input,
                "> ",
                None,
                None,
                &mut record,
                &mut Vec::new(),
            );
            assert!(matches!(end, Ok(End::NotRecorded(_))), "{end:?}");
            assert_eq!(recorded, [create]);
            assert_eq!(posts(s), 2);
        })
        .await;
    }
}

#[tokio::test]
async fn the_prompt_reads_lines_until_exit() {
    let ctx = databases("prompt").await.remove(0);
    let out = with_session(&ctx, Mode::ReadWrite, |s| {
        let typed = "let n = 1;\nn +\n1\nfn f() {\n  40\n}\nf() + n + 1\n\"a\"\nboom(\n\nexit\n7\n";
        let mut input = Input::Pipe(Box::new(typed.as_bytes()));
        let mut out = Vec::new();
        read_lines(s, &mut input, "> ", None, None, &mut |_| Ok(()), &mut out).unwrap();
        String::from_utf8(out).unwrap()
    })
    .await;
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines[..3], ["=> 2", "=> 42", "=> \"a\""], "{out}");
    assert!(lines[3].contains("error:"), "{out}");
    assert_eq!(lines.len(), 4, "`exit` ends the prompt: {out}");
}

#[test]
fn production_is_read_only_unless_told_otherwise() {
    let mode = |env, sandbox, read_only, write| {
        let default = Mode::by_default(env == Environment::Production);
        console_mode(default, sandbox, read_only, write)
    };
    use Environment::{Development, Production};
    assert_eq!(mode(Development, false, false, false), Mode::ReadWrite);
    assert_eq!(mode(Production, false, false, false), Mode::ReadOnly);
    assert_eq!(mode(Production, false, false, true), Mode::ReadWrite);
    assert_eq!(mode(Production, true, false, false), Mode::Sandbox);
    assert_eq!(mode(Development, false, true, false), Mode::ReadOnly);
}

#[test]
fn a_registered_model_is_described_once() {
    let mut models = Models::new();
    models.register::<ConsolePost>().register::<ConsolePost>();
    let [post] = models.list() else {
        panic!("one model: {:?}", models.list())
    };
    assert_eq!((post.name, post.table), ("ConsolePost", "console_posts"));
    let columns: Vec<_> = post.columns.iter().map(|c| (c.name, &*c.ty)).collect();
    assert_eq!(columns, [("id", "bigint"), ("title", "text")]);
    assert!(post.columns[0].primary_key);
    assert_eq!(post.scopes, ["titled"]);
}

/// What the app opens by itself in a command that may not write: outside the session's scope, as
/// in `Hooks::after_context` or a spawned task. The hold is of the whole process, so the test runs
/// in one of its own.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn what_the_app_opens_is_held_like_the_session() {
    const ALONE: &str = "LOCO_TEST_HELD";
    if std::env::var_os(ALONE).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([std::thread::current().name().unwrap(), "--exact"])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let dir = tree_fs::TreeBuilder::default().create().unwrap();
    let file = |name: &str| format!("sqlite://{}?mode=rwc", dir.root.join(name).display());
    let mut configs = vec![(
        crate::config::QueueConfig::Sqlite(
            serde_json::from_value(json!({ "uri": file("queue.sqlite") })).unwrap(),
        ),
        file("other.sqlite"),
    )];
    #[cfg(feature = "postgres")]
    if let Ok(url) = std::env::var("ORM_PG_URL") {
        let schema = "console_held";
        let admin = Db::connect(&url).await.unwrap();
        for sql in ["DROP SCHEMA IF EXISTS", "CREATE SCHEMA"] {
            let end = if sql.starts_with("DROP") {
                " CASCADE"
            } else {
                ""
            };
            let sql = format!("{sql} {schema}{end}");
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let url = format!("{url}?options=-csearch_path%3D{schema}");
        configs.push((
            crate::config::QueueConfig::Postgres(
                serde_json::from_value(json!({ "uri": url })).unwrap(),
            ),
            url,
        ));
    }
    let app = get_app_context().await;
    let mut opened = Vec::new();
    for (queue, uri) in configs {
        let mut config = app.config.clone();
        config.workers.mode = crate::config::WorkerMode::BackgroundQueue;
        config.queue = Some(queue);
        config.database.uri = uri;
        let provider = crate::bgworker::create_queue_provider(&config)
            .await
            .unwrap();
        provider.unwrap().setup().await.unwrap();
        let db = crate::db::connect(&config.database, &app.clock)
            .await
            .unwrap();
        raw::execute("CREATE TABLE things (id integer)")
            .run()
            .on(&db)
            .await
            .unwrap();
        opened.push((config, db));
    }

    crate::held::hold(Mode::ReadOnly, false);
    let held = crate::held::held().unwrap();
    for (config, free) in opened {
        let provider = crate::bgworker::create_queue_provider(&config)
            .await
            .unwrap();
        let provider = provider.unwrap();
        let enqueued = provider.enqueue("Job".to_string(), None, json!({}), None, None);
        assert!(enqueued.await.is_err());
        assert!(provider.clear().await.is_err());
        assert!(provider.get_jobs(None, None).await.unwrap().is_empty());

        let (database, clock) = (config.database.clone(), app.clock.clone());
        // No database is in scope in a spawned task.
        let written = tokio::spawn(async move {
            let db = crate::db::connect(&database, &clock).await.unwrap();
            raw::execute("INSERT INTO things VALUES (1)")
                .run()
                .on(&db)
                .await
        });
        assert!(written.await.unwrap().is_err());
        let refusals = held.refusals().unwrap().take();
        assert_eq!(refusals.len(), 3, "{refusals:?}");
        let count = raw::query::<(i64,)>("SELECT COUNT(*) FROM things");
        assert_eq!(count.one().on(&free).await.unwrap().0, 0);
    }

    let storage = crate::storage::create_storage_provider(&crate::config::Config {
        storage: serde_json::from_value(json!({ "kind": "Local", "path": dir.root })).unwrap(),
        ..app.config.clone()
    });
    let storage = storage.unwrap();
    let path = std::path::Path::new("a.txt");
    assert!(storage
        .upload(path, &bytes::Bytes::from("a"))
        .await
        .is_err());
    assert!(!dir.root.join(path).exists());
    #[cfg(feature = "mailer")]
    assert!(held.mail().is_some());
}

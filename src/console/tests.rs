//! Sessions over an in-memory SQLite database and, with `ORM_PG_URL` set,
//! PostgreSQL.

use loco_orm::{
    console::{self},
    prelude::*,
};
use serde_json::{json, Value};

use super::{
    console_mode, on_console_thread,
    repl::{read_lines, Input},
    session::{Mode, Prepared, Session},
};
use crate::{
    app::{AppContext, Hooks},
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

struct App;

#[async_trait::async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        "console_test"
    }

    fn routes(routes: &mut RouteSet) {
        routes.get("/posts/{id}", handlers::show);
        routes.post("/posts", handlers::create);
        routes.get("/login", handlers::login);
        routes.get("/whoami", handlers::whoami);
    }

    fn models(models: &mut Models) {
        models.register::<ConsolePost>();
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
        let mut session = prepared.session::<App>();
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
        })
        .await;
    }
}

#[tokio::test]
async fn sql_gives_rows_or_a_count() {
    for ctx in databases("sql").await {
        with_session(&ctx, Mode::ReadWrite, |s| {
            assert_eq!(
                eval(s, r#"sql("SELECT id, title FROM console_posts")"#).unwrap(),
                json!([{"id": 1, "title": "first"}])
            );
            assert_eq!(
                eval(s, r#"sql("UPDATE console_posts SET title = 'x'")"#).unwrap(),
                json!(1)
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

#[tokio::test]
async fn the_prompt_reads_lines_until_exit() {
    let ctx = databases("prompt").await.remove(0);
    let out = with_session(&ctx, Mode::ReadWrite, |s| {
        let typed = "let n = 1;\nn +\n1\nfn f() {\n  40\n}\nf() + n + 1\n\"a\"\nboom(\n\nexit\n7\n";
        let mut input = Input::Pipe(Box::new(typed.as_bytes()));
        let mut out = Vec::new();
        read_lines(s, &mut input, "> ", None, &mut out).unwrap();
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
    let mode = |env, sandbox, read_only, write| console_mode(&env, sandbox, read_only, write);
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

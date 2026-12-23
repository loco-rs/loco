//! Common mistakes, made on purpose. `skills/loco/errors.md` quotes what Loco
//! says about each; the page fails here when a message changes.
//!
//! The mistakes the compiler catches are the cases of `tests/ui`, and this
//! reads the message from their `.stderr`.

use loco_orm::fixtures::FixtureFolder;
use loco_orm::raw;
use loco_rs::{
    app::Hooks,
    boot::{create_app, BootResult, StartMode},
    config::Config,
    environment::Environment,
    prelude::*,
};

use super::{boot, on_each_dialect, TestDb};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

mod models {
    use loco_rs::prelude::*;

    #[model(crate = loco_rs::orm)]
    pub struct User {
        pub id: Id<User>,
        pub name: String,
    }

    /// The table takes `NULL` in `subtitle`, and has no `slug`.
    #[model(crate = loco_rs::orm)]
    pub struct Post {
        pub id: Id<Post>,
        pub user_id: Id<User>,
        pub title: String,
        pub subtitle: String,
    }

    #[model(crate = loco_rs::orm, table_name = "posts")]
    pub struct SluggedPost {
        pub id: Id<SluggedPost>,
        pub slug: String,
    }

    #[model(crate = loco_rs::orm)]
    pub struct Comment {
        pub id: Id<Comment>,
    }
}

mod jobs {
    use loco_rs::prelude::*;

    pub struct NotifyAuthorJob;

    impl loco_rs::jobs::Job for NotifyAuthorJob {
        type Args = loco_rs::jobs::Json<i64>;

        async fn perform(_ctx: &AppContext, _id: Self::Args) -> Result<()> {
            Ok(())
        }
    }
}

mod views {
    /// JSON has no key that is not a string.
    #[derive(serde::Serialize)]
    pub struct PostView {
        pub votes: std::collections::BTreeMap<(i32, i32), i32>,
    }
}

/// Lists the models, which do not match the tables, and nothing else.
struct Mistaken;

impl Hooks for Mistaken {
    fn app_name() -> &'static str {
        "mistaken"
    }

    async fn boot(mode: StartMode, env: &Environment, config: Config) -> Result<BootResult> {
        create_app::<Self>(mode, env, config).await
    }

    fn routes(_routes: &mut RouteSet) {}

    fn models(models: &mut loco_rs::describe::Models) {
        models
            .register::<models::User>()
            .register::<models::Post>()
            .register::<models::SluggedPost>()
            .register::<models::Comment>();
    }

    fn migrations() -> loco_orm::migrate::Migrations {
        loco_orm::migrate::Migrations::new()
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &std::path::Path) -> Result<()> {
        Ok(())
    }
}

async fn show() -> Result<Response> {
    format::empty()
}

/// The messages, each with the number of its mistake.
#[derive(Default)]
struct Said(Vec<(&'static str, String)>);

impl Said {
    /// What an app of its own would read: its crate is `app`, not this test.
    fn add(&mut self, mistake: &'static str, message: impl std::fmt::Display) {
        let message = message
            .to_string()
            .replace("orm_seam::mistakes::", "app::")
            .replace("crate::mistakes::", "crate::");
        self.0.push((mistake, message));
    }

    /// Fails for every message `errors.md` does not have.
    fn check(&self) {
        let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let page = std::fs::read_to_string(format!("{ROOT}/skills/loco/errors.md")).unwrap();
        let page = one_line(&page);
        let missing: Vec<_> = self
            .0
            .iter()
            .filter(|(_, message)| !page.contains(&one_line(message)))
            .map(|(mistake, message)| format!("{mistake}: {message}"))
            .collect();
        assert!(
            missing.is_empty(),
            "skills/loco/errors.md does not have:\n{}",
            missing.join("\n")
        );
    }
}

async fn tables(db: &Db) {
    let id = match db.dialect() {
        loco_orm::Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY",
    };
    for sql in [
        format!("CREATE TABLE users (id {id}, name text NOT NULL)"),
        format!(
            "CREATE TABLE posts (id {id}, user_id bigint NOT NULL REFERENCES users (id), \
             title text NOT NULL, subtitle text)"
        ),
        "INSERT INTO users (name) VALUES ('Ann')".to_string(),
        "INSERT INTO posts (user_id, title) VALUES (1, 'Hello')".to_string(),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

async fn make_them(test_db: TestDb) {
    use models::{Comment, Post, SluggedPost};

    let (ctx, _server) = boot(&test_db).await;
    let db = &ctx.db;
    tables(db).await;
    let mut said = Said::default();

    // A job `Hooks::jobs` does not list.
    let err = jobs::NotifyAuthorJob::perform_later(&ctx, &loco_rs::jobs::Json(1))
        .await
        .expect_err("not listed");
    said.add("a job not listed", err);

    // A query in a bare `tokio::spawn`.
    let task = tokio::spawn(async { Post::query().count().await });
    said.add(
        "tokio::spawn",
        task.await.unwrap().expect_err("no database"),
    );

    db.scope(async {
        // A column that takes NULL, in a field that is not an `Option`.
        let err = Post::first().await.err().expect("a NULL");
        said.add("a nullable column", err);

        // A field with no column, and a model with no table.
        let err = SluggedPost::first().await.err().expect("no column");
        said.add("a field with no column", err);
        let err = Comment::query().count().await.expect_err("no table");
        said.add("a model with no table", err);

        // A statement beside an open transaction that does not name it.
        let tx = db.begin().await.unwrap();
        let err = Post::filter(Post::title.eq("Hello"))
            .change()
            .set(Post::title, "Changed")
            .update_all()
            .await
            .expect_err("outside the transaction");
        said.add("a statement beside begin()", err);
        tx.rollback().await.unwrap();
    })
    .await;

    // The same, by the check of `doctor`, of `db migrate` and of the boot.
    let check = loco_rs::doctor::check_schema::<Mistaken>(db).await;
    for problem in check.description.expect("problems").lines() {
        said.add("a model that does not match its table", problem.trim());
    }

    // A reference to a fixture that is not there.
    let dir = tree(&[
        ("users.yml", "ann: { name: Ann }\nbob: { name: Bob }\n"),
        ("posts.yml", "hello: { user: anne, title: Hello }\n"),
    ]);
    let fixtures = FixtureFolder::read(&dir.0).unwrap();
    let err = db
        .transaction(async |tx| fixtures.load().on(tx).await)
        .await
        .expect_err("no such label");
    said.add("a wrong label in a fixture", err);

    // A response that does not serialize, and a link to a handler no route runs.
    let view = views::PostView {
        votes: [((1, 2), 3)].into(),
    };
    said.add(
        "a response that does not serialize",
        format::json(view).expect_err("a key that is not a string"),
    );
    let err = ctx.path(show, ()).expect_err("not routed").to_string();
    said.add(
        "a link to a handler with no route",
        err.split('{').next().unwrap().split(" `").next().unwrap(),
    );

    said.check();
    ctx.db.close().await;
    test_db.drop_db().await;
}

#[tokio::test]
async fn errors_md_has_the_message_of_each_mistake() {
    on_each_dialect(make_them).await;
}

/// A directory of files, removed at the end.
struct Tree(std::path::PathBuf);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tree(files: &[(&str, &str)]) -> Tree {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("mistakes_{}_{n}", std::process::id()));
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    Tree(root)
}

/// What `cargo loco doctor --wiring` says of files no list names.
#[tokio::test]
async fn errors_md_has_what_doctor_wiring_says() {
    let ctx = loco_rs::tests_cfg::app::get_app_context().await;
    let app = tree(&[
        (
            "src/lib.rs",
            "pub mod jobs;\npub mod migrations;\npub mod models;\n",
        ),
        ("src/models/mod.rs", "pub mod post;\n"),
        ("src/models/post.rs", "#[model]\npub struct Post {}\n"),
        ("src/jobs/mod.rs", "pub mod notify_author_job;\n"),
        (
            "src/jobs/notify_author_job.rs",
            "pub struct NotifyAuthorJob;\nimpl Job for NotifyAuthorJob {}\n",
        ),
        (
            "src/migrations/mod.rs",
            "loco_rs::orm::migrations!(crate = loco_rs::orm;);\n",
        ),
        ("src/migrations/m20260102_101500_create_comments.rs", ""),
    ]);
    let checks = loco_rs::doctor::check_wiring::<Mistaken>(&ctx, &app.0).await;
    let mut said = Said::default();
    for check in checks.unwrap().into_iter().filter(|check| !check.valid()) {
        said.add("doctor --wiring", &check.message);
        said.add("doctor --wiring", check.description.unwrap_or_default());
    }
    assert_eq!(said.0.len(), 6, "{:?}", said.0);
    said.check();
}

/// The function type of a handler as the page writes it: no paths, and `...`
/// for the type an `async fn` returns.
fn short_types(message: &str) -> String {
    let message = regex::Regex::new(r"-> impl Future<.*>> \{")
        .unwrap()
        .replace(message, "-> ... {");
    if message.ends_with("is not a route handler") {
        let path = regex::Regex::new(r"\b\w+::").unwrap();
        return path.replace_all(&message, "").into_owned();
    }
    message.into_owned()
}

/// The compiler's messages, from the snapshots `tests/ui.rs` compares.
#[test]
fn errors_md_has_what_the_compiler_says() {
    let mut said = Said::default();
    for case in [
        "handler_body_not_last",
        "handler_returns_a_model",
        "migration_not_listed",
        "statement_not_awaited",
    ] {
        let stderr = std::fs::read_to_string(format!("{ROOT}/tests/ui/{case}.stderr")).unwrap();
        let headlines = stderr
            .lines()
            .filter(|line| line.starts_with("error"))
            .filter_map(|line| line.split_once(": "));
        let before = said.0.len();
        for (_, message) in headlines {
            said.add(case, short_types(message));
        }
        assert!(said.0.len() > before, "{case} has no message");
    }
    said.check();
}

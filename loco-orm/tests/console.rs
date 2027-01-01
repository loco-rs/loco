//! What `#[model]` registers for the console: scripts over real models, on SQLite and Postgres.
#![cfg(all(feature = "console", feature = "encryption"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code"
)]

#[allow(unused_imports)]
#[path = "w4_support/common.rs"]
mod common;

use std::sync::{Arc, Mutex};

use loco_orm::console::{self, ConsoleRegister, ConsoleRuntime};
use loco_orm::prelude::*;
use loco_orm::Query as ModelQuery;
use loco_orm::{raw, AttrFilter, Encrypted, EncryptionConfig, Encryptor, Scheme};

#[model]
#[has_many(posts: Post)]
pub struct User {
    id: Id<User>,
    name: String,
    #[column(secure_token)]
    api_token: String,
}

#[model(filter_attributes = [AttrFilter::column(Post::secret)])]
#[belongs_to(user: User)]
#[has_many(comments: Comment)]
pub struct Post {
    id: Id<Post>,
    user_id: Id<User>,
    title: String,
    live: bool,
    views: i64,
    secret: Option<String>,
}

#[model]
#[belongs_to(post: Post)]
pub struct Comment {
    id: Id<Comment>,
    post_id: Id<Post>,
    body: String,
}

fn encryptor() -> &'static Encryptor {
    static ENCRYPTOR: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
    ENCRYPTOR.get_or_init(|| {
        let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s",
        }))
        .unwrap();
        Encryptor::new(&config).unwrap()
    })
}

pub struct Searchable;
impl Scheme for Searchable {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        encryptor()
    }
}

pub struct Sealed;
impl Scheme for Sealed {
    fn encryptor() -> &'static Encryptor {
        encryptor()
    }
}

#[db_enum]
pub enum State {
    Open,
    Shut,
}

#[model(strict_loading_by_default)]
pub struct Vault {
    id: Id<Vault>,
    email: Encrypted<Searchable>,
    note: Encrypted<Sealed>,
    state: State,
    #[lock_version]
    lock_version: i64,
}

#[scopes]
impl Vault {
    #[scope]
    pub fn open(q: ModelQuery<Vault>) -> ModelQuery<Vault> {
        q.filter(Vault::state.eq(State::Open))
    }
}

/// `Debug`, not `Serialize`.
#[derive(Debug)]
pub struct Receipt(pub i64);

#[console]
impl Vault {
    #[console]
    pub fn receipt(&self) -> Receipt {
        Receipt(7)
    }

    #[console]
    pub async fn shut(&mut self) -> loco_orm::Result<()> {
        *self = self
            .change()
            .set(Vault::state, State::Shut)
            .update()
            .await?;
        Ok(())
    }

    #[console]
    pub fn open_up(&mut self) {
        self.state = State::Open;
    }

    #[console]
    pub fn recent() -> Query<Vault> {
        Vault::query().unscope_loads().limit(1)
    }
}

#[scopes]
impl Post {
    #[scope]
    pub fn published(q: Query<Post>) -> Query<Post> {
        q.filter(Post::live.eq(true))
    }

    #[scope]
    pub fn titled(q: Query<Post>, title: &str) -> Query<Post> {
        q.filter(Post::title.eq(title))
    }

    #[scope]
    pub fn viewed_over(q: Query<Post>, views: i64) -> Query<Post> {
        q.filter(Post::views.gt(views))
    }
}

#[console]
impl Post {
    #[console]
    pub async fn publish(&mut self) -> loco_orm::Result<()> {
        *self = self.change().set(Post::live, true).update().await?;
        Ok(())
    }

    #[console]
    pub fn headline(&self, prefix: &str) -> String {
        format!("{prefix}: {}", self.title)
    }

    #[console]
    pub async fn drafts() -> loco_orm::Result<Vec<Post>> {
        Post::query().filter(Post::live.eq(false)).all().await
    }

    pub fn purge(&self) {}
}

#[model]
pub struct Note {
    id: Id<Note>,
    body: String,
}

/// A callback after the statement keeps the write in a transaction.
#[model(callbacks)]
pub struct Watched {
    id: Id<Watched>,
    body: String,
}

impl Callbacks for Watched {
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> loco_orm::Result<()> {
        Ok(())
    }
}

fn engine() -> console::rhai::Engine {
    let mut engine = console::engine();
    User::register(&mut engine);
    Post::register(&mut engine);
    Comment::register(&mut engine);
    Vault::register(&mut engine);
    engine
}

async fn seed(db: &Db, id: &str) {
    for sql in [
        format!("CREATE TABLE users (id {id}, name TEXT NOT NULL, api_token TEXT NOT NULL)"),
        format!(
            "CREATE TABLE posts (id {id}, user_id BIGINT NOT NULL, title TEXT NOT NULL, \
             live BOOLEAN NOT NULL, views BIGINT NOT NULL, secret TEXT)"
        ),
        format!("CREATE TABLE comments (id {id}, post_id BIGINT NOT NULL, body TEXT NOT NULL)"),
        format!(
            "CREATE TABLE vaults (id {id}, email TEXT NOT NULL, note TEXT NOT NULL, \
             state TEXT NOT NULL, lock_version BIGINT NOT NULL DEFAULT 0)"
        ),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

#[track_caller]
fn check(engine: &console::rhai::Engine, script: &str) {
    match engine.eval::<bool>(script) {
        Ok(true) => {}
        Ok(false) => panic!("false: {script}"),
        Err(e) => panic!("{e}: {script}"),
    }
}

#[track_caller]
fn refused(engine: &console::rhai::Engine, script: &str, message: &str) {
    let error = engine.eval::<console::rhai::Dynamic>(script).unwrap_err();
    let text = console::explain(&error).unwrap_or_else(|| error.to_string());
    assert!(text.contains(message), "{script}: {text}");
}

fn script(engine: &console::rhai::Engine) {
    // Create, find, find_by.
    check(
        engine,
        r#"let ann = User::create(#{ name: "ann" }); ann.name == "ann""#,
    );
    check(
        engine,
        r#"User::find_by(#{ name: "ann" }).api_token.len() > 0"#,
    );
    check(engine, r#"User::find_by(#{ name: "nobody" }) == ()"#);
    check(
        engine,
        r#"let ann = User::find_by(#{ name: "ann" });
           let p = Post::create(#{ user: ann, title: "one", live: false, views: 5 });
           p.user().name == "ann""#,
    );
    check(
        engine,
        r#"let ann = User::find_by(#{ name: "ann" });
           Post::create(#{ user: ann, title: "two", live: true, views: 50,
                           secret: "hush" });
           ann.posts().count() == 2"#,
    );
    refused(
        engine,
        "Post::find(999)",
        "Couldn't find Post with 'id'=999",
    );
    refused(
        engine,
        r#"Post::find_by(#{ nope: 1 })"#,
        "Post has no column `nope`",
    );

    // The query value.
    check(
        engine,
        r#"let ann = User::find_by(#{ name: "ann" });
           Post::query().filter(#{ user: ann }).order("views desc").limit(1).first().title == "two""#,
    );
    check(
        engine,
        r#"Post::query().filter(#{ title: ["one", "two"] }).count() == 2"#,
    );
    check(
        engine,
        r#"Post::query().filter(#{ secret: () }).count() == 1"#,
    );
    check(
        engine,
        r#"Post::order(#{ title: "desc" }).all()[0].title == "two""#,
    );
    check(
        engine,
        r#"Post::first().title == "one" && Post::last().title == "two""#,
    );
    check(engine, r#"Post::count() == 2 && Post::all().len() == 2"#);
    check(
        engine,
        r#"Post::query().offset(1).order("id").all().len() == 1"#,
    );
    check(engine, r#"!Post::query().is_empty()"#);

    // Scopes, on the model and on a query.
    check(engine, r#"Post::published().count() == 1"#);
    check(
        engine,
        r#"Post::query().published().titled("two").count() == 1"#,
    );
    check(engine, r#"Post::viewed_over(10).all()[0].title == "two""#);

    // Associations iterate.
    check(
        engine,
        r#"let p = Post::find_by(#{ title: "one" });
           Comment::create(#{ post: p, body: "a" });
           Comment::create(#{ post: p, body: "b" });
           let seen = "";
           for c in p.comments().order("id") { seen += c.body; }
           seen == "ab" && p.comments().count() == 2"#,
    );

    // Setters, save, update, destroy.
    check(
        engine,
        r#"let p = Post::find_by(#{ title: "one" });
           p.title = "uno"; p.save();
           Post::find(p.id).title == "uno""#,
    );
    check(
        engine,
        r#"let p = Post::find_by(#{ title: "uno" });
           p.update(#{ views: 7 }); Post::find(p.id).views == 7"#,
    );
    refused(
        engine,
        r#"let p = Post::first(); p.id = 9"#,
        "`id` of Post cannot be assigned",
    );
    check(
        engine,
        r#"Comment::find_by(#{ body: "b" }).destroy(); Comment::count() == 1"#,
    );

    check(
        engine,
        r#"Comment::first().delete() && Comment::count() == 0"#,
    );

    // The values of columns.
    check(
        engine,
        r#"Post::pluck("title").len() == 2 && Post::pluck("title").contains("uno")"#,
    );
    check(
        engine,
        r#"Post::query().filter(#{ title: "uno" }).pluck("views") == [7]"#,
    );
    check(
        engine,
        r#"Post::order("title desc").limit(1).pluck(["title", "views"]) == [["uno", 7]]"#,
    );
    refused(
        engine,
        r#"Post::pluck("nope")"#,
        "Post has no column `nope`",
    );

    // Marked methods, and the others.
    check(
        engine,
        r#"let p = Post::find_by(#{ title: "uno" }); p.publish(); p.live"#,
    );
    check(
        engine,
        r#"Post::published().count() == 2 && Post::drafts().len() == 0"#,
    );
    check(engine, r#"Post::first().headline("now") == "now: uno""#);
    refused(
        engine,
        "Post::first().purge()",
        "`purge` is not callable from the console; mark it #[console]",
    );
    refused(
        engine,
        "Post::first().shred()",
        "`shred` is not callable from the console; mark it #[console]",
    );
    refused(
        engine,
        "Post::shred()",
        "`shred` is not callable from the console; mark it #[console]",
    );

    // A method that writes leaves unsaved assignments to be saved, and moves the baseline for
    // what it wrote.
    check(
        engine,
        r#"let p = Post::find_by(#{ title: "uno" });
           p.title = "tres"; p.publish(); p.save();
           Post::find(p.id).title == "tres""#,
    );
    check(
        engine,
        r#"let p = Post::find_by(#{ title: "tres" });
           p.publish(); p.live = false; p.save();
           !Post::find(p.id).live"#,
    );

    // What the prompt and `eval --json` print hides filtered attributes.
    let inspected = console::inspect(
        engine,
        &engine.eval("Post::find_by(#{ title: \"two\" })").unwrap(),
    )
    .unwrap();
    assert!(
        inspected.contains("two") && !inspected.contains("hush"),
        "{inspected}"
    );
    let json = console::json(
        engine,
        &engine
            .eval("Post::query().filter(#{ title: \"two\" })")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(json[0]["title"], "two");
    assert_eq!(json[0]["secret"], "[FILTERED]");
}

/// A query is printed with a limited number of rows, and one that has fewer is not counted.
#[allow(clippy::unwrap_used)]
fn first_rows(engine: &console::rhai::Engine) {
    let all = engine.eval("Post::query().order(\"id\")").unwrap();
    let total = engine.eval::<i64>("Post::count()").unwrap();
    assert!(total > 1, "{total}");
    let more = u64::try_from(total - 1).unwrap();
    let printed = console::json_rows(engine, &all, Some(1)).unwrap();
    assert_eq!(printed.value.as_array().unwrap().len(), 1);
    assert_eq!(printed.more, more);
    let printed = console::inspect_rows(engine, &all, Some(1)).unwrap();
    assert!(printed.value.ends_with(", ..]"), "{}", printed.value);
    assert_eq!(printed.more, more);
    for limit in [None, Some(usize::MAX)] {
        let printed = console::json_rows(engine, &all, limit).unwrap();
        assert_eq!(printed.value, console::json(engine, &all).unwrap());
        assert_eq!(printed.more, 0);
        assert_eq!(console::inspect_rows(engine, &all, limit).unwrap().more, 0);
    }
    // The query's own limit stands.
    let two = engine.eval("Post::query().order(\"id\").limit(2)").unwrap();
    assert_eq!(console::json_rows(engine, &two, Some(1)).unwrap().more, 1);
    // A record is a value, whatever it holds.
    let one = engine.eval("Post::first()").unwrap();
    assert_eq!(console::json_rows(engine, &one, Some(1)).unwrap().more, 0);
}

fn vault(engine: &console::rhai::Engine) {
    check(
        engine,
        r#"Vault::create(#{ email: "a@x.io", note: "n", state: "open" });
           let v = Vault::find_by(#{ email: "a@x.io" });
           v.email == "a@x.io" && v.note == "n""#,
    );
    // Assignments are sealed, and `save` writes what a method changed in memory.
    check(
        engine,
        r#"let v = Vault::first(); v.note = "secret"; v.save();
           Vault::find(v.id).note == "secret""#,
    );
    check(
        engine,
        r#"let v = Vault::first(); v.state = "shut"; v.save(); v.open_up(); v.save();
           Vault::open().count() == 1"#,
    );
    refused(
        engine,
        r#"Vault::filter(#{ note: "secret" })"#,
        "cannot be queried",
    );
    let json = console::json(engine, &engine.eval("Vault::first()").unwrap()).unwrap();
    assert_eq!(json["email"], "[FILTERED]");

    // After a method that wrote, the record is not stale.
    check(
        engine,
        r#"let v = Vault::first(); v.shut(); v.note = "after"; v.save();
           Vault::find(v.id).note == "after""#,
    );
    check(
        engine,
        r#"let v = Vault::first(); v.open_up(); v.save(); Vault::open().count() == 1"#,
    );

    // A value the field cannot hold is refused, and nothing is stored.
    refused(
        engine,
        r#"let v = Vault::first(); v.state = "bogus""#,
        "cannot hold",
    );
    let bogus = engine.eval::<console::rhai::Dynamic>(
        r#"Vault::create(#{ email: "b@x.io", note: "n", state: "bogus" })"#,
    );
    assert!(bogus.is_err());
    check(engine, "Vault::count() == 1");

    // A stale record does not overwrite a newer write, and the version is not assignable.
    refused(
        engine,
        r#"let a = Vault::first(); let b = Vault::first();
           a.note = "one"; a.save(); b.note = "two"; b.save()"#,
        "stale",
    );
    refused(
        engine,
        "let v = Vault::first(); v.lock_version = 0",
        "cannot be assigned",
    );

    // An empty list matches nothing, however the result is read.
    check(engine, "Vault::find_by(#{ id: [] }) == ()");
    check(engine, "Vault::filter(#{ id: [] }).first() == ()");
    check(engine, "Vault::filter(#{ id: [1, 2, 3] }).count() == 1");
    check(
        engine,
        r#"Vault::create(#{ email: "c@x.io", note: "n", state: "shut" });
           Vault::order("id").limit(1).last().email == "a@x.io""#,
    );
    check(engine, r#"Vault::recent().count() >= 1"#);
    check(engine, r#"Vault::first().receipt() == "Receipt(7)""#);
    refused(engine, "Vault::find()", "wrong arguments for `find`");
}

fn run(db: impl FnOnce(&tokio::runtime::Runtime) -> Option<(Db, &'static str)>) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let Some((db, id)) = db(&runtime) else {
        return;
    };
    runtime.block_on(seed(&db, id));
    let console = ConsoleRuntime::new(runtime.handle().clone(), db);
    let engine = engine();
    console.enter(|| {
        script(&engine);
        first_rows(&engine);
        vault(&engine);
    });
}

#[test]
fn a_console_over_sqlite() {
    run(|runtime| {
        Some((
            runtime.block_on(common::sqlite()),
            "INTEGER PRIMARY KEY AUTOINCREMENT",
        ))
    });
}

#[test]
fn a_console_over_postgres() {
    run(|runtime| {
        runtime
            .block_on(common::pg("console_models"))
            .map(|db| (db, "BIGSERIAL PRIMARY KEY"))
    });
}

/// The console sends what the same write in the app sends: a write of one statement opens no
/// transaction, one with callbacks does.
#[test]
fn a_write_sends_the_statements_of_the_app() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let db = runtime.block_on(common::sqlite());
    let id = "INTEGER PRIMARY KEY AUTOINCREMENT";
    for table in ["notes", "watcheds"] {
        let sql = format!("CREATE TABLE {table} (id {id}, body TEXT NOT NULL)");
        runtime
            .block_on(async { raw::execute(&sql).run().on(&db).await })
            .unwrap();
    }
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = sent.clone();
    db.on_statement(move |event| log.lock().unwrap().push(event.sql().to_string()));
    let taken = || std::mem::take(&mut *sent.lock().unwrap());

    let mut engine = console::engine();
    Note::register(&mut engine);
    Watched::register(&mut engine);
    let console = ConsoleRuntime::new(runtime.handle().clone(), db.clone());
    let script = |script: &str| {
        console.enter(|| check(&engine, script));
        taken()
    };
    macro_rules! same {
        ($model:ident, $name:literal) => {{
            let of = |method: &str| {
                let head = format!("{}::create(#{{ body: \"a\" }}); ", $name);
                let all = script(&format!("{head} let it = {}::last(); it{method}", $name));
                all.split_at(all.iter().position(|sql| sql.contains("LIMIT")).unwrap() + 1)
                    .1
                    .to_vec()
            };
            let (update, destroy, delete) = (
                of(".update(#{ body: \"b\" })"),
                of(".destroy()"),
                of(".delete()"),
            );
            let (a, b, c) = runtime.block_on(async {
                let mut rows = Vec::new();
                for _ in 0..3 {
                    let row = $model::new()
                        .set($model::body, "a")
                        .create()
                        .on(&db)
                        .await
                        .unwrap();
                    rows.push(row);
                }
                taken();
                let [x, y, z] = <[$model; 3]>::try_from(rows).ok().unwrap();
                x.change()
                    .set($model::body, "b")
                    .update()
                    .on(&db)
                    .await
                    .unwrap();
                let a = taken();
                y.destroy().on(&db).await.unwrap();
                let b = taken();
                z.delete().on(&db).await.unwrap();
                (a, b, taken())
            });
            assert_eq!((&update, &destroy, &delete), (&a, &b, &c));
            (update, destroy, delete)
        }};
    }
    let (update, destroy, delete) = same!(Note, "Note");
    assert_eq!(
        (update.len(), destroy.len(), delete.len()),
        (1, 1, 1),
        "{update:?} {destroy:?} {delete:?}"
    );
    let (update, ..) = same!(Watched, "Watched");
    assert_eq!(update.len(), 3, "{update:?}");
}

/// A script sees each model's record as a type of its own.
#[test]
fn a_record_names_its_model() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let db = runtime.block_on(common::sqlite());
    let id = "INTEGER PRIMARY KEY AUTOINCREMENT";
    for table in ["notes", "watcheds"] {
        let sql = format!("CREATE TABLE {table} (id {id}, body TEXT NOT NULL)");
        runtime
            .block_on(async { raw::execute(&sql).run().on(&db).await })
            .unwrap();
    }
    let mut engine = console::engine();
    Note::register(&mut engine);
    Watched::register(&mut engine);
    let console = ConsoleRuntime::new(runtime.handle().clone(), db);
    console.enter(|| {
        for script in [
            r#"type_of(Note::create(#{ body: "a" })) == "Note""#,
            r#"type_of(Watched::create(#{ body: "a" })) == "Watched""#,
        ] {
            check(&engine, script);
        }
    });
}

/// An app compiles these again whenever a model changes, for each of its models: what does not
/// depend on the model's fields belongs in the crate.
#[test]
#[cfg(all(target_os = "linux", debug_assertions))] // reads the symbols of an ELF program
fn a_model_adds_few_functions_to_the_console() {
    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    let functions = program
        .split(|byte| *byte == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| name.starts_with("_ZN") || name.starts_with("_R"))
        .filter(|name| name.contains("7console5model") && name.contains("4Note"))
        .count();
    assert!((1..=130).contains(&functions), "{functions} functions");
}

#[db_enum(text)]
pub enum Shade {
    Light,
    Dark,
}

/// A column of each kind that both databases have.
#[model]
pub struct Sample {
    id: Id<Sample>,
    label: Option<String>,
    shade: Shade,
    live: bool,
    amount: Decimal,
    ratio: f64,
    small: i16,
    day: Date,
    moment: Timestamp,
    token: Uuid,
    data: Json<serde_json::Value>,
    bytes: Vec<u8>,
}

/// Types only the model can read, beside one that anything can.
#[model]
pub struct Zone {
    id: Id<Zone>,
    label: String,
    span: loco_orm::pg::PgInterval,
    tags: Vec<String>,
}

/// `pluck` selects the columns it is asked for, and answers what the record shows for them.
#[test]
fn a_pluck_selects_its_columns() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut engine = console::engine();
    Sample::register(&mut engine);
    Zone::register(&mut engine);
    let dbs = [
        Some(runtime.block_on(common::sqlite())),
        runtime.block_on(common::pg("console_pluck")),
    ];
    for db in dbs.into_iter().flatten() {
        let postgres = db.dialect() == loco_orm::Dialect::Postgres;
        let table = if postgres {
            "(id BIGSERIAL PRIMARY KEY, label TEXT, shade TEXT NOT NULL, live BOOLEAN NOT NULL, amount NUMERIC NOT NULL, \
             ratio DOUBLE PRECISION NOT NULL, small SMALLINT NOT NULL, day DATE NOT NULL, moment TIMESTAMPTZ NOT NULL, \
             token UUID NOT NULL, data JSONB NOT NULL, bytes BYTEA NOT NULL)"
        } else {
            "(id INTEGER PRIMARY KEY, label TEXT, shade TEXT NOT NULL, live BOOLEAN NOT NULL, amount DECIMAL NOT NULL, \
             ratio DOUBLE NOT NULL, small SMALLINT NOT NULL, day DATE NOT NULL, moment TIMESTAMP NOT NULL, \
             token UUID NOT NULL, data JSON NOT NULL, bytes BLOB NOT NULL)"
        };
        let mut sql = vec![format!("CREATE TABLE samples {table}")];
        if postgres {
            sql.push(
                "CREATE TABLE zones (id BIGSERIAL PRIMARY KEY, label TEXT NOT NULL, span INTERVAL NOT NULL, \
                 tags TEXT[] NOT NULL)"
                    .to_owned(),
            );
            sql.push(
                "INSERT INTO zones (label, span, tags) VALUES ('a', '1 day', '{x,y}')".to_owned(),
            );
        }
        runtime.block_on(async {
            for sql in &sql {
                raw::execute(sql).run().on(&db).await.unwrap();
            }
            Sample::new()
                .set(Sample::shade, Shade::Dark)
                .set(Sample::live, true)
                .set(Sample::amount, "1.50".parse::<Decimal>().unwrap())
                .set(Sample::ratio, 0.1)
                .set(Sample::small, 3)
                .set(Sample::day, "2024-02-29".parse::<Date>().unwrap())
                .set(
                    Sample::moment,
                    "2024-02-29T10:11:12.123456Z".parse::<Timestamp>().unwrap(),
                )
                .set(Sample::token, Uuid::from_u128(7))
                .set(Sample::data, Json(serde_json::json!({"a": [1, null]})))
                .set(Sample::bytes, vec![0, 255])
                .create()
                .on(&db)
                .await
                .unwrap();
        });
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        db.on_statement(move |event| log.lock().unwrap().push(event.sql().to_string()));
        let console = ConsoleRuntime::new(runtime.handle().clone(), db);
        console.enter(|| {
            check(&engine, r#"Sample::pluck("label") == [()]"#);
            check(
                &engine,
                r#"Sample::order("id").pluck(["id", "shade"]) == [[1, "dark"]]"#,
            );
        });
        let sent = std::mem::take(&mut *sent.lock().unwrap());
        assert_eq!(sent[0], r#"SELECT "samples"."label" FROM "samples""#);
        assert!(
            sent[1]
                .starts_with(r#"SELECT "samples"."id", "samples"."shade" FROM "samples" ORDER BY"#),
            "{sent:?}"
        );
        console.enter(|| {
            for column in Sample::COLUMNS {
                let name = column.name;
                check(
                    &engine,
                    &format!(
                        "let plucked = Sample::pluck(\"{name}\")[0]; let shown = Sample::first().{name}; \
                         type_of(plucked) == type_of(shown) && `${{plucked}}` == `${{shown}}`"
                    ),
                );
            }
            if postgres {
                check(&engine, r#"Zone::pluck("tags") == [["x", "y"]]"#);
                check(&engine, r#"Zone::pluck(["label", "span"]) == [["a", Zone::first().span]]"#);
            }
        });
    }
}

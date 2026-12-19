//! Unit QL (D230): query logs, annotate on writes, the statement cache and index-aware
//! uniqueness. Behaviour runs on SQLite always and on Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §126.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::query_logs::{
    escape_comment, QueryContext, QueryLogs, Tag, TagFormat, TagName, TagValue,
};
use loco_orm::raw;
use loco_orm::statement_cache::StatementCache;

#[model(table_name = "ql_items")]
pub struct Item {
    pub id: Id<Item>,
    #[validate(uniqueness)]
    pub title: Option<String>,
    pub owner: Option<String>,
    pub body: Option<String>,
}

/// Rails `validates_uniqueness_of :title, case_sensitive: true`: always checked.
#[model(table_name = "ql_items")]
pub struct CheckedItem {
    pub id: Id<CheckedItem>,
    #[validate(uniqueness(case_sensitive))]
    pub title: Option<String>,
    pub body: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE ql_items (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, owner TEXT, body TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS ql_items",
    "CREATE TABLE ql_items (id bigserial PRIMARY KEY, title text, owner text, body text)",
];

const FOO: TagName = TagName::new("foo");
const COUNTER: TagName = TagName::new("counter");

type Seen = Arc<Mutex<Vec<String>>>;

fn listen(db: &Db) -> Seen {
    let seen = Seen::default();
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

/// The statements seen since the last call, the driver's own transaction control left out (not commented).
fn taken(seen: &Seen) -> Vec<String> {
    let mut all = std::mem::take(&mut *seen.lock().unwrap());
    all.retain(|s| {
        !["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE"]
            .iter()
            .any(|p| s.starts_with(p))
    });
    all
}

async fn reset(db: &Db, ddl: &[&str]) -> Result<()> {
    db.clear_schema_cache();
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

// ---- the comment text (pure) -------------------------------------------------------------

#[test]
fn escape_matches_rails() {
    assert_eq!(escape_comment("app:foo"), "app:foo");
    assert_eq!(escape_comment("app='foo'"), "app='foo'");
    assert_eq!(
        escape_comment("*/; DROP TABLE USERS;/*"),
        "* /; DROP TABLE USERS;/ *"
    );
    assert_eq!(
        escape_comment("**//; DROP TABLE USERS;/*"),
        "** //; DROP TABLE USERS;/ *"
    );
    // A leading `/*` (with `+` and one space) and a trailing `*/` are stripped; other
    // whitespace stays, as the Rails regexp leaves it.
    assert_eq!(escape_comment("/* hi */"), "hi");
    assert_eq!(
        escape_comment("/*+ MAX_EXECUTION_TIME(1) */"),
        "MAX_EXECUTION_TIME(1)"
    );
    assert_eq!(escape_comment("  padded  "), "  padded  ");
}

#[test]
fn tags_sort_by_name_and_drop_nil() {
    let logs = QueryLogs::new()
        .application("app")
        .tag(Tag::Application)
        .tag(Tag::fixed(FOO, "b"))
        .tag(Tag::call(COUNTER, || None))
        .tag(Tag::Job);
    assert_eq!(
        logs.comment(&QueryContext::job("Mailer")).as_deref(),
        Some("/*application:app,foo:b,job:Mailer*/")
    );
    // No tag has a value: no comment, not an empty one.
    let empty = QueryLogs::new().tag(Tag::Controller);
    assert_eq!(empty.comment(&QueryContext::new()), None);
}

#[test]
fn sqlcommenter_encodes_values() {
    let logs = QueryLogs::new()
        .format(TagFormat::SqlCommenter)
        .tag(Tag::fixed(FOO, "Joe's Shack"))
        .tag(Tag::call(COUNTER, || Some(TagValue::Int(1234))));
    assert_eq!(
        logs.comment(&QueryContext::new()).as_deref(),
        Some("/*counter='1234',foo='Joe%27s%20Shack'*/")
    );
}

#[test]
fn context_values_are_typed_by_name() {
    let context = QueryContext::request("posts", "show")
        .with(FOO, "bar")
        .with(FOO, 7);
    let logs = QueryLogs::new()
        .tag(Tag::Controller)
        .tag(Tag::Action)
        .tag(Tag::context(FOO));
    assert_eq!(
        logs.comment(&context).as_deref(),
        Some("/*action:show,controller:posts,foo:7*/")
    );
}

// ---- behaviour on a database -------------------------------------------------------------

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    reset(db, ddl).await?;
    let seen = listen(db);
    Item::new()
        .set(Item::title, "one")
        .set(Item::owner, "o")
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::title, "two")
        .set(Item::owner, "o")
        .create()
        .on(db)
        .await?;
    taken(&seen);

    // ---- annotate on writes: the comment is last, as Rails writes it
    let updated = Item::query()
        .all_rows()
        .annotate("foo")
        .change()
        .set(Item::body, "same")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(updated, 2);
    let sql = taken(&seen);
    assert!(
        sql[0].starts_with("UPDATE \"ql_items\" SET \"body\" = "),
        "{sql:?}"
    );
    assert!(sql[0].ends_with(" /* foo */"), "{sql:?}");
    let deleted = Item::query()
        .annotate("a")
        .annotate("*/b")
        .filter(Item::title.eq("two"))
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(deleted, 1);
    let sql = taken(&seen);
    assert!(
        sql[0].starts_with("DELETE FROM \"ql_items\" WHERE"),
        "{sql:?}"
    );
    assert!(sql[0].ends_with(" /* a */ /* * /b */"), "{sql:?}");
    Item::new()
        .set(Item::title, "two")
        .set(Item::owner, "o")
        .create()
        .on(db)
        .await?;
    taken(&seen);

    // ---- query logs: every statement of the pool carries the comment
    db.set_query_logs(QueryLogs::new().application("blog").tag(Tag::Application));
    Item::query().all().on(db).await?;
    Item::new()
        .set(Item::title, "three")
        .create()
        .on(db)
        .await?;
    let sql = taken(&seen);
    assert!(
        sql.iter().all(|s| s.ends_with(" /*application:blog*/")),
        "{sql:?}"
    );
    assert!(sql.len() >= 2, "{sql:?}");

    // a handle carries a context; the original does not
    let request = db.with_query_context(QueryContext::request("posts", "index"));
    db.set_query_logs(
        QueryLogs::new()
            .application("blog")
            .prepend(true)
            .tag(Tag::Application)
            .tag(Tag::Controller)
            .tag(Tag::Action),
    );
    Item::query().all().on(&request).await?;
    Item::query().all().on(db).await?;
    let sql = taken(&seen);
    assert!(
        sql[0].starts_with("/*action:index,application:blog,controller:posts*/ SELECT "),
        "{sql:?}"
    );
    assert!(
        sql[1].starts_with("/*application:blog*/ SELECT "),
        "{sql:?}"
    );

    // a transaction taken from the handle keeps its context
    let tx = request.begin().await?;
    Item::query().all().on(&tx).await?;
    tx.commit().await?;
    let sql = taken(&seen);
    assert!(
        sql.iter()
            .any(|s| s.starts_with("/*action:index,application:blog,controller:posts*/ SELECT ")),
        "{sql:?}"
    );

    // the cache: one build per handle, reset by a new handle or a new configuration
    let counter = Arc::new(AtomicI64::new(0));
    let count = counter.clone();
    db.set_query_logs(
        QueryLogs::new()
            .cache(true)
            .tag(Tag::call(COUNTER, move || {
                Some(TagValue::Int(count.fetch_add(1, Ordering::Relaxed) + 1))
            })),
    );
    raw::execute("SELECT 1").run().on(db).await?;
    raw::execute("SELECT 1").run().on(db).await?;
    let fresh = db.with_query_context(QueryContext::new());
    raw::execute("SELECT 1").run().on(&fresh).await?;
    let sql = taken(&seen);
    assert_eq!(
        sql,
        vec![
            "SELECT 1 /*counter:1*/",
            "SELECT 1 /*counter:1*/",
            "SELECT 1 /*counter:2*/"
        ]
    );

    // the index read behind an unchanged-record check is internal: it is neither commented
    // nor reported, so the statements seen are the application's own
    db.set_query_logs(QueryLogs::new().application("blog").tag(Tag::Application));
    let four = Item::new().set(Item::title, "four").create().on(db).await?;
    taken(&seen);
    four.change().set(Item::body, "x").update().on(db).await?;
    let sql = taken(&seen);
    assert!(
        sql.iter().all(|s| s.ends_with("/*application:blog*/")),
        "{sql:?}"
    );

    db.clear_query_logs();
    raw::execute("SELECT 1").run().on(db).await?;
    assert_eq!(taken(&seen), vec!["SELECT 1"]);
    Ok(())
}

async fn cache_checks(db: &Db, ddl: &[&str]) -> Result<()> {
    reset(db, ddl).await?;
    let seen = listen(db);
    Item::new()
        .set(Item::title, "a")
        .set(Item::owner, "x")
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::title, "b")
        .set(Item::owner, "y")
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::title, "c")
        .set(Item::owner, "x")
        .create()
        .on(db)
        .await?;
    taken(&seen);

    let by_owner = StatementCache::<Item, (String,)>::new(|(owner,)| {
        Item::filter(Item::owner.eq(owner)).order(Item::id)
    });
    assert_eq!(
        by_owner.renders(),
        0,
        "nothing is rendered until the first call"
    );
    let x = by_owner.execute(("x".to_owned(),)).on(db).await?;
    let y = by_owner.execute(("y".to_owned(),)).on(db).await?;
    let x_again = by_owner.execute(("x".to_owned(),)).on(db).await?;
    assert_eq!(
        x.iter()
            .map(|i| i.title.clone().unwrap())
            .collect::<Vec<_>>(),
        ["a", "c"]
    );
    assert_eq!(y.len(), 1);
    assert_eq!(
        x_again.len(),
        2,
        "the values of one call do not reach the next"
    );
    assert_eq!(by_owner.renders(), 1, "one render for three statements");
    let sql = taken(&seen);
    assert_eq!(sql.len(), 3);
    assert!(
        sql.windows(2).all(|w| w[0] == w[1]),
        "the same text each time: {sql:?}"
    );

    // a parameter may be used twice, and by several types
    let either = StatementCache::<Item, (String, Id<Item>)>::new(|(title, id)| {
        Item::filter(Item::title.eq(title) | Item::id.eq(id)).order(Item::id)
    });
    let rows = either.execute(("a".to_owned(), Id::new(3))).on(db).await?;
    assert_eq!(rows.len(), 2);

    // an unused parameter is refused, not silently ignored
    let unused = StatementCache::<Item, (String,)>::new(|(_,)| Item::query());
    assert!(matches!(
        unused.execute(("x".to_owned(),)).on(db).await,
        Err(Error::Configuration(_))
    ));

    assert_eq!(by_owner.renders(), 1);
    Ok(())
}

async fn unique_checks(db: &Db, ddl: &[&str]) -> Result<()> {
    reset(db, ddl).await?;
    let seen = listen(db);
    let one = Item::new()
        .set(Item::title, "abc")
        .set(Item::owner, "o")
        .create()
        .on(db)
        .await?;
    taken(&seen);

    // No unique index: the check runs on an unchanged record (Rails queries too).
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 1);

    // A unique index on the column: unchanged means no query.
    raw::execute("CREATE UNIQUE INDEX ql_items_title ON ql_items (title)")
        .run()
        .on(db)
        .await?;
    db.clear_schema_cache();
    taken(&seen);
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 0);
    // changing the column, or a new record, still asks
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::title, "abc v2")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 1);
    let (_, count) = counted(
        &seen,
        Item::new().set(Item::title, "new").validate_with().on(db),
    )
    .await;
    assert_eq!(count, 1);
    // an explicit `case_sensitive` always asks
    let checked = CheckedItem::find(Id::new(*one.id.get())).on(db).await?;
    let (_, count) = counted(
        &seen,
        checked
            .change()
            .set(CheckedItem::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 1);

    // A partial index does not cover the rule
    raw::execute("DROP INDEX ql_items_title")
        .run()
        .on(db)
        .await?;
    raw::execute("CREATE UNIQUE INDEX ql_items_title ON ql_items (title) WHERE body IS NOT NULL")
        .run()
        .on(db)
        .await?;
    db.clear_schema_cache();
    taken(&seen);
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 1);

    // The schema read is cached until `clear_schema_cache`
    raw::execute("DROP INDEX ql_items_title")
        .run()
        .on(db)
        .await?;
    raw::execute("CREATE UNIQUE INDEX ql_items_title ON ql_items (title)")
        .run()
        .on(db)
        .await?;
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 1, "the cached read still says partial");
    db.clear_schema_cache();
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(count, 0);
    Ok(())
}

struct AddTitleIndex;
impl loco_orm::migrate::prelude::Change for AddTitleIndex {
    fn change(&self, s: &mut loco_orm::migrate::prelude::Schema) {
        s.add_index("ql_items", "title").unique();
    }
}

/// A migration run clears the schema cache (Rails does after each migration): an index it adds
/// changes whether the validation asks.
async fn migration_checks(db: &Db, ddl: &[&str]) -> Result<()> {
    reset(db, ddl).await?;
    let seen = listen(db);
    let one = Item::new().set(Item::title, "abc").create().on(db).await?;
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(
        count, 1,
        "no index yet: the check asks (and the empty index list is cached)"
    );
    let migrations =
        loco_orm::migrate::prelude::Migrations::new().add(1, "add_title_index", AddTitleIndex);
    loco_orm::migrate::Migrator::new(db, migrations)
        .up()
        .await?;
    let (_, count) = counted(
        &seen,
        one.clone()
            .change()
            .set(Item::body, "x")
            .validate_with()
            .on(db),
    )
    .await;
    assert_eq!(
        count, 0,
        "the migration cleared the cache; the unique index covers the rule"
    );
    raw::execute("DROP TABLE schema_migrations")
        .run()
        .on(db)
        .await
        .ok();
    Ok(())
}

async fn counted<Fut, T>(seen: &Seen, run: Fut) -> (T, usize)
where
    Fut: std::future::IntoFuture<Output = T>,
{
    taken(seen);
    let out = run.await;
    (out, taken(seen).len())
}

#[tokio::test]
async fn guide_query_logs() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn guide_statement_cache() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    cache_checks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn migration_clears_the_schema_cache() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    migration_checks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn guide_unique_index() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    unique_checks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ql_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    cache_checks(&db, &POSTGRES_DDL).await?;
    unique_checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(&db)
        .await?;
    migration_checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE ql_items").run().on(&db).await?;
    Ok(())
}

//! Unit B7-E (D159): one generic `transaction`, the `Writes<M>` bound, `Page` fields and
//! `map`, `sum` / `minimum` / `maximum` / `average`, `find_or_create_by` /
//! `create_or_find_by`, typed validation codes, error helpers, `Db::create_database` /
//! `drop_database` / `reset_key_sequence`. SQL snapshots for both dialects; behaviour on
//! SQLite always and PostgreSQL when `ORM_PG_URL` is set. The guide examples are the
//! `guide_*` functions (`docs/guide/querying.md` §pagination, §transactions, §calculations).

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{raw, ConnectOptions, Nested, Writes};
use loco_orm::{Dialect, Include};

#[model(table_name = "b7e_people")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

#[model(table_name = "b7e_posts")]
#[belongs_to(author: Person)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Person>,
    pub title: String,
}

#[model(table_name = "b7e_comments")]
#[belongs_to(post: Post)]
#[belongs_to(author: Person)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Id<Person>,
    pub body: String,
}

#[model(table_name = "b7e_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(uniqueness)]
    pub name: String,
    pub qty: i64,
}

/// A unique index and no `#[validate(uniqueness)]`: only the database refuses a duplicate.
#[model(table_name = "b7e_slugs")]
pub struct Slug {
    pub id: Id<Slug>,
    pub code: String,
}

#[model(table_name = "b7e_scores")]
pub struct Score {
    pub id: Id<Score>,
    pub points: i64,
    pub ratio: f64,
}

#[model(table_name = "b7e_rules")]
pub struct Rule {
    pub id: Id<Rule>,
    #[validate(presence)]
    pub a: Option<String>,
    #[validate(length(minimum = 3))]
    pub b: String,
    #[validate(length(maximum = 2))]
    pub c: String,
    #[validate(length(is = 2))]
    pub d: String,
    #[validate(range(min = 5))]
    pub e: i64,
    #[validate(range(max = 5))]
    pub f: i64,
    #[validate(inclusion = ["x".to_string()])]
    pub g: String,
    #[validate(exclusion = ["x".to_string()])]
    pub h: String,
    #[validate(absence)]
    pub i: Option<String>,
    #[validate(uniqueness)]
    pub j: String,
}

const SQLITE_DDL: [&str; 8] = [
    "CREATE TABLE IF NOT EXISTS b7e_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS b7e_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS b7e_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, author_id INTEGER NOT NULL, body TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS b7e_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, qty INTEGER NOT NULL)",
    "CREATE TABLE IF NOT EXISTS b7e_scores (id INTEGER PRIMARY KEY AUTOINCREMENT, points INTEGER NOT NULL, ratio REAL NOT NULL)",
    "CREATE TABLE IF NOT EXISTS b7e_rules (id INTEGER PRIMARY KEY AUTOINCREMENT, a TEXT, b TEXT NOT NULL, c TEXT NOT NULL, d TEXT NOT NULL, e INTEGER NOT NULL, f INTEGER NOT NULL, g TEXT NOT NULL, h TEXT NOT NULL, i TEXT, j TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS b7e_slugs (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL UNIQUE)",
    "SELECT 1",
];

const POSTGRES_DDL: [&str; 15] = [
    "DROP TABLE IF EXISTS b7e_comments",
    "DROP TABLE IF EXISTS b7e_posts",
    "DROP TABLE IF EXISTS b7e_people",
    "DROP TABLE IF EXISTS b7e_tags",
    "DROP TABLE IF EXISTS b7e_scores",
    "DROP TABLE IF EXISTS b7e_rules",
    "DROP TABLE IF EXISTS b7e_slugs",
    "CREATE TABLE b7e_people (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7e_posts (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
    "CREATE TABLE b7e_comments (id bigserial PRIMARY KEY, post_id bigint NOT NULL, author_id bigint NOT NULL, body text NOT NULL)",
    "CREATE TABLE b7e_tags (id bigserial PRIMARY KEY, name text NOT NULL UNIQUE, qty bigint NOT NULL)",
    "CREATE TABLE b7e_scores (id bigserial PRIMARY KEY, points bigint NOT NULL, ratio double precision NOT NULL)",
    "CREATE TABLE b7e_rules (id bigserial PRIMARY KEY, a text, b text NOT NULL, c text NOT NULL, d text NOT NULL, e bigint NOT NULL, f bigint NOT NULL, g text NOT NULL, h text NOT NULL, i text, j text NOT NULL)",
    "CREATE TABLE b7e_slugs (id bigserial PRIMARY KEY, code text NOT NULL UNIQUE)",
    "SELECT 1",
];

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn aggregate_sql() {
    snap(
        "sum",
        |d| Tag::query().select((sum(Tag::qty),)).to_sql(d),
        r#"SELECT CAST(SUM("b7e_tags"."qty") AS BIGINT) FROM "b7e_tags""#,
        r#"SELECT CAST(SUM("b7e_tags"."qty") AS BIGINT) FROM "b7e_tags""#,
    );
    snap(
        "min max",
        |d| {
            Tag::query()
                .select((min(Tag::qty), max(Tag::qty)))
                .to_sql(d)
        },
        r#"SELECT MIN("b7e_tags"."qty"), MAX("b7e_tags"."qty") FROM "b7e_tags""#,
        r#"SELECT MIN("b7e_tags"."qty"), MAX("b7e_tags"."qty") FROM "b7e_tags""#,
    );
}

/// Run `SQL` of an aggregate call through the statement hook, to snapshot what is sent.
async fn statements(
    db: &Db,
    url: &str,
    run: impl AsyncFnOnce(&Db) -> Result<()>,
) -> Result<Vec<String>> {
    let _ = db;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let hooked = Db::connect_with(ConnectOptions::new(url).on_statement(move |event| {
        sink.lock().unwrap().push(event.sql().to_owned());
    }))
    .await?;
    run(&hooked).await?;
    let out = seen.lock().unwrap().clone();
    Ok(out)
}

async fn setup(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

async fn add_tag(db: &impl Writes<Tag>, name: &str, qty: i64) -> Result<Tag> {
    Tag::new()
        .set(Tag::name, name)
        .set(Tag::qty, qty)
        .create()
        .on(db)
        .await
}

#[derive(Debug)]
#[allow(dead_code)]
enum AppError {
    #[expect(
        dead_code,
        reason = "carried so `?` can convert an ORM error; the test only matches `Deliberate`"
    )]
    Orm(loco_orm::Error),
    Deliberate,
}

impl From<loco_orm::Error> for AppError {
    fn from(error: loco_orm::Error) -> Self {
        Self::Orm(error)
    }
}

/// Guide §transactions: one verb, the block's error type is yours.
async fn guide_transaction(db: &Db) -> Result<()> {
    let outcome: std::result::Result<(), AppError> = db
        .transaction(async |tx| {
            add_tag(tx, "lost", 1).await?;
            Err(AppError::Deliberate)
        })
        .await;
    assert!(matches!(outcome, Err(AppError::Deliberate)));
    assert_eq!(
        Tag::query()
            .filter(Tag::name.eq("lost"))
            .count()
            .on(db)
            .await?,
        0
    );
    // Without an error type of your own the block fails with `loco_orm::Error`.
    let kept: Tag = db
        .transaction(async |tx| add_tag(tx, "kept", 2).await)
        .await?;
    assert_eq!(kept.name, "kept");
    // A block inside a block is a savepoint; the same verb.
    db.transaction(async |tx| {
        tx.transaction(async |sp| add_tag(sp, "nested", 3).await)
            .await?;
        Ok::<_, loco_orm::Error>(())
    })
    .await?;
    Ok(())
}

async fn transaction_with_app_error(db: &Db) -> Result<()> {
    guide_transaction(db).await?;
    assert_eq!(Tag::query().count().on(db).await?, 2);
    Ok(())
}

async fn writes_bound_accepts_pool_and_tx(db: &Db) -> Result<()> {
    // The model has a `#[validate(uniqueness)]` rule, so its write needs a transaction: the
    // pool opens one itself, a transaction is one already.
    add_tag(db, "pool", 1).await?;
    db.transaction(async |tx| add_tag(tx, "tx", 1).await.map(|_| ()))
        .await?;
    let taken = add_tag(db, "pool", 1).await.unwrap_err();
    assert!(taken
        .validation()
        .is_some_and(|v| v.has_kind(Tag::name, &ErrorKind::Taken)));
    Ok(())
}

/// Guide §pagination.
async fn guide_pagination(db: &Db) -> Result<()> {
    for n in 1..=5 {
        add_tag(db, &format!("t{n}"), n).await?;
    }
    let page: Page<Tag> = Tag::query().order(Tag::id).paginate(2, 2).on(db).await?;
    assert_eq!(
        (
            page.page,
            page.page_size,
            page.total_items,
            page.total_pages
        ),
        (2, 2, 5, 3)
    );
    let names: Page<String> = page.map(|tag| tag.name);
    assert_eq!(names.items, ["t3", "t4"]);
    assert_eq!((names.page, names.total_items), (2, 5));
    Ok(())
}

async fn paginate_clamps_zero(db: &Db) -> Result<()> {
    for n in 1..=3 {
        add_tag(db, &format!("t{n}"), n).await?;
    }
    let page = Tag::query().order(Tag::id).paginate(0, 0).on(db).await?;
    assert_eq!(
        (
            page.page,
            page.page_size,
            page.items.len(),
            page.total_pages
        ),
        (1, 1, 1, 3)
    );
    let beyond = Tag::query().order(Tag::id).paginate(9, 2).on(db).await?;
    assert_eq!((beyond.items.len(), beyond.total_items), (0, 3));
    let none = Tag::query()
        .filter(Tag::qty.gt(100))
        .paginate(1, 5)
        .on(db)
        .await?;
    assert_eq!((none.total_items, none.total_pages), (0, 0));
    Ok(())
}

/// Guide §calculations.
async fn guide_calculations(db: &Db) -> Result<()> {
    assert_eq!(Score::query().sum(Score::points).on(db).await?, Some(0));
    assert_eq!(Score::query().minimum(Score::points).on(db).await?, None);
    assert_eq!(Score::query().average(Score::points).on(db).await?, None);
    for (points, ratio) in [(2, 0.5), (4, 1.5), (9, 2.0)] {
        Score::new()
            .set(Score::points, points)
            .set(Score::ratio, ratio)
            .create()
            .on(db)
            .await?;
    }
    assert_eq!(Score::query().sum(Score::points).on(db).await?, Some(15));
    assert_eq!(Score::query().minimum(Score::points).on(db).await?, Some(2));
    assert_eq!(Score::query().maximum(Score::points).on(db).await?, Some(9));
    assert_eq!(
        Score::query().average(Score::points).on(db).await?,
        Some(5.0)
    );
    assert_eq!(Score::query().sum(Score::ratio).on(db).await?, Some(4.0));
    // Only the matching rows; an order on the query does not break the aggregate.
    let big = || Score::query().filter(Score::points.gt(2)).order(Score::id);
    assert_eq!(big().sum(Score::points).on(db).await?, Some(13));
    assert_eq!(big().maximum(Score::ratio).on(db).await?, Some(2.0));
    // Rails keeps the limit and offset on the one-row aggregate statement
    // (`execute_simple_calculation`): an offset leaves no row (a zero sum), a limit of one keeps it.
    assert_eq!(
        Score::query()
            .limit(1)
            .offset(1)
            .sum(Score::points)
            .on(db)
            .await?,
        Some(0)
    );
    assert_eq!(
        Score::query().limit(1).sum(Score::points).on(db).await?,
        Some(15)
    );
    Ok(())
}

async fn select_one_tuple(db: &Db) -> Result<()> {
    add_tag(db, "one", 7).await?;
    add_tag(db, "two", 8).await?;
    let (total,): (Option<i64>,) = Tag::query().select((sum(Tag::qty),)).one().on(db).await?;
    assert_eq!(total, Some(15));
    let names: Vec<(String,)> = Tag::query()
        .order(Tag::id)
        .select((Tag::name,))
        .all()
        .on(db)
        .await?;
    assert_eq!(names, [("one".to_owned(),), ("two".to_owned(),)]);
    Ok(())
}

async fn find_or_create_by_reports_created(db: &Db) -> Result<()> {
    let (made, created) = Tag::query()
        .find_or_create_by(
            Tag::name.eq("x"),
            Tag::new().set(Tag::qty, 1).set(Tag::name, "x"),
        )
        .on(db)
        .await?;
    assert!(created);
    let (found, created) = Tag::query()
        .find_or_create_by(
            Tag::name.eq("x"),
            Tag::new().set(Tag::qty, 9).set(Tag::name, "x"),
        )
        .on(db)
        .await?;
    assert!(!created);
    assert_eq!((found.id, found.qty), (made.id, 1));
    Ok(())
}

async fn create_or_find_by_under_unique_violation(db: &Db) -> Result<()> {
    let (made, created) = Tag::query()
        .create_or_find_by(
            Tag::name.eq("y"),
            Tag::new().set(Tag::qty, 1).set(Tag::name, "y"),
        )
        .on(db)
        .await?;
    assert!(created);
    // The row exists and the model validates `unique`: Rails' `create` returns the invalid record
    // without raising, so `create_or_find_by` reads nothing back (D1893); here that is the
    // validation error, and an enclosing transaction is still usable.
    db.transaction(async |tx| {
        let refused = Tag::query()
            .create_or_find_by(
                Tag::name.eq("y"),
                Tag::new().set(Tag::qty, 2).set(Tag::name, "y"),
            )
            .on(tx)
            .await;
        assert!(
            refused
                .as_ref()
                .err()
                .is_some_and(|e| e.validation().is_some()),
            "{refused:?}"
        );
        assert_eq!(Tag::query().count().on(tx).await?, 1);
        Ok::<_, loco_orm::Error>(())
    })
    .await?;
    let _ = made;
    // An index-only unique column, inside a transaction: the refused insert must not abort
    // it (on PostgreSQL), so a later statement in the same transaction still runs.
    Slug::new().set(Slug::code, "same").create().on(db).await?;
    db.transaction(async |tx| {
        let (found, created) = Slug::query()
            .create_or_find_by(Slug::code.eq("same"), Slug::new().set(Slug::code, "same"))
            .on(tx)
            .await?;
        assert!(!created);
        assert_eq!(found.code, "same");
        let (fresh, created) = Slug::query()
            .create_or_find_by(Slug::code.eq("other"), Slug::new().set(Slug::code, "other"))
            .on(tx)
            .await?;
        assert!(created);
        assert_eq!(Slug::query().count().on(tx).await?, 2);
        let _ = fresh;
        Ok::<_, loco_orm::Error>(())
    })
    .await?;
    assert_eq!(Slug::query().count().on(db).await?, 2);
    // The same through the database's own unique index, past the validation.
    raw::execute("INSERT INTO b7e_tags (name, qty) VALUES ('z', 1)")
        .run()
        .on(db)
        .await?;
    let violation = Tag::new()
        .set(Tag::name, "z")
        .set(Tag::qty, 2)
        .skip_validation()
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(violation.is_unique_violation());
    Ok(())
}

async fn error_clone_and_predicates(db: &Db) -> Result<()> {
    let missing = Tag::find(Id::<Tag>::new(404)).on(db).await.unwrap_err();
    let copy = missing.clone();
    assert!(copy.is_not_found() && missing.is_not_found());
    assert!(!copy.is_unique_violation() && copy.validation().is_none());
    add_tag(db, "dup", 1).await?;
    let taken = add_tag(db, "dup", 1).await.unwrap_err();
    assert!(taken.validation().is_some());
    Ok(())
}

async fn validation_details_codes(db: &Db) -> Result<()> {
    raw::execute("INSERT INTO b7e_rules (b, c, d, e, f, g, h, j) VALUES ('bbbb','c','dd',5,5,'x','y','taken')")
        .run().on(db)
        .await?;
    let error = Rule::new()
        .set(Rule::a, None::<String>)
        .set(Rule::b, "b")
        .set(Rule::c, "ccc")
        .set(Rule::d, "d")
        .set(Rule::e, 1)
        .set(Rule::f, 9)
        .set(Rule::g, "not")
        .set(Rule::h, "x")
        .set(Rule::i, Some("present".to_owned()))
        .set(Rule::j, "taken")
        .create()
        .on(db)
        .await
        .unwrap_err();
    let errors = error.validation().expect("a validation error");
    let codes: Vec<(&str, &str)> = errors
        .details()
        .map(|(name, kind, _)| (name, kind.code()))
        .collect();
    for expected in [
        ("a", "blank"),
        ("b", "too_short"),
        ("c", "too_long"),
        ("d", "wrong_length"),
        ("e", "greater_than_or_equal_to"),
        ("f", "less_than_or_equal_to"),
        ("g", "inclusion"),
        ("h", "exclusion"),
        ("i", "present"),
        ("j", "taken"),
    ] {
        assert!(codes.contains(&expected), "{expected:?} in {codes:?}");
    }
    assert!(errors.has_kind(Rule::j, &ErrorKind::Taken));
    assert!(!errors.has_kind(Rule::j, &ErrorKind::Blank));
    // The codes with no rule of their own.
    assert_eq!(ErrorKind::Invalid.code(), "invalid");
    assert_eq!(ErrorKind::Custom.code(), "custom");
    let mut own = loco_orm::error::ValidationErrors::new();
    own.add(Rule::a, "my words");
    assert_eq!(
        own.details()
            .map(|(_, k, m)| (k.code(), m))
            .collect::<Vec<_>>(),
        [("custom", "my words")]
    );
    Ok(())
}

#[test]
fn nested_alias_names_the_loaded_type() {
    // The blog's `Detail`, spelled with the alias, is the same type as the long form.
    type Short = post::With<(post::author, Nested<post::comments, (comment::author,)>)>;
    type Long = post::With<(
        post::author,
        Include<post::comments, (Include<comment::author>, ())>,
    )>;
    fn same(value: Short) -> Long {
        value
    }
    let _ = same;
}

const SQLITE_FILE_URL: &str = "sqlite://";

#[tokio::test]
async fn create_and_drop_database_sqlite() -> Result<()> {
    let dir = scratch::path(format!("b7e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("{SQLITE_FILE_URL}{}/scratch.sqlite3", dir.display());
    assert!(Db::create_database(&url, None).await?);
    assert!(!Db::create_database(&url, None).await?);
    assert!(dir.join("scratch.sqlite3").exists());
    assert!(Db::drop_database(&url).await?);
    assert!(!Db::drop_database(&url).await?);
    assert!(!dir.join("scratch.sqlite3").exists());
    std::fs::remove_dir_all(&dir).unwrap();
    Ok(())
}

#[tokio::test]
async fn create_and_drop_database_postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("b7e_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let (base, _) = url.rsplit_once('/').unwrap();
    let scratch = format!("{base}/b7e_scratch_{}", std::process::id());
    let _ = Db::drop_database(&scratch).await?;
    // A percent-encoded name is decoded: `b7e%5Fencoded` is the database `b7e_encoded`.
    let encoded = format!("{base}/b7e%5Fencoded_{}", std::process::id());
    let plain = format!("{base}/b7e_encoded_{}", std::process::id());
    assert!(Db::create_database(&encoded, None).await?);
    Db::connect(&plain).await?.ping().await?;
    assert!(Db::drop_database(&encoded).await?);
    assert!(Db::create_database(&scratch, None).await?);
    assert!(!Db::create_database(&scratch, None).await?);
    Db::connect(&scratch).await?.ping().await?;
    assert!(Db::drop_database(&scratch).await?);
    assert!(!Db::drop_database(&scratch).await?);
    Ok(())
}

#[tokio::test]
async fn db_debug_hides_password() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let shown = format!("{db:?}");
    assert!(shown.contains("Sqlite") && shown.contains("Db"), "{shown}");
    assert!(!shown.contains("sqlite::memory:"));
    if let Ok(url) = crate::common::pg_server_url() {
        let pg = Db::connect(&url).await?;
        let shown = format!("{pg:?}");
        assert!(
            shown.contains("Postgres") && !shown.contains("orm:orm"),
            "{shown}"
        );
    }
    Ok(())
}

async fn reset_key_sequence_after_explicit_keys(db: &Db) -> Result<()> {
    // Rows with explicit keys leave a PostgreSQL sequence behind; resetting moves it on.
    raw::execute("INSERT INTO b7e_tags (id, name, qty) VALUES (10, 'ten', 1), (20, 'twenty', 2)")
        .run()
        .on(db)
        .await?;
    db.reset_key_sequence::<Tag>().await?;
    let next = add_tag(db, "next", 3).await?;
    assert_eq!(*next.id.get(), 21);
    // Empty table: nothing to move to, and no error.
    raw::execute("DELETE FROM b7e_scores").run().on(db).await?;
    db.reset_key_sequence::<Score>().await?;
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    macro_rules! fresh {
        ($check:ident) => {{
            setup(db, ddl).await?;
            raw::execute("DELETE FROM b7e_tags").run().on(db).await?;
            raw::execute("DELETE FROM b7e_scores").run().on(db).await?;
            raw::execute("DELETE FROM b7e_rules").run().on(db).await?;
            raw::execute("DELETE FROM b7e_slugs").run().on(db).await?;
            $check(db).await?;
        }};
    }
    fresh!(transaction_with_app_error);
    fresh!(writes_bound_accepts_pool_and_tx);
    fresh!(guide_pagination);
    fresh!(paginate_clamps_zero);
    fresh!(guide_calculations);
    fresh!(select_one_tuple);
    fresh!(find_or_create_by_reports_created);
    fresh!(create_or_find_by_under_unique_violation);
    fresh!(error_clone_and_predicates);
    fresh!(validation_details_codes);
    Ok(())
}

/// Run `make` on a thread with a large stack: the checks are one long async function, and a debug
/// build lays its whole state machine out on the test thread's 2 MiB stack.
fn on_big_stack<Fut>(make: impl FnOnce() -> Fut + Send + 'static) -> Result<()>
where
    Fut: std::future::Future<Output = Result<()>>,
{
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(make())
        })
        .expect("thread")
        .join()
        .expect("the checks panicked")
}

#[test]
fn sqlite() -> Result<()> {
    on_big_stack(sqlite_run)
}

async fn sqlite_run() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL)).await?;
    // SQLite numbers from MAX(rowid): the reset does nothing and the insert still works.
    db.reset_key_sequence::<Tag>().await?;
    Ok(())
}

#[test]
fn postgres() -> Result<()> {
    on_big_stack(postgres_run)
}

async fn postgres_run() -> Result<()> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("b7e_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL)).await?;
    setup(&db, &POSTGRES_DDL).await?;
    reset_key_sequence_after_explicit_keys(&db).await?;
    // What the reset sends (the sequence is found by name, never guessed).
    let sent = statements(&db, &url, async |hooked| {
        hooked.reset_key_sequence::<Tag>().await
    })
    .await?;
    assert_eq!(
        sent,
        [
            r#"SELECT setval(pg_get_serial_sequence($1, $2), COALESCE(MAX("id"), 1), MAX("id") IS NOT NULL) FROM "b7e_tags""#
        ]
    );
    for table in [
        "comments", "posts", "people", "tags", "scores", "rules", "slugs",
    ] {
        raw::execute(&format!("DROP TABLE b7e_{table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}

//! Deferred-audit rows with no native Rust test (unit CW/TS): PostgreSQL timestamp infinity and
//! BC round trips, SQLite quoting, and the `ar/adapter_test` rows (table alias, select methods
//! over a relation, retry, invalidated transactions). SQLite always; PostgreSQL when
//! `ORM_PG_URL` is set, else the PostgreSQL run is skipped.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use chrono::{NaiveDate, TimeZone, Utc};
use loco_orm::error::Dialect;
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::raw::quoting::quote;
use loco_orm::types::Bind;
use loco_orm::{alias, Retry, TxOptions};

/// The PostgreSQL tests share fixed table names (`cw_ts_*`), so they take turns.
static PG_LOCK: scratch::Serial = scratch::Serial::new("cw_ts_quoting_adapter_PG_LOCK");

fn pg_url(test: &str) -> Option<String> {
    let url = crate::common::pg_url().ok();
    if url.is_none() {
        eprintln!(
            "cw_ts_quoting_adapter::{test}: ORM_PG_URL is not set; the Postgres run is skipped"
        );
    }
    url
}

async fn run_ddl(db: &Db, ddl: &[&str]) -> Result<()> {
    for sql in ddl {
        raw::execute(sql).run().on(db).await?;
    }
    Ok(())
}

// ----- (a) pg/timestamp ----------------------------------------------------------------

#[model(table_name = "cw_ts_stamps")]
pub struct Stamp {
    pub id: Id<Stamp>,
    pub name: String,
    pub at: Option<Infinitable<NaiveDateTime>>,
    pub tz: Option<Infinitable<Timestamp>>,
}

const fn naive(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(10, 20, 30)
        .unwrap()
}

fn utc(y: i32, m: u32, d: u32) -> Timestamp {
    Utc.from_utc_datetime(&naive(y, m, d))
}

async fn stamps(url: &str) -> Result<Db> {
    let db = Db::connect(url).await?;
    run_ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_ts_stamps CASCADE",
            "CREATE TABLE cw_ts_stamps (id bigserial PRIMARY KEY, name text NOT NULL, \
             at timestamp, tz timestamptz)",
        ],
    )
    .await?;
    Ok(db)
}

/// Rails `PostgresqlTimestampFixtureTest#test_load_infinity_and_beyond`: `'infinity'::timestamp`
/// and `'-infinity'::timestamp` read as infinite values, for both timestamp kinds.
#[tokio::test]
async fn pg_timestamp_test_load_infinity_and_beyond() -> Result<()> {
    let Some(url) = pg_url("load_infinity_and_beyond") else {
        return Ok(());
    };
    let _turn = PG_LOCK.lock().await;
    let db = Db::connect(&url).await?;
    let (pos,): (Infinitable<NaiveDateTime>,) =
        raw::query("select 'infinity'::timestamp as legacy_updated_at")
            .one()
            .on(&db)
            .await?;
    assert_eq!(pos, Infinitable::Infinity);
    let (neg,): (Infinitable<NaiveDateTime>,) =
        raw::query("select '-infinity'::timestamp as legacy_updated_at")
            .one()
            .on(&db)
            .await?;
    assert_eq!(neg, Infinitable::NegInfinity);
    assert!(neg < Infinitable::Finite(naive(2000, 1, 1)));
    let (pos,): (Infinitable<Timestamp>,) = raw::query("select 'infinity'::timestamptz")
        .one()
        .on(&db)
        .await?;
    assert_eq!(pos, Infinitable::Infinity);
    let (neg,): (Infinitable<Timestamp>,) = raw::query("select '-infinity'::timestamptz")
        .one()
        .on(&db)
        .await?;
    assert_eq!(neg, Infinitable::NegInfinity);
    Ok(())
}

/// Rails `PostgresqlTimestampFixtureTest#test_save_infinity_and_beyond`: saving `Infinity` and
/// `-Infinity` and reading the record back gives the same values.
#[tokio::test]
async fn pg_timestamp_test_save_infinity_and_beyond() -> Result<()> {
    let Some(url) = pg_url("save_infinity_and_beyond") else {
        return Ok(());
    };
    let _turn = PG_LOCK.lock().await;
    let db = stamps(&url).await?;
    for (name, at, tz) in [
        ("pos", Infinitable::Infinity, Infinitable::Infinity),
        ("neg", Infinitable::NegInfinity, Infinitable::NegInfinity),
    ] {
        let s = Stamp::new()
            .set(Stamp::name, name)
            .set(Stamp::at, at)
            .set(Stamp::tz, tz)
            .create()
            .on(&db)
            .await?;
        assert_eq!(s.at, Some(at), "{name} returned by create");
        let found = Stamp::find(s.id).on(&db).await?;
        assert_eq!(found.at, Some(at), "{name} naive");
        assert_eq!(found.tz, Some(tz), "{name} timestamptz");
    }
    // The database really holds an infinity, not a sentinel date.
    let (n,): (i64,) =
        raw::query("SELECT count(*) FROM cw_ts_stamps WHERE at = 'infinity' AND tz = 'infinity'")
            .one()
            .on(&db)
            .await?;
    assert_eq!(n, 1);
    Ok(())
}

async fn bc_round_trip(url: &str, name: &str, y: i32, m: u32, d: u32) -> Result<()> {
    let db = stamps(url).await?;
    let s = Stamp::new()
        .set(Stamp::name, name)
        .set(Stamp::at, Infinitable::Finite(naive(y, m, d)))
        .set(Stamp::tz, Infinitable::Finite(utc(y, m, d)))
        .create()
        .on(&db)
        .await?;
    let found = Stamp::query()
        .filter(Stamp::name.eq(name))
        .sole()
        .on(&db)
        .await?;
    assert_eq!(found.id, s.id);
    assert_eq!(found.at, Some(Infinitable::Finite(naive(y, m, d))), "naive");
    assert_eq!(
        found.tz,
        Some(Infinitable::Finite(utc(y, m, d))),
        "timestamptz"
    );
    Ok(())
}

/// Rails `test_bc_timestamp`: `Time.new(0) - 1.week` (chrono year 0 is 1 BC) survives a save.
#[tokio::test]
async fn pg_timestamp_test_bc_timestamp() -> Result<()> {
    let Some(url) = pg_url("bc_timestamp") else {
        return Ok(());
    };
    let _turn = PG_LOCK.lock().await;
    // 0000-01-01 minus a week.
    bc_round_trip(&url, "aaron", -1, 12, 25).await
}

/// Rails `test_bc_timestamp_leap_year`: `Time.utc(-4, 2, 29)`.
#[tokio::test]
async fn pg_timestamp_test_bc_timestamp_leap_year() -> Result<()> {
    let Some(url) = pg_url("bc_timestamp_leap_year") else {
        return Ok(());
    };
    let _turn = PG_LOCK.lock().await;
    bc_round_trip(&url, "taihou", -4, 2, 29).await
}

/// Rails `test_bc_timestamp_year_zero`: `Time.utc(0, 4, 7)`.
#[tokio::test]
async fn pg_timestamp_test_bc_timestamp_year_zero() -> Result<()> {
    let Some(url) = pg_url("bc_timestamp_year_zero") else {
        return Ok(());
    };
    let _turn = PG_LOCK.lock().await;
    bc_round_trip(&url, "yahagi", 0, 4, 7).await
}

// ----- (b) sqlite/quoting --------------------------------------------------------------

/// Rails `SQLite3QuotingTest#test_quoting_binary_strings`: the bytes of an ASCII-8BIT "hello"
/// quote as the plain literal `'hello'`, and the literal reads back from SQLite as `hello`.
#[tokio::test]
async fn sqlite3_quoting_test_quoting_binary_strings() -> Result<()> {
    let bytes: &[u8] = b"hello";
    let value = String::from_utf8(bytes.to_vec()).unwrap();
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(quote(&Bind::Text(value.clone()), dialect)?, "'hello'");
    }
    let db = Db::connect("sqlite::memory:").await?;
    let (got,): (String,) = raw::query("SELECT 'hello'").one().on(&db).await?;
    assert_eq!(got.as_bytes(), bytes);
    Ok(())
}

/// Rails `SQLite3QuotingTest#test_quoted_time_normalizes_date_qualified_time`: a time carrying
/// 2018-03-11 quotes with the date 2000-01-01. A `Time` here has no date at all, so the date
/// of the instant it came from cannot leak into the literal.
#[tokio::test]
async fn sqlite3_quoting_test_quoted_time_normalizes_date_qualified_time() -> Result<()> {
    let value = NaiveDate::from_ymd_opt(2018, 3, 11)
        .unwrap()
        .and_hms_micro_opt(12, 30, 0, 999_999)
        .unwrap();
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(
            quote(&Bind::Time(value.time()), dialect)?,
            "'2000-01-01 12:30:00.999999'"
        );
    }
    Ok(())
}

// ----- (c) ar/adapter_test -------------------------------------------------------------

#[model(table_name = "cw_ts_authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "cw_ts_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "cw_ts_staff")]
pub struct Staff {
    pub id: Id<Staff>,
    pub manager_id: Option<Id<Staff>>,
    pub boss_id: Option<Id<Staff>>,
    pub name: String,
}

alias!(Manager = Staff as "managers");
alias!(Boss = Staff as "bosses");

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE cw_ts_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE cw_ts_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES cw_ts_authors(id), title TEXT NOT NULL, body TEXT NOT NULL)",
    "CREATE TABLE cw_ts_staff (id INTEGER PRIMARY KEY AUTOINCREMENT, manager_id INTEGER, \
     boss_id INTEGER, name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS cw_ts_posts CASCADE",
    "DROP TABLE IF EXISTS cw_ts_authors CASCADE",
    "DROP TABLE IF EXISTS cw_ts_staff CASCADE",
    "CREATE TABLE cw_ts_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE cw_ts_posts (id bigserial PRIMARY KEY, \
     author_id bigint NOT NULL REFERENCES cw_ts_authors(id), title text NOT NULL, body text NOT NULL)",
    "CREATE TABLE cw_ts_staff (id bigserial PRIMARY KEY, manager_id bigint, boss_id bigint, \
     name text NOT NULL)",
];

/// Both dialects: SQLite always, PostgreSQL when configured. `f` gets a fresh schema.
macro_rules! on_both {
    ($name:literal, $f:expr) => {{
        let sqlite = Db::connect("sqlite::memory:").await?;
        run_ddl(&sqlite, &SQLITE_DDL).await?;
        $f(sqlite).await?;
        if let Some(url) = pg_url($name) {
            let _turn = PG_LOCK.lock().await;
            let pg = Db::connect(&url).await?;
            run_ddl(&pg, &POSTGRES_DDL).await?;
            $f(pg).await?;
        }
        Ok(())
    }};
}

/// Rails `test_table_alias` (`table_alias_for` shortens and de-dots a table's alias). Typed:
/// a table joined twice under explicit aliases keeps each alias in the statement, and
/// each alias reads its own row.
#[tokio::test]
async fn adapter_test_table_alias() -> Result<()> {
    async fn check(db: Db) -> Result<()> {
        let boss = Staff::new()
            .set(Staff::name, "Ada")
            .create()
            .on(&db)
            .await?;
        let manager = Staff::new()
            .set(Staff::name, "Grace")
            .create()
            .on(&db)
            .await?;
        Staff::new()
            .set(Staff::name, "Linus")
            .set(Staff::manager_id, manager.id)
            .set(Staff::boss_id, boss.id)
            .create()
            .on(&db)
            .await?;
        let q = || {
            Staff::query()
                .join_as::<Manager, _, _>(Manager::col(Staff::id).eq(Staff::manager_id))
                .join_as::<Boss, _, _>(Boss::col(Staff::id).eq(Staff::boss_id))
                .select((
                    Staff::name,
                    Manager::col(Staff::name),
                    Boss::col(Staff::name),
                ))
        };
        for d in [Dialect::Sqlite, Dialect::Postgres] {
            let sql = q().to_sql(d)?;
            assert!(sql.contains(r#" "managers" ON "#), "{sql}");
            assert!(sql.contains(r#" "bosses" ON "#), "{sql}");
        }
        let rows: Vec<(String, String, String)> = q().all().on(&db).await?;
        assert_eq!(
            rows,
            [("Linus".to_owned(), "Grace".to_owned(), "Ada".to_owned())]
        );
        Ok(())
    }
    on_both!("adapter_test_table_alias", check)
}

async fn select_methods(db: &Db, assoc: bool) -> Result<()> {
    let author = Author::new()
        .set(Author::name, "john")
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::author_id, author.id)
        .set(Post::title, "foo")
        .set(Post::body, "bar")
        .create()
        .on(db)
        .await?;
    // A post of another author and another title must not leak in.
    let other = Author::new()
        .set(Author::name, "jane")
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::author_id, other.id)
        .set(Post::title, "foo")
        .set(Post::body, "x")
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::author_id, author.id)
        .set(Post::title, "nope")
        .set(Post::body, "x")
        .create()
        .on(db)
        .await?;
    let query = || {
        if assoc {
            author
                .related(Author::posts)
                .filter(Post::title.eq("foo"))
                .select(Post::title)
        } else {
            Post::query()
                .filter(Post::title.eq("foo"))
                .filter(Post::body.eq("bar"))
                .select(Post::title)
        }
    };
    // select_one / select_all / select_value / select_values.
    assert_eq!(query().first().on(db).await?, Some("foo".to_owned()));
    let all: Vec<String> = query().all().on(db).await?;
    assert_eq!(all, ["foo"]);
    assert_eq!(query().one().on(db).await?, "foo");
    Ok(())
}

/// Rails `test_select_methods_passing_a_association_relation`:
/// `author.posts.where(title: "foo").select(:title)` through `select_one/all/value/values`.
#[tokio::test]
async fn adapter_test_select_methods_passing_a_association_relation() -> Result<()> {
    on_both!("select_methods_association_relation", async |db: Db| {
        select_methods(&db, true).await
    })
}

/// Rails `test_select_methods_passing_a_relation`: `Post.where(title: "foo").select(:title)`.
#[tokio::test]
async fn adapter_test_select_methods_passing_a_relation() -> Result<()> {
    on_both!("select_methods_relation", async |db: Db| select_methods(
        &db, false
    )
    .await)
}

async fn tally_table(db: &Db, name: &str) -> Result<()> {
    run_ddl(
        db,
        &[
            &format!("DROP TABLE IF EXISTS {name}"),
            &format!("CREATE TABLE {name} (id INTEGER PRIMARY KEY, n INTEGER NOT NULL)"),
        ],
    )
    .await
}

async fn tally(db: &Db, name: &str) -> Result<i64> {
    let (n,): (i64,) = raw::query(&format!("SELECT count(*) FROM {name}"))
        .one()
        .on(db)
        .await?;
    Ok(n)
}

/// Rails `test_can_reconnect_and_retry_queries_under_limit_when_retry_deadline_is_set`:
/// a block that fails twice with a retryable error runs again, each time in a new transaction,
/// and only the last attempt's writes remain.
#[tokio::test]
async fn adapter_test_retry_under_limit_reruns_the_block() -> Result<()> {
    async fn check(db: Db, name: &str) -> Result<()> {
        tally_table(&db, name).await?;
        let attempts = AtomicU32::new(0);
        let sql = format!("INSERT INTO {name} VALUES (1, 1)");
        let out: Result<u32, Error> = db
            .transaction_with(
                TxOptions::new().retry(
                    Retry::times(3).backoff(Duration::from_millis(1), Duration::from_millis(5)),
                ),
                async |tx| {
                    let attempt = attempts.fetch_add(1, Ordering::SeqCst) + 1;
                    // The same primary key each time: a failed attempt must have rolled back.
                    raw::execute(&sql).run().on(tx).await?;
                    if attempt < 3 {
                        return Err(Error::Deadlock);
                    }
                    Ok(attempt)
                },
            )
            .await;
        assert_eq!(out?, 3);
        assert_eq!(tally(&db, name).await?, 1);
        Ok(())
    }
    check(Db::connect("sqlite::memory:").await?, "cw_ts_retry_a").await?;
    if let Some(url) = pg_url("retry_under_limit") {
        check(Db::connect(&url).await?, "cw_ts_retry_a").await?;
    }
    Ok(())
}

/// Rails `test_does_not_reconnect_and_retry_queries_when_retries_are_disabled`, and a retry
/// budget that runs out: without `retry` the block runs once; with `Retry::times(2)` it runs
/// three times and the last error comes out; a non-retryable error is never rerun.
#[tokio::test]
async fn adapter_test_retry_disabled_or_exhausted_or_not_retryable() -> Result<()> {
    async fn check(db: Db) -> Result<()> {
        let runs = |options: TxOptions, error: fn() -> Error| {
            let db = db.clone();
            async move {
                let attempts = AtomicU32::new(0);
                let out: Result<(), Error> = db
                    .transaction_with(options, async |_tx| {
                        attempts.fetch_add(1, Ordering::SeqCst);
                        Err(error())
                    })
                    .await;
                (attempts.load(Ordering::SeqCst), out.unwrap_err())
            }
        };
        let fast = || Retry::times(2).backoff(Duration::from_millis(1), Duration::from_millis(2));
        let (n, err) = runs(TxOptions::new(), || Error::Deadlock).await;
        assert_eq!(n, 1);
        assert!(matches!(err, Error::Deadlock));
        let (n, err) = runs(TxOptions::new().retry(fast()), || Error::Deadlock).await;
        assert_eq!(n, 3, "one attempt and two retries");
        assert!(matches!(err, Error::Deadlock));
        let (n, err) = runs(TxOptions::new().retry(fast()), || {
            Error::Configuration("not transient".into())
        })
        .await;
        assert_eq!(n, 1, "a non-retryable error is not rerun");
        assert!(!err.is_retryable());
        Ok(())
    }
    check(Db::connect("sqlite::memory:").await?).await?;
    if let Some(url) = pg_url("retry_disabled") {
        check(Db::connect(&url).await?).await?;
    }
    Ok(())
}

async fn backend_pid(db: &Db) -> Result<i32> {
    let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()").one().on(db).await?;
    Ok(pid)
}

async fn kill_backend(admin: &Db, pid: i32) -> Result<()> {
    let (gone,): (bool,) = raw::query("SELECT pg_terminate_backend($1)")
        .bind(pid)
        .one()
        .on(admin)
        .await?;
    assert!(gone);
    Ok(())
}

/// Rails `test_#execute_is_retryable`: the server kills the connection, and the read sent next
/// succeeds, or is reported as retryable (`ConnectionLost { BeforeSend }`: nothing was applied, so
/// sending it again is safe) and the retry succeeds on a different backend. The ORM does not retry a bare
/// statement silently: retrying is the caller's (`Error::is_retryable`) or a transaction's
/// (`TxOptions::retry`, tested below).
#[tokio::test]
async fn adapter_test_execute_is_retryable() -> Result<()> {
    let Some(url) = pg_url("execute_is_retryable") else {
        return Ok(());
    };
    let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(1)).await?;
    let admin = Db::connect(&url).await?;
    let first = backend_pid(&db).await?;
    kill_backend(&admin, first).await?;
    // Whether the pool notices the dead connection before the statement is a race: either the
    // read succeeds on a new backend, or it fails as retryable and the retry does.
    if let Err(err) = raw::query::<(i32,)>("SELECT 1").one().on(&db).await {
        assert!(
            matches!(
                err,
                Error::ConnectionLost {
                    phase: loco_orm::error::Phase::BeforeSend
                }
            ),
            "{err:?}"
        );
        assert!(err.is_retryable());
    }
    let (one,): (i32,) = raw::query("SELECT 1").one().on(&db).await?;
    assert_eq!(one, 1);
    assert_ne!(backend_pid(&db).await?, first);
    Ok(())
}

/// Rails `test_transaction_restores_after_remote_disconnection` and the `retry` rows' reconnect
/// half: the backend dies inside a retrying transaction, the block is rerun on a new connection
/// and lands exactly once.
#[tokio::test]
async fn adapter_test_retry_after_remote_disconnection_lands_once() -> Result<()> {
    let Some(url) = pg_url("retry_after_disconnection") else {
        return Ok(());
    };
    let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(1)).await?;
    let admin = Db::connect(&url).await?;
    tally_table(&db, "cw_ts_retry_b").await?;
    let attempts = AtomicU32::new(0);
    let out: Result<u32, Error> = db
        .transaction_with(
            TxOptions::new()
                .retry(Retry::times(2).backoff(Duration::from_millis(1), Duration::from_millis(5))),
            async |tx| {
                let attempt = attempts.fetch_add(1, Ordering::SeqCst) + 1;
                raw::execute("INSERT INTO cw_ts_retry_b VALUES (1, 1)")
                    .run()
                    .on(tx)
                    .await?;
                if attempt == 1 {
                    let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()").one().on(tx).await?;
                    kill_backend(&admin, pid).await?;
                    raw::execute("SELECT 1").run().on(tx).await?;
                }
                Ok(attempt)
            },
        )
        .await;
    assert_eq!(out?, 2);
    assert_eq!(tally(&db, "cw_ts_retry_b").await?, 1);
    Ok(())
}

/// Rails `test_invalidates_transaction_on_rollback_error`: an error raised inside a transaction
/// block ends it. Typed: a failed statement fails the block, the block's writes are rolled
/// back, the transaction is not left open (a fresh query sees none of it), and on PostgreSQL
/// the aborted transaction refuses further statements until rolled back.
#[tokio::test]
async fn adapter_test_invalidates_transaction_on_rollback_error() -> Result<()> {
    async fn check(db: Db, name: &str, aborts: bool) -> Result<()> {
        tally_table(&db, name).await?;
        let out: Result<(), Error> = db
            .transaction(async |tx| {
                raw::execute(&format!("INSERT INTO {name} VALUES (1, 1)"))
                    .run()
                    .on(tx)
                    .await?;
                let failed = raw::execute(&format!("INSERT INTO {name} VALUES (1, 2)"))
                    .run()
                    .on(tx)
                    .await;
                assert!(
                    matches!(failed, Err(Error::UniqueViolation { .. })),
                    "{failed:?}"
                );
                if aborts {
                    // PostgreSQL: the transaction is invalidated until it is rolled back.
                    let next = raw::execute(&format!("INSERT INTO {name} VALUES (2, 2)"))
                        .run()
                        .on(tx)
                        .await;
                    assert!(next.is_err(), "an aborted transaction accepted a statement");
                }
                failed.map(|_| ())
            })
            .await;
        assert!(matches!(out, Err(Error::UniqueViolation { .. })), "{out:?}");
        assert_eq!(tally(&db, name).await?, 0, "the block's insert survived");
        Ok(())
    }
    check(Db::connect("sqlite::memory:").await?, "cw_ts_inval", false).await?;
    if let Some(url) = pg_url("invalidates_transaction") {
        check(Db::connect(&url).await?, "cw_ts_inval", true).await?;
    }
    Ok(())
}

/// Rails `test_querying_after_a_failed_non-retryable_query_restores_and_succeeds`: a statement
/// that fails and is not retryable leaves the database usable: the next query succeeds and
/// the connection is healthy. SQLite: a constraint failure; PostgreSQL: also a killed backend
/// under an autocommit INSERT.
#[tokio::test]
async fn adapter_test_querying_after_a_failed_non_retryable_query_restores_and_succeeds(
) -> Result<()> {
    async fn failed_statement(db: &Db, name: &str) -> Result<()> {
        tally_table(db, name).await?;
        raw::execute(&format!("INSERT INTO {name} VALUES (1, 1)"))
            .run()
            .on(db)
            .await?;
        let err = raw::execute(&format!("INSERT INTO {name} VALUES (1, 1)"))
            .run()
            .on(db)
            .await
            .unwrap_err();
        assert!(!err.is_retryable(), "{err:?}");
        assert_eq!(tally(db, name).await?, 1);
        raw::execute(&format!("INSERT INTO {name} VALUES (2, 2)"))
            .run()
            .on(db)
            .await?;
        assert_eq!(tally(db, name).await?, 2);
        Ok(())
    }
    failed_statement(&Db::connect("sqlite::memory:").await?, "cw_ts_after_fail").await?;
    if let Some(url) = pg_url("querying_after_failed_non_retryable") {
        let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(1)).await?;
        failed_statement(&db, "cw_ts_after_fail").await?;
        // A killed backend under a write: the write is not silently retried, and the
        // next query reconnects and succeeds.
        let admin = Db::connect(&url).await?;
        let pid = backend_pid(&db).await?;
        kill_backend(&admin, pid).await?;
        let write = raw::execute("INSERT INTO cw_ts_after_fail VALUES (3, 3)")
            .run()
            .on(&db)
            .await;
        let after = tally(&db, "cw_ts_after_fail").await?;
        match write {
            Ok(_) => assert_eq!(after, 3, "a write reported done but is missing"),
            Err(e) => {
                assert!(matches!(e, Error::ConnectionLost { .. }), "{e:?}");
                assert_eq!(after, 2, "a failed write was applied");
            }
        }
        assert_ne!(backend_pid(&db).await?, pid);
    }
    Ok(())
}

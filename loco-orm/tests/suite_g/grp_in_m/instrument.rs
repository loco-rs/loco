//! D73: statement instrumentation. Every statement an executor sends reaches the
//! hooks of `Db::on_statement` with its SQL, its bound values, its timing and its
//! outcome: reads, writes, raw SQL, migration DDL and transaction control, through
//! the pool, a connection, a transaction and a savepoint. SQLite always, Postgres
//! with `ORM_PG_URL`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use std::sync::{Arc, Mutex};

use common::dbs;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, StatementEvent, Value};

#[model(table_name = "ins_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub qty: i32,
}

/// What a hook saw of one statement.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    sql: String,
    binds: Vec<Value>,
    returned: Option<u64>,
    affected: Option<u64>,
    failed: Option<String>,
    control: bool,
}

impl Seen {
    fn of(e: &StatementEvent<'_>) -> Self {
        Self {
            sql: e.sql().to_owned(),
            binds: e.binds().to_vec(),
            returned: e.rows_returned(),
            affected: e.rows_affected(),
            failed: e.error().map(|err| err.label().to_owned()),
            control: e.is_transaction_control(),
        }
    }
}

type Log = Arc<Mutex<Vec<Seen>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    let dialect = db.dialect();
    db.on_statement(move |e| {
        assert_eq!(e.dialect(), dialect);
        sink.lock().unwrap().push(Seen::of(e));
    });
    log
}

fn take(log: &Log) -> Vec<Seen> {
    std::mem::take(&mut *log.lock().unwrap())
}

fn first_word(s: &Seen) -> String {
    s.sql
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase()
}

fn migrations() -> Migrations {
    fn items(s: &mut Schema) {
        s.create_table("ins_items", |t| {
            t.id();
            t.string("name").unique();
            t.integer("qty");
        });
    }
    Migrations::new().add(1, "create_ins_items", common::F(items))
}

#[tokio::test]
async fn every_statement_reaches_the_hook() {
    for db in dbs("ins_every").await {
        let log = record(&db);
        let pg = db.dialect() == Dialect::Postgres;

        // Migration DDL goes through the same hook.
        Migrator::new(&db, migrations()).up().await.unwrap();
        let ran = take(&log);
        assert!(
            ran.iter()
                .any(|s| s.sql.contains("CREATE TABLE") && s.sql.contains("ins_items")),
            "{ran:#?}"
        );
        assert!(ran.iter().all(|s| s.failed.is_none()), "{ran:#?}");

        // A typed insert: its values are the binds, in placeholder order.
        let a = Item::new()
            .set(Item::name, "apple")
            .set(Item::qty, 3)
            .create()
            .on(&db)
            .await
            .unwrap();
        let [insert] = take(&log).try_into().unwrap();
        assert!(insert.sql.starts_with("INSERT INTO"), "{insert:?}");
        assert_eq!(
            insert.binds,
            [Value::Text("apple".into()), Value::I32(3)],
            "{insert:?}"
        );
        assert_eq!(insert.returned, Some(1));

        // A read: the bound value is the one the filter named, not just a placeholder.
        let q = Item::filter(Item::qty.gt(2) & Item::name.eq("apple"));
        let (sql, binds) = q.to_sql_with_binds(db.dialect()).unwrap();
        let found = q.all().on(&db).await.unwrap();
        assert_eq!(found.len(), 1);
        let [read] = take(&log).try_into().unwrap();
        assert_eq!(read.sql, sql);
        assert_eq!(read.binds, binds);
        assert_eq!(read.binds, [Value::I32(2), Value::Text("apple".into())]);
        assert_eq!(read.returned, Some(1));
        assert_eq!(read.affected, None);
        if pg {
            assert!(
                read.sql.contains("$1") && read.sql.contains("$2"),
                "{read:?}"
            );
        } else {
            assert_eq!(read.sql.matches('?').count(), 2, "{read:?}");
        }

        // A bulk write reports the rows it changed.
        let n = Item::filter(Item::id.eq(a.id))
            .change()
            .set(Item::qty, 4)
            .update_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(n, 1);
        let [update] = take(&log).try_into().unwrap();
        assert!(update.sql.starts_with("UPDATE"), "{update:?}");
        assert_eq!(update.affected, Some(1));
        assert!(update.binds.contains(&Value::I32(4)), "{update:?}");
        assert!(
            update.binds.contains(&Value::I64(a.id.into_inner())),
            "{update:?}"
        );

        // Raw SQL with a bind.
        let (name,): (String,) = raw::query(if pg {
            "SELECT name FROM ins_items WHERE qty = $1"
        } else {
            "SELECT name FROM ins_items WHERE qty = ?"
        })
        .bind(4)
        .one()
        .on(&db)
        .await
        .unwrap();
        assert_eq!(name, "apple");
        let [raw_read] = take(&log).try_into().unwrap();
        assert_eq!(raw_read.binds, [Value::I32(4)]);

        // A failed statement carries its error.
        let dup = Item::new()
            .set(Item::name, "apple")
            .set(Item::qty, 1)
            .create()
            .on(&db)
            .await;
        let err = dup.expect_err("a duplicate name");
        assert!(matches!(err, Error::UniqueViolation(_)), "{err:?}");
        let [failed] = take(&log).try_into().unwrap();
        assert_eq!(failed.failed.as_deref(), Some(err.label()));
        assert_eq!(failed.returned, None);

        // A transaction block with a savepoint: control statements included, in order.
        db.transaction::<_, _, loco_orm::Error>(async |tx| {
            Item::new()
                .set(Item::name, "pear")
                .set(Item::qty, 1)
                .create()
                .on(tx)
                .await?;
            tx.transaction(async |sp| {
                Item::new()
                    .set(Item::name, "plum")
                    .set(Item::qty, 1)
                    .create()
                    .on(sp)
                    .await?;
                Err::<(), _>(Error::RolledBack)
            })
            .await
            .ok();
            Ok(())
        })
        .await
        .unwrap();
        let words: Vec<String> = take(&log).iter().map(first_word).collect();
        assert_eq!(
            words,
            [
                "BEGIN",
                "INSERT",
                "SAVEPOINT",
                "INSERT",
                "ROLLBACK",
                "COMMIT"
            ],
            "transaction block"
        );

        // A dropped guard reports the rollback the driver sends.
        {
            let tx = db.begin().await.unwrap();
            Item::new()
                .set(Item::name, "fig")
                .set(Item::qty, 1)
                .create()
                .on(&tx)
                .await
                .unwrap();
        }
        let seen = take(&log);
        let words: Vec<String> = seen.iter().map(first_word).collect();
        assert_eq!(words, ["BEGIN", "INSERT", "ROLLBACK"], "dropped guard");
        assert!(seen[0].control && !seen[1].control && seen[2].control);

        // A dedicated connection, and the replica (the primary here).
        let conn = db.acquire().await.unwrap();
        assert_eq!(Item::query().count().on(&conn).await.unwrap(), 2);
        drop(conn); // an in-memory SQLite pool has one connection
        assert_eq!(Item::query().count().on(&db.replica()).await.unwrap(), 2);
        let seen = take(&log);
        assert_eq!(seen.len(), 2, "{seen:#?}");
        assert!(seen.iter().all(|s| s.returned == Some(1)), "{seen:#?}");

        db.ping().await.unwrap();
        assert_eq!(take(&log).len(), 1);
        db.close().await;
    }
}

#[tokio::test]
async fn hooks_from_connect_options_see_the_first_statement() {
    let log: Log = Arc::default();
    let sink = log.clone();
    let db = Db::connect_with(
        ConnectOptions::new("sqlite::memory:")
            .on_statement(move |e| sink.lock().unwrap().push(Seen::of(e))),
    )
    .await
    .unwrap();
    raw::execute("CREATE TABLE t (x integer)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let seen = take(&log);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].sql, "CREATE TABLE t (x integer)");
    assert!(seen[0].binds.is_empty());
    assert_eq!(seen[0].affected, Some(0));
}

#[tokio::test]
async fn hooks_run_in_order_and_with_no_hook_nothing_is_recorded() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    // Before any hook: nothing to see, nothing breaks.
    db.ping().await.unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    for n in 0..3 {
        let order = order.clone();
        db.on_statement(move |_| order.lock().unwrap().push(n));
    }
    db.ping().await.unwrap();
    assert_eq!(*order.lock().unwrap(), [0, 1, 2]);
}

#[test]
fn to_sql_with_binds_renders_both_dialects() {
    let q = Item::filter(Item::name.eq("kiwi")).limit(5);
    let (sqlite, s_binds) = q.to_sql_with_binds(Dialect::Sqlite).unwrap();
    let (postgres, p_binds) = q.to_sql_with_binds(Dialect::Postgres).unwrap();
    assert_eq!(sqlite, q.to_sql(Dialect::Sqlite).unwrap());
    assert_eq!(postgres, q.to_sql(Dialect::Postgres).unwrap());
    assert!(
        postgres.contains("$1") && postgres.contains("$2"),
        "{postgres}"
    );
    assert_eq!(s_binds, [Value::Text("kiwi".into()), Value::I64(5)]);
    assert_eq!(s_binds, p_binds);
    assert_eq!(s_binds[0].as_str(), Some("kiwi"));
    assert_eq!(s_binds[1].as_i64(), Some(5));
    let select = Item::filter(Item::qty.ge(7)).select(Item::qty);
    let (_, binds) = select.to_sql_with_binds(Dialect::Sqlite).unwrap();
    assert_eq!(binds, [Value::I32(7)]);
}

/// The hook in docs/guide/basics.md §11 "Watching statements", verbatim.
#[tokio::test]
async fn the_guide_example_runs() {
    use std::time::Duration;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    db.on_statement(|event: &StatementEvent<'_>| {
        if event.is_transaction_control() {
            return;
        }
        if event.elapsed() > Duration::from_millis(100) {
            eprintln!(
                "slow ({:?}): {} {:?}",
                event.dialect(),
                event.sql(),
                event.binds()
            );
        }
        if let Some(error) = event.error() {
            eprintln!("failed: {} ({})", event.sql(), error.label());
        }
        let ids: Vec<i64> = event.binds().iter().filter_map(Value::as_i64).collect();
        let _ = (ids, event.rows_returned(), event.rows_affected());
    });
    db.ping().await.unwrap();
    raw::execute("SELECT nope").run().on(&db).await.unwrap_err();
}

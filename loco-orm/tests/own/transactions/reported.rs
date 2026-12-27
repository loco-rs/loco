//! Every way to send a statement tells `on_statement`.
use loco_orm::prelude::*;
use loco_orm::{raw, Db, Dialect};

use super::{run, targets, Log};

#[model(table_name = "told")]
pub struct Told {
    pub id: Id<Told>,
    pub n: i64,
}

/// What `db` says of its statements: the first word, and the rows or the word `failed`.
fn told(db: &Db) -> Log {
    let log = Log::default();
    let to = log.clone();
    db.on_statement(move |event| {
        let word = event.sql().split_whitespace().next().unwrap_or_default();
        to.push(event.error().map_or_else(
            || match event.rows_returned().or_else(|| event.rows_affected()) {
                Some(rows) => format!("{word} {rows}"),
                None => word.to_owned(),
            },
            |_| format!("{word} failed"),
        ));
    });
    log
}

/// Each database, with 40 rows in `told`; `copy_at` is where PostgreSQL sends an insert as `COPY`.
async fn dbs(name: &str, copy_at: Option<usize>) -> Vec<Db> {
    let mut out = Vec::new();
    for (i, mut options) in targets(name).await.into_iter().enumerate() {
        if i > 0 && copy_at.is_some() {
            options = options.copy_threshold(copy_at);
        }
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        run(
            &db,
            &format!("CREATE TABLE told (id {key}, n bigint NOT NULL)"),
        )
        .await;
        Told::insert_all((1..=40).map(|n| Told::new().set(Told::n, n)))
            .run()
            .on(&db)
            .await
            .unwrap();
        out.push(db);
    }
    out
}

#[tokio::test]
async fn a_stream_is_told_when_it_ends() {
    for db in dbs("own_tr_stream", None).await {
        let log = told(&db);
        let all = || Told::query().order(Told::id);

        let n = all().stream().on(&db).await.unwrap();
        assert_eq!(log.all(), [""; 0], "it is still running");
        assert_eq!(n.each(async |_| Ok(())).await.unwrap(), 40);
        assert_eq!(log.all(), ["SELECT 40"]);

        // Left half way: the rows that were read.
        let mut rows = all().stream().on(&db).await.unwrap();
        rows.next().await.unwrap().unwrap();
        rows.next().await.unwrap().unwrap();
        drop(rows);
        assert_eq!(log.all(), ["SELECT 40", "SELECT 2"]);

        // A replica's, and one in a transaction, whose rows are read at once.
        let replica = db.replica();
        all()
            .limit(3)
            .stream()
            .on(&replica)
            .await
            .unwrap()
            .each(async |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(log.all()[2..], ["SELECT 3"]);
        let tx = db.begin().await.unwrap();
        drop(all().limit(4).stream().on(&tx).await.unwrap());
        tx.rollback().await.unwrap();
        assert_eq!(log.all()[3..], ["BEGIN", "SELECT 4", "ROLLBACK"]);

        run(&db, "DROP TABLE told").await;
        let from = log.all().len();
        let failed = match all().stream().on(&db).await {
            Ok(mut rows) => rows.next().await.is_err(),
            Err(_) => true,
        };
        assert!(failed);
        assert_eq!(log.all()[from..], ["SELECT failed"]);
    }
}

#[tokio::test]
async fn a_subscriber_can_fail_a_stream() {
    for db in dbs("own_tr_fallible", None).await {
        db.on_statement_fallible(|_| Err(Error::Configuration("no".to_owned())));
        let rows = Told::query().stream().on(&db).await.unwrap();
        let error = rows.each(async |_| Ok(())).await.unwrap_err();
        assert!(error.to_string().contains("no"), "{error}");
    }
}

/// The transaction of a connection says what a block's does.
#[tokio::test]
async fn a_connections_own_transaction_is_told() {
    for db in dbs("own_tr_connection", None).await {
        let log = told(&db);
        let conn = db.acquire().await.unwrap();
        conn.begin_transaction();
        Told::new()
            .set(Told::n, 41)
            .create()
            .on(&conn)
            .await
            .unwrap();
        conn.commit_transaction().await.unwrap();
        conn.begin_transaction();
        conn.materialize_transactions().await.unwrap();
        conn.rollback_transaction().await.unwrap();
        let words: Vec<_> = log
            .all()
            .iter()
            .map(|s| s.split(' ').next().unwrap().to_owned())
            .collect();
        assert_eq!(words, ["BEGIN", "INSERT", "COMMIT", "BEGIN", "ROLLBACK"]);
    }
}

/// One statement each: a bulk insert (sent as `COPY` past the threshold), a raw one, a walk.
#[tokio::test]
async fn bulk_raw_and_walked_statements_are_told() {
    for db in dbs("own_tr_bulk", Some(2)).await {
        let log = told(&db);
        Told::insert_all((1..=3).map(|n| Told::new().set(Told::n, n)))
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("UPDATE told SET n = n")
            .run()
            .on(&db)
            .await
            .unwrap();
        db.acquire()
            .await
            .unwrap()
            .raw_connection()
            .await
            .unwrap()
            .execute("DELETE FROM told WHERE n > 1000")
            .await
            .unwrap();
        Told::query()
            .batch_size(30)
            .find_each(async |_| Ok(()))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            log.all(),
            [
                "INSERT 3",
                "UPDATE 43",
                "DELETE 0",
                "SELECT 30",
                "SELECT 13"
            ]
        );
    }
}

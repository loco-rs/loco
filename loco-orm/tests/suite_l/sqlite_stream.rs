//! `stream()` on SQLite: one statement read a part at a time.
#![cfg(feature = "sqlite")]

use std::time::Duration;

use crate::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "stream_rows")]
pub struct StreamRow {
    pub id: i64,
    pub name: Option<String>,
    pub data: Vec<u8>,
    pub score: f64,
}

async fn open(tag: &str, rows: i64, connections: u32) -> (scratch::Scratch, Db) {
    let path = scratch::path(format!("loco-orm-stream-{tag}-{}.db", std::process::id()));
    let options = ConnectOptions::new(format!("sqlite://{}", path.display()))
        .max_connections(connections)
        .acquire_timeout(Duration::from_millis(200));
    let db = Db::connect_with(options).await.unwrap();
    for sql in [
        "CREATE TABLE stream_rows (id INTEGER PRIMARY KEY, name TEXT, data BLOB NOT NULL, score REAL NOT NULL)".to_owned(),
        format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {rows}) \
             INSERT INTO stream_rows SELECT i, CASE WHEN i % 3 = 0 THEN NULL ELSE 'né ' || i END, \
             CAST('b' || i AS BLOB), i / 2.0 FROM n"
        ),
    ] {
        raw::execute(&sql).run().on(&db).await.unwrap();
    }
    (path, db)
}

#[tokio::test]
async fn every_row_comes_once_in_order() {
    // Around the ends of the parts: none, one, a full part, one more, many.
    for rows in [0, 1, 32, 33, 96, 5_000] {
        let (_guard, db) = open(&format!("order{rows}"), rows, 2).await;
        let mut stream = StreamRow::query()
            .order(StreamRow::id.desc())
            .stream()
            .on(&db)
            .await
            .unwrap();
        let mut left = rows;
        if rows == 0 {
            // `n` starts at 1: empty the table.
            drop(stream);
            raw::execute("DELETE FROM stream_rows")
                .run()
                .on(&db)
                .await
                .unwrap();
            stream = StreamRow::query().stream().on(&db).await.unwrap();
        }
        while let Some(row) = stream.next().await.unwrap() {
            assert_eq!(row.id, left);
            assert_eq!(row.name, (left % 3 != 0).then(|| format!("né {left}")));
            assert_eq!(row.data, format!("b{left}").into_bytes());
            #[allow(clippy::cast_precision_loss, reason = "small numbers")]
            let half = left as f64 / 2.0;
            assert!((row.score - half).abs() < f64::EPSILON);
            left -= 1;
        }
        assert_eq!(left, 0);
        assert!(stream.next().await.unwrap().is_none());
    }
}

#[tokio::test]
async fn text_that_is_not_utf8_fails_its_row_only() {
    let (_guard, db) = open("utf8", 100, 2).await;
    raw::execute("UPDATE stream_rows SET name = CAST(x'ff41' AS TEXT) WHERE id = 60")
        .run()
        .on(&db)
        .await
        .unwrap();
    let mut stream = StreamRow::query()
        .order(StreamRow::id)
        .stream()
        .on(&db)
        .await
        .unwrap();
    for id in 1..60 {
        assert_eq!(stream.next().await.unwrap().unwrap().id, id);
    }
    assert!(stream.next().await.is_err());
}

#[tokio::test]
async fn a_failure_comes_after_the_rows_before_it() {
    let (_guard, db) = open("fails", 100, 2).await;
    // SQLite computes `abs` row by row; that of the smallest integer overflows.
    let mut stream = StreamRow::query()
        .filter(raw::condition(
            "abs(CASE WHEN id = 60 THEN -9223372036854775807 - 1 ELSE id END) > 0",
        ))
        .order(StreamRow::id)
        .stream()
        .on(&db)
        .await
        .unwrap();
    for id in 1..60 {
        assert_eq!(stream.next().await.unwrap().unwrap().id, id);
    }
    let error = stream.next().await.map(|_| ()).unwrap_err().to_string();
    assert!(error.contains("integer overflow"), "{error}");
}

#[tokio::test]
async fn writes_during_the_stream_do_not_reach_it() {
    let (_guard, db) = open("writes", 2_000, 2).await;
    let mut stream = StreamRow::query()
        .order(StreamRow::id)
        .stream()
        .on(&db)
        .await
        .unwrap();
    let mut seen = 0;
    while let Some(row) = stream.next().await.unwrap() {
        if seen == 0 {
            raw::execute("DELETE FROM stream_rows WHERE id > 1000")
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        seen += 1;
        assert_eq!(row.id, seen);
    }
    assert_eq!(seen, 2_000);
    assert_eq!(StreamRow::query().count().on(&db).await.unwrap(), 1_000);
}

/// A stream counts for one connection until it is drained or dropped, and dropping it half-way ends its
/// read: a checkpoint can then empty the WAL.
#[tokio::test]
async fn a_dropped_stream_gives_its_connection_back() {
    let (_guard, db) = open("dropped", 2_000, 1).await;
    let stream = StreamRow::query().stream().on(&db).await.unwrap();
    let second = StreamRow::query().stream().on(&db).await.map(|_| ());
    assert!(
        matches!(second, Err(Error::PoolTimeout { .. })),
        "{second:?}"
    );
    drop(stream);
    for _ in 0..50 {
        let mut stream = StreamRow::query().stream().on(&db).await.unwrap();
        assert!(stream.next().await.unwrap().is_some());
    }
    raw::execute("DELETE FROM stream_rows WHERE id > 10")
        .run()
        .on(&db)
        .await
        .unwrap();
    let busy: (i64, i64, i64) = raw::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(busy.0, 0);
}

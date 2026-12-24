//! `ReadConn` behaviour: WAL visibility, fallback on writes / bad SQL, cache reuse.
use loco_orm_sqlite_ffi::direct::{Cell, CellRef, Param, ReadConn};
use sqlx::{Connection, SqliteConnection};

async fn setup(tag: &str) -> (SqliteConnection, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!("rc-{tag}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut c = SqliteConnection::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    sqlx::query("PRAGMA journal_mode=WAL")
        .fetch_all(&mut c)
        .await
        .unwrap();
    sqlx::query("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT, f REAL, b BLOB)")
        .execute(&mut c)
        .await
        .unwrap();
    (c, path)
}

#[tokio::test]
async fn sees_committed_writes_immediately() {
    let (mut c, path) = setup("vis").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    for i in 1..=200_i64 {
        sqlx::query("INSERT INTO t(v) VALUES(?)")
            .bind(format!("v{i}"))
            .execute(&mut c)
            .await
            .unwrap();
        let rows = r.query("SELECT count(*) FROM t", &[]).unwrap();
        assert!(
            matches!(rows.cells[0], Cell::Int(n) if n == i),
            "iteration {i}"
        );
    }
}

#[tokio::test]
async fn does_not_see_uncommitted_writes() {
    let (mut c, path) = setup("tx").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    let mut tx = c.begin().await.unwrap();
    sqlx::query("INSERT INTO t(v) VALUES('x')")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(matches!(
        r.query("SELECT count(*) FROM t", &[]).unwrap().cells[0],
        Cell::Int(0)
    ));
    tx.commit().await.unwrap();
    assert!(matches!(
        r.query("SELECT count(*) FROM t", &[]).unwrap().cells[0],
        Cell::Int(1)
    ));
}

#[tokio::test]
async fn reader_does_not_block_checkpoint_or_writer() {
    let (mut c, path) = setup("ckpt").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    for i in 0..50 {
        sqlx::query("INSERT INTO t(v) VALUES(?)")
            .bind(i.to_string())
            .execute(&mut c)
            .await
            .unwrap();
        r.query("SELECT * FROM t", &[]).unwrap();
    }
    // The reader's read transaction must have ended (statement reset): a TRUNCATE checkpoint succeeds.
    let row: (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(&mut c)
        .await
        .unwrap();
    assert_eq!(row.0, 0, "checkpoint blocked by an open reader");
}

#[tokio::test]
async fn writes_and_bad_sql_fall_back() {
    let (_c, path) = setup("fb").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    assert!(r.query("INSERT INTO t(v) VALUES('x')", &[]).is_err());
    assert!(r.query("SELECT * FROM nope", &[]).is_err());
    assert!(r.query("SELECT 1; SELECT 2", &[]).is_err());
    assert!(r.query("SELECT ?", &[]).is_err(), "param count mismatch");
    // still usable afterwards
    assert!(matches!(
        r.query("SELECT 7", &[]).unwrap().cells[0],
        Cell::Int(7)
    ));
}

#[tokio::test]
async fn binds_and_cells_round_trip_and_cache_reuse() {
    let (mut c, path) = setup("rt").await;
    sqlx::query("INSERT INTO t(id,v,f,b) VALUES(1,'héllo',1.5,x'00ff'),(2,NULL,NULL,NULL)")
        .execute(&mut c)
        .await
        .unwrap();
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    for _ in 0..3 {
        let rows = r
            .query("SELECT v,f,b FROM t WHERE id = ?", &[Param::Int(1)])
            .unwrap();
        assert_eq!(&*rows.names[0], "v");
        assert!(
            matches!(&rows.cells[0], Cell::Text(_) if matches!(rows.get(0), CellRef::Text("héllo")))
        );
        assert!(matches!(rows.cells[1], Cell::Real(f) if f == 1.5));
        assert!(
            matches!(&rows.cells[2], Cell::Blob(_) if matches!(rows.get(2), CellRef::Blob([0, 255])))
        );
        let rows = r
            .query("SELECT v,f,b FROM t WHERE id = ?", &[Param::Int(2)])
            .unwrap();
        assert!(
            rows.cells.iter().all(|c| matches!(c, Cell::Null)),
            "bindings were cleared / rebound"
        );
    }
    let rows = r
        .query(
            "SELECT v FROM t WHERE v = ?",
            &[Param::Text("héllo".into())],
        )
        .unwrap();
    assert_eq!(rows.cells.len(), 1);
    // empty result keeps column names
    let rows = r
        .query("SELECT v FROM t WHERE id = ?", &[Param::Int(99)])
        .unwrap();
    assert!(rows.cells.is_empty() && rows.names.len() == 1);
}

#[tokio::test]
async fn cache_cap_does_not_leak_or_break() {
    let (_c, path) = setup("cap").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    for i in 0..400 {
        let sql = format!("SELECT {i}");
        assert!(matches!(r.query(&sql, &[]).unwrap().cells[0], Cell::Int(n) if n == i));
    }
}

#[tokio::test]
async fn schema_change_reprepares_or_falls_back() {
    let (mut c, path) = setup("schema").await;
    sqlx::query("INSERT INTO t(v) VALUES('a')")
        .execute(&mut c)
        .await
        .unwrap();
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    assert_eq!(r.query("SELECT * FROM t", &[]).unwrap().names.len(), 4);
    sqlx::query("ALTER TABLE t ADD COLUMN extra INTEGER DEFAULT 5")
        .execute(&mut c)
        .await
        .unwrap();
    // the cached shape is stale: fall back once, then the fresh statement is cached
    let first = r.query("SELECT * FROM t", &[]);
    let rows = first.or_else(|_| r.query("SELECT * FROM t", &[])).unwrap();
    assert_eq!(rows.names.len(), 5);
    assert!(matches!(rows.cells[4], Cell::Int(5)));
}

#[tokio::test]
async fn real_text_is_sqlites() {
    use loco_orm_sqlite_ffi::direct::real_text;
    let (mut c, _path) = setup("real").await;
    for v in [
        1.0,
        0.1,
        0.1 + 0.2,
        1.5e300,
        std::f64::consts::PI,
        f64::MAX,
        f64::MIN_POSITIVE,
        1e20,
        -2.5e-7,
    ] {
        let (text,): (String,) = sqlx::query_as("SELECT CAST(? AS TEXT)")
            .bind(v)
            .fetch_one(&mut c)
            .await
            .unwrap();
        assert_eq!(real_text(v), text, "{v:e}");
    }
}

#[tokio::test]
async fn a_reader_hands_its_rows_over_in_chunks() {
    let (mut c, path) = setup("reader").await;
    for i in 0..10_i64 {
        sqlx::query("INSERT INTO t(v, b) VALUES(?, x'00ff')")
            .bind(format!("v{i}"))
            .execute(&mut c)
            .await
            .unwrap();
    }
    let r = ReadConn::open(&path, 50, &[]).unwrap();
    // The parameter is copied: it is gone before the first row is read.
    let sql = "SELECT id, v, b FROM t WHERE v <> ? ORDER BY id";
    let gone = String::from("v3");
    let mut reader = r
        .read(sql, &[Param::Text(gone.as_str().into())])
        .unwrap_or_else(|_| panic!("a plain read"));
    drop(gone);
    let mut ids = Vec::new();
    while !reader.is_done() {
        let (rows, failure) = reader.chunk(4);
        assert!(failure.is_none() && rows.cells.len() <= 12);
        for row in rows.cells.chunks(3) {
            let Cell::Int(id) = row[0] else {
                panic!("an id")
            };
            ids.push(id);
        }
    }
    assert_eq!(ids, [1, 2, 3, 5, 6, 7, 8, 9, 10]);

    // Given back half-way, the read is over: the writer can empty the WAL.
    let mut reader = reader
        .into_conn()
        .read("SELECT id FROM t", &[])
        .unwrap_or_else(|_| panic!("a plain read"));
    assert_eq!(reader.chunk(2).0.cells.len(), 2);
    let mut r = reader.into_conn();
    let (busy, _, _): (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(&mut c)
        .await
        .unwrap();
    assert_eq!(busy, 0);
    let rows = r.query("SELECT count(*) FROM t", &[]).unwrap();
    assert!(matches!(rows.cells[0], Cell::Int(10)));
    assert!(r.read("DELETE FROM t", &[]).is_err());
}

#[tokio::test]
async fn a_reader_keeps_text_that_is_not_utf8_as_bytes() {
    let (mut c, path) = setup("reader-utf8").await;
    sqlx::query("INSERT INTO t(v) VALUES('ok'), (CAST(x'ff41' AS TEXT)), (NULL)")
        .execute(&mut c)
        .await
        .unwrap();
    let r = ReadConn::open(&path, 50, &[]).unwrap();
    let mut reader = r
        .read("SELECT v FROM t ORDER BY id", &[])
        .unwrap_or_else(|_| panic!("a plain read"));
    let (rows, failure) = reader.chunk(10);
    assert!(failure.is_none() && reader.is_done());
    assert!(matches!(
        rows.cells[..],
        [Cell::Text(_), Cell::Blob(_), Cell::Null]
    ));
    assert!(matches!(rows.get(0), CellRef::Text("ok")));
    assert!(matches!(rows.get(1), CellRef::Blob(&[0xff, 0x41])));
}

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

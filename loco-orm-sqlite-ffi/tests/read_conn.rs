//! `ReadConn` behaviour: WAL visibility, fallback on writes / bad SQL, cache reuse.
use loco_orm_sqlite_ffi::direct::{Cell, CellRef, Param, ReadConn};
use sqlx::{Connection, SqliteConnection};
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(60);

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
        let (rows, failure) = reader.chunk(4, LONG);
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
    assert_eq!(reader.chunk(2, LONG).0.cells.len(), 2);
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
    let (rows, failure) = reader.chunk(10, LONG);
    assert!(failure.is_none() && reader.is_done());
    assert!(matches!(
        rows.cells[..],
        [Cell::Text(_), Cell::Blob(_), Cell::Null]
    ));
    assert!(matches!(rows.get(0), CellRef::Text("ok")));
    assert!(matches!(rows.get(1), CellRef::Blob(&[0xff, 0x41])));
}

/// Rows numbered from 1; `SELECT max(i) FROM n` works for as long as `rows` says.
fn numbers(rows: u64) -> String {
    format!("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {rows})")
}

const NO_END: u64 = 1 << 60;

#[tokio::test]
async fn a_read_with_many_rows_stops_at_a_row_and_goes_on_elsewhere() {
    let (_c, path) = setup("pause").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    let sql = format!("{} SELECT i, ? FROM n", numbers(200_000));
    let gone = String::from("né");
    let begun = Instant::now();
    let part = r
        .try_query(&sql, &[Param::Text(gone.as_str().into())])
        .unwrap();
    assert!(part.is_none(), "200000 rows on this thread");
    assert!(begun.elapsed() < Duration::from_millis(500));
    drop(gone);
    let (r, rows) = std::thread::spawn(move || {
        let _stop = r.unhurried();
        let rows = r.finish().unwrap();
        (r, rows)
    })
    .join()
    .unwrap();
    let mut n = 0;
    for part in rows.before.iter().chain([&rows]) {
        for at in (0..part.cells.len()).step_by(2) {
            n += 1;
            assert!(matches!(part.get(at), CellRef::Int(i) if i == n));
            assert!(matches!(part.get(at + 1), CellRef::Text("né")));
        }
    }
    assert_eq!(n, 200_000);

    // One that is not finished is forgotten by the next statement.
    let mut r = r;
    assert!(r
        .try_query(&sql, &[Param::Text("x".into())])
        .unwrap()
        .is_none());
    let rows = r.query("SELECT 7", &[]).unwrap();
    assert!(matches!(rows.cells[..], [Cell::Int(7)]));
    assert!(r.finish().is_err());
    // `query` itself goes to the end.
    let rows = r.query(&sql, &[Param::Text("x".into())]).unwrap();
    assert_eq!(rows.before.len(), 200_000_usize.div_ceil(128) - 1);
}

#[tokio::test]
async fn a_statement_without_a_row_to_stop_at_is_interrupted() {
    let (_c, path) = setup("interrupt").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    let sql = format!("{} SELECT max(i) FROM n", numbers(NO_END));
    let begun = Instant::now();
    // The second time it is not even tried.
    assert!(r.try_query(&sql, &[]).is_err());
    assert!(r.try_query(&sql, &[]).is_err());
    assert!(begun.elapsed() < Duration::from_secs(1));
    assert!(r.query("SELECT 7", &[]).is_ok());

    // The same for one read in chunks: no row, and the reason.
    let sql = format!("{} SELECT i FROM n WHERE i < 0", numbers(NO_END));
    let mut reader = r.read(&sql, &[]).unwrap_or_else(|_| panic!("a plain read"));
    let (rows, failure) = reader.chunk(10, LONG);
    assert!(rows.cells.is_empty() && failure.is_some() && reader.is_interrupted());
    assert!(reader.into_conn().query("SELECT 7", &[]).is_ok());
}

/// A sort and an unindexed count work through the whole table before their first row.
#[tokio::test]
async fn a_sort_or_an_unindexed_count_holds_the_thread_for_milliseconds() {
    let (mut c, path) = setup("sort").await;
    let fill = format!(
        "{} INSERT INTO t(v, f) SELECT 'title ' || i, (i * 7919) % 1000003 FROM n",
        numbers(500_000)
    );
    sqlx::query(sqlx::AssertSqlSafe(fill))
        .execute(&mut c)
        .await
        .unwrap();
    for sql in [
        "SELECT v FROM t ORDER BY f",
        "SELECT count(*) FROM t WHERE f > 5",
        "SELECT id FROM t WHERE v LIKE '%no such title%'",
    ] {
        // The shortest of a few: the system may stop this thread for a while.
        let held = (0..5)
            .map(|_| {
                let mut r = ReadConn::open(&path, 50, &[]).unwrap();
                let begun = Instant::now();
                assert!(r.try_query(sql, &[]).is_err(), "{sql}");
                begun.elapsed()
            })
            .min();
        assert!(held < Some(Duration::from_millis(25)), "{sql}: {held:?}");
    }
}

#[tokio::test]
async fn an_unhurried_read_ends_with_its_guard() {
    let (_c, path) = setup("guard").await;
    let r = ReadConn::open(&path, 50, &[]).unwrap();
    let sql = format!("{} SELECT i FROM n WHERE i < 3 OR i < 0", numbers(NO_END));
    let mut reader = r.read(&sql, &[]).unwrap_or_else(|_| panic!("a plain read"));
    assert_eq!(reader.chunk(2, LONG).0.cells.len(), 2);
    let stop = reader.unhurried();
    let work = std::thread::spawn(move || {
        let begun = Instant::now();
        let (rows, failure) = reader.chunk(2, LONG);
        assert!(rows.cells.is_empty() && failure.is_some());
        (reader.into_conn(), begun.elapsed())
    });
    std::thread::sleep(Duration::from_millis(200));
    drop(stop);
    let (mut r, took) = work.join().unwrap();
    assert!(
        took > Duration::from_millis(100),
        "it had no budget: {took:?}"
    );
    assert!(r.query("SELECT 7", &[]).is_ok());
}

#[tokio::test]
async fn an_interrupted_write_leaves_nothing() {
    let (mut c, path) = setup("slow-write").await;
    for sql in [
        "CREATE TABLE log(id INTEGER PRIMARY KEY AUTOINCREMENT, n INTEGER)".to_owned(),
        format!(
            "CREATE VIEW slow AS {} SELECT max(i) AS n FROM n",
            numbers(NO_END)
        ),
        "CREATE TRIGGER t_log AFTER INSERT ON t BEGIN \
         INSERT INTO log(n) VALUES(new.id); INSERT INTO log(n) SELECT n FROM slow; END"
            .to_owned(),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut c)
            .await
            .unwrap();
    }
    let mut w = ReadConn::open_rw(&path, 50, &[]).unwrap();
    let begun = Instant::now();
    assert!(w
        .query("INSERT INTO t(v) VALUES('a') RETURNING id", &[])
        .is_err());
    assert!(begun.elapsed() < Duration::from_secs(1));
    let left: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM t), (SELECT count(*) FROM log), \
         (SELECT count(*) FROM sqlite_sequence)",
    )
    .fetch_one(&mut c)
    .await
    .unwrap();
    assert_eq!(left, (0, 0, 0));
    // Its transaction is over: others can write, and so can this connection.
    sqlx::query("DROP TRIGGER t_log")
        .execute(&mut c)
        .await
        .unwrap();
    let rows = w.query("INSERT INTO t(v) VALUES('b')", &[]).unwrap();
    assert_eq!(rows.changed, 1);
}

/// A write that fails here is run again elsewhere, so one that is stored must not be called failed,
/// also when its time ran out in the commit.
#[tokio::test]
async fn a_write_is_interrupted_or_stored_never_both() {
    let (mut c, path) = setup("commit").await;
    let mut w = ReadConn::open_rw(&path, 50, &[]).unwrap();
    let (mut stored, mut interrupted) = (0, 0);
    for step in 1..=400_u64 {
        let n = step * 100;
        let sql = format!("{} INSERT INTO t(v) SELECT 'v' FROM n", numbers(n));
        let ok = w.query(&sql, &[]).is_ok();
        let (rows,): (i64,) = sqlx::query_as("SELECT count(*) FROM t")
            .fetch_one(&mut c)
            .await
            .unwrap();
        assert_eq!(rows, if ok { n as i64 } else { 0 }, "{n} rows, ok: {ok}");
        *if ok { &mut stored } else { &mut interrupted } += 1;
        sqlx::query("DELETE FROM t").execute(&mut c).await.unwrap();
    }
    assert!(stored > 0 && interrupted > 0, "{stored} {interrupted}");
}

/// Both are one instruction, during which SQLite asks nobody whether to go on.
#[tokio::test]
async fn a_big_table_is_not_counted_or_emptied_here() {
    let (mut c, path) = setup("big").await;
    let count = "SELECT Count(*) FROM t";
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    assert!(r.query(count, &[]).is_ok());
    sqlx::query("INSERT INTO t(b) VALUES(zeroblob(20000000))")
        .execute(&mut c)
        .await
        .unwrap();
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_all(&mut c)
        .await
        .unwrap();
    // Looked at now and then for a statement that is in use, and at once for a new one.
    let refused = (0..200).filter(|_| r.query(count, &[]).is_err()).count();
    assert!(refused > 100, "{refused}");
    assert!(r.query("SELECT count(*) FROM t", &[]).is_err());
    assert!(r.query("SELECT count(*) FROM t WHERE id > 0", &[]).is_ok());
    let mut w = ReadConn::open_rw(&path, 50, &[]).unwrap();
    assert!(w.query("DELETE FROM t", &[]).is_err());
    assert!(w.query("DELETE FROM t WHERE id = 1", &[]).is_ok());
}

/// A long result comes in parts, in order, and none of its text is split between two.
#[tokio::test]
async fn a_long_result_comes_in_parts() {
    let (_c, path) = setup("parts").await;
    let mut r = ReadConn::open(&path, 50, &[]).unwrap();
    let numbers = |to: usize, text: &str| {
        format!("WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t WHERE n < {to}) SELECT n, {text} FROM t")
    };
    for (rows, text, parts) in [
        (0, "'é' || n", 0),
        (1, "'é' || n", 0),
        (128, "'é' || n", 0),
        (129, "'é' || n", 1),
        (1000, "'é' || n", 7),
        // Large values end a part sooner.
        (4, "'é' || n || hex(zeroblob(150000))", 3),
    ] {
        let sql = if rows == 0 {
            "SELECT 1, 'a' WHERE 1 = 0".to_owned()
        } else {
            numbers(rows, text)
        };
        for _ in 0..2 {
            let mut last = r.query(&sql, &[]).unwrap();
            let mut all = std::mem::take(&mut last.before);
            assert_eq!(all.len(), parts, "{rows} rows");
            all.push(last);
            let mut n = 0_i64;
            for part in &all {
                for at in (0..part.cells.len()).step_by(part.width()) {
                    n += 1;
                    assert!(matches!(part.get(at), CellRef::Int(i) if i == n));
                    assert!(
                        matches!(part.get(at + 1), CellRef::Text(t) if t.starts_with(&format!("é{n}")))
                    );
                }
            }
            assert_eq!(n, i64::try_from(rows).unwrap());
        }
    }
}

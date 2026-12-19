use loco_orm_sqlite_ffi::direct::{Param, ReadConn};
use sqlx::{Connection, Row, SqliteConnection};
use std::time::Instant;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let path = std::env::temp_dir().join(format!("micro-{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let mut c = SqliteConnection::connect(&url).await.unwrap();
    sqlx::query("CREATE TABLE u(id INTEGER PRIMARY KEY, name TEXT, email TEXT, age INTEGER, score REAL, created_at DATETIME, updated_at DATETIME)")
        .execute(&mut c).await.unwrap();
    for i in 0..1000 {
        sqlx::query("INSERT INTO u(name,email,age,score,created_at,updated_at) VALUES(?,?,?,?,'2024-01-02 03:04:05.123456','2024-01-02 03:04:05.123456')")
            .bind(format!("user{i}")).bind(format!("u{i}@x.com")).bind(i).bind(f64::from(i) * 1.5)
            .execute(&mut c).await.unwrap();
    }
    let sql = "SELECT id,name,email,age,score,created_at,updated_at FROM u ORDER BY id LIMIT 100";
    let iters: usize = std::env::var("ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let mode = std::env::var("MODE").unwrap_or_else(|_| "both".into());
    let mut tot = 0usize;
    if mode != "direct" {
        for _ in 0..200 {
            tot += sqlx::query(sql).fetch_all(&mut c).await.unwrap().len();
        }
        let t = Instant::now();
        for _ in 0..iters {
            let rows = sqlx::query(sql).fetch_all(&mut c).await.unwrap();
            for r in &rows {
                tot += r.try_get_unchecked::<i64, _>(0).unwrap() as usize;
            }
        }
        println!(
            "sqlx   fetch_all 100 rows: {:.1} us/op",
            t.elapsed().as_secs_f64() * 1e6 / iters as f64
        );
    }
    if mode != "sqlx" {
        // WAL file: the sqlx connection made the db; make sure it is in WAL before opening a reader.
        sqlx::query("PRAGMA journal_mode=WAL")
            .fetch_all(&mut c)
            .await
            .unwrap();
        let mut rc = ReadConn::open(
            &path,
            50,
            &[("mmap_size", "134217728"), ("cache_size", "2000")],
        )
        .unwrap();
        for _ in 0..200 {
            tot += rc.query(sql, &[]).unwrap().cells.len();
        }
        let t = Instant::now();
        for _ in 0..iters {
            tot += rc.query(sql, &[]).unwrap().cells.len();
        }
        println!(
            "ReadConn query 100 rows: {:.1} us/op",
            t.elapsed().as_secs_f64() * 1e6 / iters as f64
        );
        let t = Instant::now();
        for i in 0..iters {
            tot += rc
                .query(
                    "SELECT * FROM u WHERE id = ?",
                    &[Param::Int((i % 1000) as i64 + 1)],
                )
                .unwrap()
                .cells
                .len();
        }
        println!(
            "ReadConn point read: {:.1} us/op",
            t.elapsed().as_secs_f64() * 1e6 / iters as f64
        );
        let t = Instant::now();
        for i in 0..iters {
            let r = sqlx::query("SELECT * FROM u WHERE id = ?")
                .bind((i % 1000) as i64 + 1)
                .fetch_optional(&mut c)
                .await
                .unwrap();
            tot += usize::from(r.is_some());
        }
        println!(
            "sqlx   point read: {:.1} us/op",
            t.elapsed().as_secs_f64() * 1e6 / iters as f64
        );
    }
    eprintln!("{tot}");
    let _ = std::fs::remove_file(&path);
}

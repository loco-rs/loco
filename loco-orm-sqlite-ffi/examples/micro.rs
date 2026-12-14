use loco_orm_sqlite_ffi::direct::{query, Param};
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
            .bind(format!("user{i}")).bind(format!("u{i}@x.com")).bind(i).bind(i as f64 * 1.5)
            .execute(&mut c).await.unwrap();
    }
    let sql = "SELECT id,name,email,age,score,created_at,updated_at FROM u ORDER BY id LIMIT 100";
    let iters: usize = std::env::var("ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let mode = std::env::var("MODE").unwrap_or_else(|_| "both".into());
    let mut tot = 0usize;
    if mode != "direct" && mode != "lockonly" {
        for _ in 0..200 { tot += sqlx::query(sql).fetch_all(&mut c).await.unwrap().len(); }
        let t = Instant::now();
        for _ in 0..iters {
            let rows = sqlx::query(sql).fetch_all(&mut c).await.unwrap();
            for r in &rows { tot += r.try_get_unchecked::<i64,_>(0).unwrap() as usize; }
        }
        println!("sqlx   fetch_all 100 rows: {:.1} us/op", t.elapsed().as_secs_f64() * 1e6 / iters as f64);
    }
    if mode == "lockonly" {
        let t = Instant::now();
        for _ in 0..iters { let h = c.lock_handle().await.unwrap(); drop(h); }
        println!("lock_handle only: {:.1} us/op", t.elapsed().as_secs_f64() * 1e6 / iters as f64);
        return;
    }
    if mode != "sqlx" {
        for _ in 0..200 { let mut h = c.lock_handle().await.unwrap(); tot += query(&mut h, sql, &[]).unwrap().cells.len(); }
        let t = Instant::now();
        for _ in 0..iters {
            let mut h = c.lock_handle().await.unwrap();
            let r = query(&mut h, sql, &[]).unwrap();
            tot += r.cells.len();
        }
        println!("direct lock_handle+query 100 rows: {:.1} us/op", t.elapsed().as_secs_f64() * 1e6 / iters as f64);
        // point read cost
        let t = Instant::now();
        for i in 0..iters {
            let mut h = c.lock_handle().await.unwrap();
            let r = query(&mut h, "SELECT * FROM u WHERE id = ?", &[Param::Int((i % 1000) as i64 + 1)]).unwrap();
            tot += r.cells.len();
        }
        println!("direct point read: {:.1} us/op", t.elapsed().as_secs_f64() * 1e6 / iters as f64);
        let t = Instant::now();
        for i in 0..iters {
            let r = sqlx::query("SELECT * FROM u WHERE id = ?").bind((i % 1000) as i64 + 1).fetch_optional(&mut c).await.unwrap();
            tot += r.is_some() as usize;
        }
        println!("sqlx   point read: {:.1} us/op", t.elapsed().as_secs_f64() * 1e6 / iters as f64);
    }
    eprintln!("{tot}");
    let _ = std::fs::remove_file(&path);
}

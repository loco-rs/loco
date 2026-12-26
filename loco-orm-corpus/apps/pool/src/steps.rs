//! Workload steps. Each builds its own pool from the run's URL and returns the JSON `value`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};
use serde_json::{json, Value};

pub static PG: AtomicBool = AtomicBool::new(false);
pub static URL: OnceLock<String> = OnceLock::new();
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("Q01", |db| Box::pin(q01(db))),
    ("Q02", |db| Box::pin(q02(db))),
    ("Q03", |db| Box::pin(q03(db))),
    ("Q04", |db| Box::pin(q04(db))),
    ("Q05", |db| Box::pin(q05(db))),
    ("Q06", |db| Box::pin(q06(db))),
    ("Q07", |db| Box::pin(q07(db))),
];

fn pg() -> bool {
    PG.load(Ordering::Relaxed)
}

/// A fresh pool of `max` connections whose checkout waits `timeout_ms`.
async fn pool(max: u32, timeout_ms: u64) -> Db {
    let opts = ConnectOptions::new(URL.get().unwrap().clone())
        .max_connections(max)
        .acquire_timeout(Duration::from_millis(timeout_ms));
    Db::connect_with(opts).await.unwrap()
}

/// `[open, busy, idle, waiting]` as Rails' `pool.stat` reports `connections`, `busy`, `idle`, `waiting`.
fn stat(db: &Db) -> Value {
    let s = db.pool_status();
    json!([s.size, s.busy(), s.idle, s.waiting])
}

async fn one(c: &impl Executor) -> i64 {
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(c)
        .await
        .unwrap()
        .0
}

/// The timeout message with its two measured numbers hidden, as the harness prints it for both sides.
fn normalized(message: &str) -> String {
    let mut out = String::new();
    let mut chars = message.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut seen_dot = false;
            while let Some(&n) = chars.peek() {
                if n.is_ascii_digit() || (n == '.' && !seen_dot) {
                    seen_dot |= n == '.';
                    chars.next();
                } else {
                    break;
                }
            }
            out.push('N');
        } else {
            out.push(c);
        }
    }
    out
}

/// Q01 a pool of three: before use, with three leases, after they are returned.
async fn q01(_: &Db) -> Value {
    let db = pool(3, 1000).await;
    // `Db::connect_with` opens one connection to check the URL (Rails connects lazily); close it.
    db.flush_idle(0).await;
    let initial = stat(&db);
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    let c = db.acquire().await.unwrap();
    let leased = stat(&db);
    drop((a, b, c));
    // The connections go back to the pool as the guards drop.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let released = stat(&db);
    json!({"max": 3, "initial": initial, "leased": leased, "released": released})
}

/// Q02 `with_connection`: one busy connection inside the block, none after, the value read.
async fn q02(_: &Db) -> Value {
    let db = pool(2, 1000).await;
    let conn = db.acquire().await.unwrap();
    let inside = stat(&db);
    let v = one(&conn).await;
    drop(conn);
    tokio::time::sleep(Duration::from_millis(100)).await;
    json!({"inside": inside, "value": v, "after": stat(&db)})
}

/// Q03 a pool of one with its connection leased: the second checkout times out.
async fn q03(_: &Db) -> Value {
    let db = pool(1, 250).await;
    let held = db.acquire().await.unwrap();
    let out = match db.acquire().await {
        Ok(_) => json!({"error": null}),
        Err(e @ Error::PoolTimeout { timeout, .. }) => json!({
            "class": e.label(),
            "timeout": format!("{:.3}", timeout.as_secs_f64()),
            "message": normalized(&e.to_string()),
        }),
        Err(e) => json!({"error": e.label()}),
    };
    drop(held);
    out
}

/// Q04 six tasks over a pool of two: all finish, never more than two busy.
async fn q04(_: &Db) -> Value {
    let db = pool(2, 5000).await;
    let top = Arc::new(AtomicUsize::new(0));
    let mut tasks = Vec::new();
    for _ in 0..6 {
        let (db, top) = (db.clone(), top.clone());
        tasks.push(tokio::spawn(async move {
            let conn = db.acquire().await.unwrap();
            top.fetch_max(db.pool_status().busy(), Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(100)).await;
            let v = one(&conn).await;
            drop(conn);
            v
        }));
    }
    let mut done = 0;
    for t in tasks {
        done += t.await.unwrap();
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    json!({"done": done, "never_over_pool": top.load(Ordering::SeqCst) <= 2, "after": stat(&db)})
}

/// Q05 four tasks hold a connection longer than the checkout timeout, over a pool of two.
async fn q05(_: &Db) -> Value {
    let db = pool(2, 200).await;
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            match db.acquire().await {
                Ok(conn) => {
                    tokio::time::sleep(Duration::from_millis(700)).await;
                    drop(conn);
                    "ok".to_string()
                }
                Err(e) => e.label().to_string(),
            }
        }));
    }
    let mut out = Vec::new();
    for t in tasks {
        out.push(t.await.unwrap());
    }
    out.sort();
    json!(out)
}

/// Q06 `disconnect!`: idle connections close, the pool opens a new one on the next use.
async fn q06(_: &Db) -> Value {
    let db = pool(2, 1000).await;
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    drop((a, b));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = stat(&db);
    db.flush_idle(0).await;
    let after_disconnect = stat(&db);
    let conn = db.acquire().await.unwrap();
    let v = one(&conn).await;
    drop(conn);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let after_use = stat(&db);
    json!({"before": before, "after_disconnect": after_disconnect, "value": v, "after_use": after_use})
}

/// Q07 a leased connection whose backend is terminated: `verify` puts a new backend in its place.
async fn q07(_: &Db) -> Value {
    if !pg() {
        return json!({"n_a": "sqlite"});
    }
    let db = pool(2, 1000).await;
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(&a)
        .await
        .unwrap()
        .0;
    let killed = raw::query::<(bool,)>(&format!("SELECT pg_terminate_backend({pid})"))
        .one()
        .on(&b)
        .await
        .unwrap()
        .0;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let dead = raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&a)
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(|e| e.label().to_string());
    a.verify().await.unwrap();
    let again = one(&a).await;
    let new_pid = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(&a)
        .await
        .unwrap()
        .0;
    json!({"terminated": killed, "after_kill": dead, "after_verify": again, "new_backend": new_pid != pid})
}

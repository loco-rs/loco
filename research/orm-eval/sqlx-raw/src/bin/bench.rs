use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};
use sqlx_raw_bench::models::{Post, User};
use sqlx_raw_bench::{open_fresh, scenario};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const RUNS: usize = 5;

async fn time<F, Fut>(n: usize, mut f: F) -> anyhow::Result<f64>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<()>>,
{
    let mut per_op = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let start = Instant::now();
        for i in 0..n {
            f(i).await?;
        }
        per_op.push(start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    per_op.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Ok(per_op[RUNS / 2])
}

/// loco-orm's exact form: one `pool.acquire()`, then every statement on that connection.
async fn users_with_posts_acq(db: &SqlitePool) -> anyhow::Result<Vec<(User, Vec<Post>)>> {
    let mut c = db.acquire().await?;
    let users: Vec<User> = sqlx::query_as("SELECT * FROM users ORDER BY id LIMIT 100")
        .fetch_all(&mut *c)
        .await?;
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
    let mut sep = qb.separated(", ");
    for u in &users {
        sep.push_bind(u.id);
    }
    qb.push(")");
    let mut posts: Vec<Post> = qb.build_query_as().fetch_all(&mut *c).await?;
    let mut out: Vec<(User, Vec<Post>)> = users.into_iter().map(|u| (u, Vec::new())).collect();
    let idx: std::collections::HashMap<i64, usize> =
        out.iter().enumerate().map(|(i, (u, _))| (u.id, i)).collect();
    for p in posts.drain(..) {
        out[idx[&p.user_id]].1.push(p);
    }
    Ok(out)
}

async fn users_with_posts(db: &SqlitePool) -> anyhow::Result<Vec<(User, Vec<Post>)>> {
    let users: Vec<User> = sqlx::query_as("SELECT * FROM users ORDER BY id LIMIT 100")
        .fetch_all(db)
        .await?;
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
    let mut sep = qb.separated(", ");
    for u in &users {
        sep.push_bind(u.id);
    }
    qb.push(")");
    let mut posts: Vec<Post> = qb.build_query_as().fetch_all(db).await?;
    let mut out: Vec<(User, Vec<Post>)> = users.into_iter().map(|u| (u, Vec::new())).collect();
    let idx: std::collections::HashMap<i64, usize> = out
        .iter()
        .enumerate()
        .map(|(i, (u, _))| (u.id, i))
        .collect();
    for p in posts.drain(..) {
        out[idx[&p.user_id]].1.push(p);
    }
    Ok(out)
}

/// BENCH_RAW_ACQUIRE=1: `pool.acquire()` then `fetch_all(&mut *c)` (loco-orm's form) instead of `fetch_all(&pool)`.
fn acquire_form() -> bool {
    std::env::var_os("BENCH_RAW_ACQUIRE").is_some()
}

async fn list100(db: &SqlitePool) -> anyhow::Result<Vec<Post>> {
    let q = sqlx::query_as("SELECT * FROM posts ORDER BY id LIMIT 100");
    Ok(if acquire_form() {
        let mut c = db.acquire().await?;
        q.fetch_all(&mut *c).await?
    } else {
        q.fetch_all(db).await?
    })
}

async fn eager(db: &SqlitePool) -> anyhow::Result<Vec<(User, Vec<Post>)>> {
    if acquire_form() { users_with_posts_acq(db).await } else { users_with_posts(db).await }
}

async fn drive(db: &SqlitePool, tasks: usize, dur: Duration) -> (u64, f64) {
    let stop = Arc::new(AtomicBool::new(false));
    let total = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for t in 0..tasks {
        let (db, stop, total) = (db.clone(), stop.clone(), total.clone());
        set.spawn(async move {
            let mut i = t * 37;
            let mut n = 0u64;
            while !stop.load(Ordering::Relaxed) {
                let p: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
                    .bind((i % 1000) as i64 + 1)
                    .fetch_one(&db)
                    .await
                    .unwrap();
                std::hint::black_box(p);
                i += 1;
                n += 1;
            }
            total.fetch_add(n, Ordering::Relaxed);
        });
    }
    tokio::time::sleep(dur).await;
    stop.store(true, Ordering::Relaxed);
    while set.join_next().await.is_some() {}
    (total.load(Ordering::Relaxed), start.elapsed().as_secs_f64())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let path = std::env::var("BENCH_SQLITE").unwrap_or_else(|_| "data/bench.db".into());
    if let Some(d) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(d)?;
    }
    let db = open_fresh(&path).await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    let t0: DateTime<Utc> = "2026-01-01T00:00:00Z".parse()?;
    for u in 0..100 {
        let (uid,): (i64,) = sqlx::query_as(
            "INSERT INTO users (email, name, created_at) VALUES (?, ?, ?) RETURNING id",
        )
        .bind(format!("u{u}@x.test"))
        .bind(format!("User {u}"))
        .bind(t0)
        .fetch_one(&db)
        .await?;
        for p in 0..10 {
            scenario::insert_post(
                &db,
                uid,
                &format!("P{u}-{p}"),
                Some("body"),
                p,
                Some(t0),
                t0,
            )
            .await?;
        }
    }

    if std::env::var("BENCH_MODE").as_deref() == Ok("concurrent") {
        let secs: u64 = std::env::var("BENCH_CONC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
        let counts: Vec<usize> = std::env::var("BENCH_CONC")
            .unwrap_or_else(|_| "1,8,32".into())
            .split(',')
            .map(|s| s.trim().parse().unwrap())
            .collect();
        let mut out = serde_json::Map::new();
        for n in counts {
            let _ = drive(&db, n, Duration::from_secs(1)).await;
            let (ops, wall) = drive(&db, n, Duration::from_secs(secs)).await;
            eprintln!("  tasks={n}: {ops} ops in {wall:.2}s = {:.0} ops/s", ops as f64 / wall);
            out.insert(n.to_string(), json!(ops as f64 / wall));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "orm": "sqlx 0.9.1 (raw SQL)", "backend": "sqlite",
                "scenario": "b1 find by pk, N concurrent tasks, one pool of 32 connections, fixed duration",
                "unit": "ops/s", "concurrent_b1_ops_per_s": out,
            }))?
        );
        return Ok(());
    }

    if let Ok(only) = std::env::var("BENCH_ONLY") {
        // profiling aid (mirrors loco-orm's): run just b2 or b5 in a loop, BENCH_ITERS times
        let n: usize = std::env::var("BENCH_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(1000);
        for _ in 0..n {
            if only == "b2" {
                let ps = list100(&db).await?;
                std::hint::black_box(ps);
            } else {
                std::hint::black_box(eager(&db).await?);
            }
        }
        return Ok(());
    }

    let b1 = time(10_000, |i| {
        let db = db.clone();
        async move {
            let p: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
                .bind((i % 1000) as i64 + 1)
                .fetch_one(&db)
                .await?;
            std::hint::black_box(p);
            Ok(())
        }
    })
    .await?;

    let b2 = time(1_000, |_| {
        let db = db.clone();
        async move {
            let ps = list100(&db).await?;
            assert_eq!(ps.len(), 100);
            std::hint::black_box(ps);
            Ok(())
        }
    })
    .await?;

    let b3 = time(5_000, |i| {
        let db = db.clone();
        async move {
            let p = scenario::insert_post(&db, 1, &format!("new{i}"), None, 0, None, t0).await?;
            std::hint::black_box(p);
            Ok(())
        }
    })
    .await?;

    // restore the 100x10 data set for b4/b5 (not timed)
    sqlx::query("DELETE FROM posts WHERE id > 1000")
        .execute(&db)
        .await?;

    // b4: post loaded once; each op changes `votes` and writes that one column.
    let mut loaded: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
        .bind(1_i64)
        .fetch_one(&db)
        .await?;
    let mut votes = loaded.votes;
    let b4 = {
        let mut per_op = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..5_000 {
                votes += 1;
                loaded.votes = votes;
                sqlx::query("UPDATE posts SET votes = ? WHERE id = ?")
                    .bind(loaded.votes)
                    .bind(loaded.id)
                    .execute(&db)
                    .await?;
            }
            per_op.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
        }
        per_op.sort_by(|a, b| a.partial_cmp(b).unwrap());
        per_op[RUNS / 2]
    };

    let b5 = time(200, |_| {
        let db = db.clone();
        async move {
            let r = eager(&db).await?;
            assert_eq!(r.len(), 100);
            assert_eq!(r[0].1.len(), 10);
            std::hint::black_box(r);
            Ok(())
        }
    })
    .await?;

    let out = json!({
        "orm": "sqlx 0.9.1 (raw SQL, query_as + FromRow)",
        "backend": "sqlite",
        "unit": "us/op (median of 5 runs)",
        "b1_find_by_pk": b1,
        "b2_list_100": b2,
        "b3_insert": b3,
        "b4_update_one_column": b4,
        "b5_eager_100_users_posts": b5,
        "notes": "b4: post loaded once, each op = one UPDATE of `votes`; b5 = 2 statements (users, posts WHERE user_id IN (...100 binds)) + grouping in Rust"
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

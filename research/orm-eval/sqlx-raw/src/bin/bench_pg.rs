//! b1-b5 and the concurrent-b1 scenario on PostgreSQL with raw sqlx (same SQL as bench.rs, `$n` placeholders).
//! Env: BENCH_PG_URL (fresh empty database), BENCH_MODE=serial|concurrent, BENCH_CONC, BENCH_CONC_SECS,
//! BENCH_POOL_CHECK=off (diagnostic: test_before_acquire(false)).
use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Postgres, QueryBuilder};
use sqlx_raw_bench::models::{Post, User};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const RUNS: usize = 5;
const POOL: u32 = 32;

const DDL: [&str; 5] = [
    "DROP TABLE IF EXISTS posts",
    "DROP TABLE IF EXISTS users",
    "CREATE TABLE users (id BIGSERIAL PRIMARY KEY, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL)",
    "CREATE TABLE posts (id BIGSERIAL PRIMARY KEY, user_id BIGINT NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT NULL, \
     votes BIGINT NOT NULL DEFAULT 0, published_at TIMESTAMPTZ NULL, created_at TIMESTAMPTZ NOT NULL, updated_at TIMESTAMPTZ NOT NULL)",
    "CREATE INDEX posts_user_id ON posts(user_id)",
];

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

async fn insert_post<'e, E: sqlx::PgExecutor<'e>>(
    db: E,
    user_id: i64,
    title: &str,
    body: Option<&str>,
    votes: i64,
    published_at: Option<DateTime<Utc>>,
    at: DateTime<Utc>,
) -> sqlx::Result<Post> {
    sqlx::query_as(
        "INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $6) RETURNING *",
    )
    .bind(user_id)
    .bind(title)
    .bind(body)
    .bind(votes)
    .bind(published_at)
    .bind(at)
    .fetch_one(db)
    .await
}

async fn users_with_posts(db: &PgPool) -> anyhow::Result<Vec<(User, Vec<Post>)>> {
    let users: Vec<User> = sqlx::query_as("SELECT * FROM users ORDER BY id LIMIT 100").fetch_all(db).await?;
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
    let mut sep = qb.separated(", ");
    for u in &users {
        sep.push_bind(u.id);
    }
    qb.push(")");
    let mut posts: Vec<Post> = qb.build_query_as().fetch_all(db).await?;
    let mut out: Vec<(User, Vec<Post>)> = users.into_iter().map(|u| (u, Vec::new())).collect();
    let idx: std::collections::HashMap<i64, usize> = out.iter().enumerate().map(|(i, (u, _))| (u.id, i)).collect();
    for p in posts.drain(..) {
        out[idx[&p.user_id]].1.push(p);
    }
    Ok(out)
}

async fn drive(db: &PgPool, tasks: usize, dur: Duration) -> (u64, f64) {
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
                let p: Post = sqlx::query_as("SELECT * FROM posts WHERE id = $1")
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
    let url = std::env::var("BENCH_PG_URL")?;
    let check = std::env::var("BENCH_POOL_CHECK").map(|v| v != "off").unwrap_or(true);
    let db = PgPoolOptions::new().max_connections(POOL).test_before_acquire(check).connect(&url).await?;
    for stmt in DDL {
        sqlx::query(stmt).execute(&db).await?;
    }
    let t0: DateTime<Utc> = "2026-01-01T00:00:00Z".parse()?;
    for u in 0..100 {
        let (uid,): (i64,) = sqlx::query_as("INSERT INTO users (email, name, created_at) VALUES ($1, $2, $3) RETURNING id")
            .bind(format!("u{u}@x.test"))
            .bind(format!("User {u}"))
            .bind(t0)
            .fetch_one(&db)
            .await?;
        for p in 0..10 {
            insert_post(&db, uid, &format!("P{u}-{p}"), Some("body"), p, Some(t0), t0).await?;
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
                "orm": "sqlx 0.9.1 (raw SQL)", "backend": "postgres",
                "scenario": "b1 find by pk, N concurrent tasks, one pool of 32 connections, fixed duration",
                "unit": "ops/s", "concurrent_b1_ops_per_s": out,
            }))?
        );
        return Ok(());
    }

    // BENCH_RAW_CONN=1: diagnostic floor. One connection checked out once; b1/b3/b4 run on `&mut *conn`
    // (no pool acquire/release per statement). Prints a second JSON and exits.
    if std::env::var_os("BENCH_RAW_CONN").is_some() {
        let mut c = db.acquire().await?;
        let med = |v: Vec<f64>| { let mut v = v; v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] };
        let mut s1 = Vec::new();
        for _ in 0..RUNS { let st = Instant::now(); for i in 0..10_000 {
            let p: Post = sqlx::query_as("SELECT * FROM posts WHERE id = $1").bind((i % 1000) as i64 + 1).fetch_one(&mut *c).await?; std::hint::black_box(p); }
            s1.push(st.elapsed().as_secs_f64() * 1e6 / 10_000.0); }
        let mut s3 = Vec::new();
        for _ in 0..RUNS { let st = Instant::now(); for i in 0..5_000 {
            let p = insert_post(&mut *c, 1, &format!("new{i}"), None, 0, None, t0).await?; std::hint::black_box(p); }
            s3.push(st.elapsed().as_secs_f64() * 1e6 / 5_000.0); }
        let mut s4 = Vec::new();
        let mut votes = 0i64;
        for _ in 0..RUNS { let st = Instant::now(); for _ in 0..5_000 { votes += 1;
            sqlx::query("UPDATE posts SET votes = $1 WHERE id = $2").bind(votes).bind(1_i64).execute(&mut *c).await?; }
            s4.push(st.elapsed().as_secs_f64() * 1e6 / 5_000.0); }
        sqlx::query("DELETE FROM posts WHERE id > 1000").execute(&mut *c).await?;
        let mut s2 = Vec::new();
        for _ in 0..RUNS { let st = Instant::now(); for _ in 0..1_000 {
            let ps: Vec<Post> = sqlx::query_as("SELECT * FROM posts ORDER BY id LIMIT 100").fetch_all(&mut *c).await?;
            assert_eq!(ps.len(), 100); std::hint::black_box(ps); }
            s2.push(st.elapsed().as_secs_f64() * 1e6 / 1_000.0); }
        let mut s5 = Vec::new();
        for _ in 0..RUNS { let st = Instant::now(); for _ in 0..200 {
            let users: Vec<User> = sqlx::query_as("SELECT * FROM users ORDER BY id LIMIT 100").fetch_all(&mut *c).await?;
            let mut qb: QueryBuilder<Postgres> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
            let mut sep = qb.separated(", ");
            for u in &users { sep.push_bind(u.id); }
            qb.push(")");
            let mut posts: Vec<Post> = qb.build_query_as().fetch_all(&mut *c).await?;
            let mut out: Vec<(User, Vec<Post>)> = users.into_iter().map(|u| (u, Vec::new())).collect();
            let idx: std::collections::HashMap<i64, usize> = out.iter().enumerate().map(|(i, (u, _))| (u.id, i)).collect();
            for p in posts.drain(..) { out[idx[&p.user_id]].1.push(p); }
            assert_eq!(out.len(), 100); assert_eq!(out[0].1.len(), 10);
            std::hint::black_box(out); }
            s5.push(st.elapsed().as_secs_f64() * 1e6 / 200.0); }
        println!("{}", json!({"mode": "single connection, no pool per op", "b1_find_by_pk": med(s1), "b2_list_100": med(s2), "b3_insert": med(s3), "b4_update_one_column": med(s4), "b5_eager_100_users_posts": med(s5)}));
        return Ok(());
    }

    let b1 = time(10_000, |i| {
        let db = db.clone();
        async move {
            let p: Post = sqlx::query_as("SELECT * FROM posts WHERE id = $1").bind((i % 1000) as i64 + 1).fetch_one(&db).await?;
            std::hint::black_box(p);
            Ok(())
        }
    })
    .await?;
    let b2 = time(1_000, |_| {
        let db = db.clone();
        async move {
            let ps: Vec<Post> = sqlx::query_as("SELECT * FROM posts ORDER BY id LIMIT 100").fetch_all(&db).await?;
            assert_eq!(ps.len(), 100);
            std::hint::black_box(ps);
            Ok(())
        }
    })
    .await?;
    let b3 = time(5_000, |i| {
        let db = db.clone();
        async move {
            let p = insert_post(&db, 1, &format!("new{i}"), None, 0, None, t0).await?;
            std::hint::black_box(p);
            Ok(())
        }
    })
    .await?;
    sqlx::query("DELETE FROM posts WHERE id > 1000").execute(&db).await?;
    let mut loaded: Post = sqlx::query_as("SELECT * FROM posts WHERE id = $1").bind(1_i64).fetch_one(&db).await?;
    let mut votes = loaded.votes;
    let b4 = {
        let mut per_op = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..5_000 {
                votes += 1;
                loaded.votes = votes;
                sqlx::query("UPDATE posts SET votes = $1 WHERE id = $2").bind(loaded.votes).bind(loaded.id).execute(&db).await?;
            }
            per_op.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
        }
        per_op.sort_by(|a, b| a.partial_cmp(b).unwrap());
        per_op[RUNS / 2]
    };
    let b5 = time(200, |_| {
        let db = db.clone();
        async move {
            let r = users_with_posts(&db).await?;
            assert_eq!(r.len(), 100);
            assert_eq!(r[0].1.len(), 10);
            std::hint::black_box(r);
            Ok(())
        }
    })
    .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "orm": "sqlx 0.9.1 (raw SQL, query_as + FromRow)", "backend": "postgres",
            "unit": "us/op (median of 5 runs)",
            "b1_find_by_pk": b1, "b2_list_100": b2, "b3_insert": b3,
            "b4_update_one_column": b4, "b5_eager_100_users_posts": b5,
        }))?
    );
    Ok(())
}

//! b1-b5 (serial) and the b1 concurrency scenario against loco-orm, the way its guide writes them.
//!
//! Environment (same protocol as every stack in research/orm-eval/bench2):
//!   BENCH_BACKEND   sqlite (default) | postgres
//!   BENCH_PG_URL    postgres://user:pass@host/db   (a fresh, empty database; required for postgres)
//!   BENCH_SQLITE    path of the SQLite file (default ./data/bench.sqlite; deleted first)
//!   BENCH_MODE      serial (default) | concurrent
//!   BENCH_CONC      task counts for concurrent mode (default 1,8,32)
//!   BENCH_CONC_SECS seconds measured per task count (default 5)
//! JSON goes to stdout; progress to stderr.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use loco_orm_eval_bench::{HookedPost, TxPost, Post, User, POSTGRES_DDL, POSTGRES_INDEX, SQLITE_DDL, SQLITE_INDEX};
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use serde_json::{json, Value};

const RUNS: usize = 5;
const POOL: u32 = 32;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

async fn setup(backend: &str) -> Db {
    let (url, ddl, index): (String, &[&str], &str) = if backend == "postgres" {
        (std::env::var("BENCH_PG_URL").expect("BENCH_PG_URL"), &POSTGRES_DDL, POSTGRES_INDEX)
    } else {
        let path = std::env::var("BENCH_SQLITE").unwrap_or_else(|_| "data/bench.sqlite".into());
        if let Some(dir) = std::path::Path::new(&path).parent() {
            std::fs::create_dir_all(dir).ok();
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{suffix}"));
        }
        (format!("sqlite://{path}?mode=rwc"), &SQLITE_DDL, SQLITE_INDEX)
    };
    let mut options = ConnectOptions::new(url).max_connections(POOL);
    if backend != "postgres" {
        options = options.journal_mode(JournalMode::Wal).synchronous(Synchronous::Normal);
    }
    let db = Db::connect_with(options).await.expect("connect");
    {
        let raw = db.raw_connection();
        for stmt in ddl {
            raw.execute(stmt).await.expect("ddl");
        }
        raw.execute(index).await.expect("index");
    }
    // 100 users x 10 posts, through the ORM (not timed).
    for u in 0..100 {
        let user = User::new()
            .email(format!("u{u}@x.test"))
            .name(format!("User {u}"))
            .create(&db)
            .await
            .expect("seed user");
        for p in 0..10 {
            Post::new()
                .user_id(user.id)
                .title(format!("P{u}-{p}"))
                .body("body".to_owned())
                .votes(p)
                .create(&db)
                .await
                .expect("seed post");
        }
    }
    db
}

async fn serial(backend: &str) -> Value {
    let db = setup(backend).await;
    let db = &db;
    // b3 inserts for a 101st user so b5 (first 100 users) still loads 100 x 10 posts.
    if let Ok(only) = std::env::var("BENCH_ONLY") {
        // profiling aid: run just one op in a loop (BENCH_ITERS times), print nothing but a marker
        let n: usize = std::env::var("BENCH_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(1000);
        for _ in 0..n {
            if only == "b2" {
                std::hint::black_box(Post::query().order_by(Post::id).limit(100).all(db).await.unwrap());
            } else {
                std::hint::black_box(User::query().with(User::posts).order_by(User::id).limit(100).all(db).await.unwrap());
            }
        }
        return json!({"only": only, "iters": n});
    }
    let sink = User::new().email("sink@x.test".to_owned()).name("Sink".to_owned()).create(db).await.unwrap();

    let b1 = {
        let mut samples = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for i in 0..10_000 {
                let id = (i % 1000) as i64 + 1;
                let p = Post::find(Id::<Post>::new(id), db).await.unwrap();
                std::hint::black_box(p);
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / 10_000.0);
        }
        eprintln!("  b1 samples {samples:.1?}");
        median(samples)
    };
    let b2 = {
        let mut samples = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..1_000 {
                let posts = Post::query().order_by(Post::id).limit(100).all(db).await.unwrap();
                assert_eq!(posts.len(), 100);
                std::hint::black_box(posts);
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / 1_000.0);
        }
        eprintln!("  b2 samples {samples:.1?}");
        median(samples)
    };
    let b3 = {
        let mut samples = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for i in 0..5_000 {
                let p = Post::new()
                    .user_id(sink.id)
                    .title(format!("new{i}"))
                    .create(db)
                    .await
                    .unwrap();
                std::hint::black_box(p);
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
        }
        eprintln!("  b3 samples {samples:.1?}");
        median(samples)
    };
    // restore the 100x10 data set for b4/b5 (not timed): the b3 rows belong to the sink user.
    {
        let raw = db.raw_connection();
        raw.execute(&format!("DELETE FROM posts WHERE user_id = {}", sink.id.get())).await.unwrap();
    }
    let mut post = Post::find(Id::<Post>::new(1), db).await.unwrap();
    let b4 = {
        let mut samples = Vec::new();
        let mut votes = 0i64;
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..5_000 {
                votes += 1;
                post = post.clone().change().votes(votes).update(db).await.unwrap();
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
        }
        eprintln!("  b4 samples {samples:.1?}");
        median(samples)
    };
    let b5 = {
        let mut samples = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..200 {
                let users = User::query().with(User::posts).order_by(User::id).limit(100).all(db).await.unwrap();
                assert_eq!(users.len(), 100);
                assert_eq!(users.iter().map(|u| u.posts().len()).sum::<usize>(), 1000);
                std::hint::black_box(users);
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / 200.0);
        }
        eprintln!("  b5 samples {samples:.1?}");
        median(samples)
    };
    // b3/b4 with hooks: HookedPost (before_* only; P9 may skip BEGIN/COMMIT) and TxPost (+ no-op after_write: transaction kept).
    macro_rules! hooked {
        ($ty:ident, $tag:expr) => {{
            let mut b3s = Vec::new();
            for _ in 0..RUNS {
                let start = Instant::now();
                for i in 0..5_000 {
                    let p = $ty::new().user_id(sink.id).title(format!("new{i}")).create(db).await.unwrap();
                    std::hint::black_box(p);
                }
                b3s.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
            }
            {
                let raw = db.raw_connection();
                raw.execute(&format!("DELETE FROM posts WHERE user_id = {}", sink.id.get())).await.unwrap();
            }
            let mut hp = $ty::find(Id::<$ty>::new(1), db).await.unwrap();
            let mut b4s = Vec::new();
            let mut votes = 1_000_000i64;
            for _ in 0..RUNS {
                let start = Instant::now();
                for _ in 0..5_000 {
                    votes += 1;
                    hp = hp.clone().change().votes(votes).update(db).await.unwrap();
                }
                b4s.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
            }
            eprintln!("  {} b3 {b3s:.1?} b4 {b4s:.1?}", $tag);
            (median(b3s), median(b4s))
        }};
    }
    let (b3_hooked, b4_hooked) = hooked!(HookedPost, "hooked");
    let (b3_hooked_tx, b4_hooked_tx) = hooked!(TxPost, "hooked+after_write");
    json!({
        "orm": "loco-orm (this repo, typed API: find / query().order_by().limit().all() / new().create() / change().update() / with(User::posts))",
        "backend": backend,
        "unit": "us/op (median of 5 runs)",
        "b1_find_by_pk": b1,
        "b2_list_100": b2,
        "b3_insert": b3,
        "b4_update_one_column": b4,
        "b5_eager_100_users_posts": b5,
        "b3_insert_hooked": b3_hooked,
        "b4_update_hooked": b4_hooked,
        "b3_insert_hooked_tx": b3_hooked_tx,
        "b4_update_hooked_tx": b4_hooked_tx,
        "notes": "b4: post loaded once, each op = one UPDATE of `votes` via change().votes(..).update(); b5 = with(User::posts), 2 statements"
    })
}

async fn concurrent(backend: &str) -> Value {
    let db = setup(backend).await;
    let counts: Vec<usize> = std::env::var("BENCH_CONC")
        .unwrap_or_else(|_| "1,8,32".into())
        .split(',')
        .map(|s| s.trim().parse().unwrap())
        .collect();
    let secs: u64 = std::env::var("BENCH_CONC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let mut out = serde_json::Map::new();
    for n in counts {
        // warm-up: 1 second, discarded
        let _ = drive(&db, n, Duration::from_secs(1)).await;
        let (ops, wall) = drive(&db, n, Duration::from_secs(secs)).await;
        let ops_s = ops as f64 / wall;
        eprintln!("  tasks={n}: {ops} ops in {wall:.2}s = {ops_s:.0} ops/s");
        out.insert(n.to_string(), json!(ops_s));
    }
    json!({
        "orm": "loco-orm",
        "backend": backend,
        "scenario": "b1 find by pk, N concurrent tasks, one pool of 32 connections, fixed duration",
        "unit": "ops/s",
        "concurrent_b1_ops_per_s": out,
    })
}

async fn drive(db: &Db, tasks: usize, dur: Duration) -> (u64, f64) {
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
                let id = (i % 1000) as i64 + 1;
                let p = Post::find(Id::<Post>::new(id), &db).await.unwrap();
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
async fn main() {
    let backend = std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into());
    let mode = std::env::var("BENCH_MODE").unwrap_or_else(|_| "serial".into());
    let out = match mode.as_str() {
        "concurrent" => concurrent(&backend).await,
        _ => serial(&backend).await,
    };
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

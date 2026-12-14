//! b1..b5 against a fresh SQLite file (WAL, synchronous=NORMAL via the URL, docs/database.md).
use std::process::ExitCode;
use std::time::Instant;

use laravel::db;
use laravel::model::{create, update};
use laravel_bench::configure_backend as configure_quiet;
use laravel_bench::models::{Post, User};
use serde_json::json;

const PRAGMAS: &str = "&journal_mode=wal&synchronous=normal";
const RUNS: usize = 5;

fn db_path() -> String {
    std::env::var("BENCH_SQLITE")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/data/bench.sqlite").to_owned())
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

macro_rules! bench {
    ($iters:expr, |$i:ident| $body:expr) => {{
        let mut samples = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for $i in 0..$iters {
                $body;
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / $iters as f64);
        }
        (median(samples.clone()), samples)
    }};
}

/// b1 from N tasks for a fixed time. Models need the ambient application context, so tasks go through
/// `laravel::task::spawn` (not `tokio::spawn`).
async fn concurrent() -> serde_json::Value {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let secs: u64 = std::env::var("BENCH_CONC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let counts: Vec<usize> = std::env::var("BENCH_CONC")
        .unwrap_or_else(|_| "1,8,32".into())
        .split(',')
        .map(|s| s.trim().parse().unwrap())
        .collect();
    async fn drive(tasks: usize, dur: std::time::Duration) -> (u64, f64) {
        let stop = Arc::new(AtomicBool::new(false));
        let total = Arc::new(AtomicU64::new(0));
        let start = Instant::now();
        let mut handles = Vec::new();
        for t in 0..tasks {
            let (stop, total) = (stop.clone(), total.clone());
            handles.push(laravel::task::spawn(async move {
                let mut i = t * 37;
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    let id = (i % 1000) as i64 + 1;
                    std::hint::black_box(Post::find(id).await.unwrap().unwrap());
                    i += 1;
                    n += 1;
                }
                total.fetch_add(n, Ordering::Relaxed);
            }));
        }
        tokio::time::sleep(dur).await;
        stop.store(true, Ordering::Relaxed);
        for h in handles {
            h.await.unwrap();
        }
        (total.load(Ordering::Relaxed), start.elapsed().as_secs_f64())
    }
    let mut out = serde_json::Map::new();
    for n in counts {
        let _ = drive(n, std::time::Duration::from_secs(1)).await;
        let (ops, wall) = drive(n, std::time::Duration::from_secs(secs)).await;
        let ops_s = ops as f64 / wall;
        eprintln!("  tasks={n}: {ops} ops in {wall:.2}s = {ops_s:.0} ops/s");
        out.insert(n.to_string(), json!(ops_s));
    }
    json!({
        "orm": "laravel-rust",
        "backend": std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into()),
        "scenario": "b1 find by pk, N concurrent tasks, pool max 32, fixed duration",
        "unit": "ops/s",
        "concurrent_b1_ops_per_s": out,
    })
}

fn main() -> ExitCode {
    let path = db_path();
    if std::env::args().nth(1).as_deref() == Some("migrate") {
        return configure_quiet(&path, PRAGMAS).run();
    }
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{suffix}"));
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["migrate", "--force"])
        .env("BENCH_SQLITE", &path)
        .status()
        .unwrap();
    assert!(status.success(), "migrate failed");

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let out = runtime.block_on(async {
        let app = configure_quiet(&path, PRAGMAS).create();
        app.scope(async || {
            // Seed 100 users x 10 posts.
            db::transaction(async |_tx| {
                for u in 0..100 {
                    let user = create!(User { email: format!("u{u}@x.test"), name: format!("User {u}") }).await?;
                    for p in 0..10 {
                        create!(Post { user: &user, title: format!("P{u}-{p}"), body: "body", votes: p }).await?;
                    }
                }
                Ok::<(), laravel::Error>(())
            })
            .await
            .expect("seed");

            // b3 inserts go to a 101st user so b5 (first 100 users) still loads 100 x 10 posts.
            let sink = create!(User { email: "sink@x.test", name: "Sink" }).await.unwrap();
            if std::env::var("BENCH_MODE").as_deref() == Ok("concurrent") {
                return concurrent().await;
            }
            let b1 = bench!(10_000, |i| {
                let id = (i % 1000) as i64 + 1;
                std::hint::black_box(Post::find(id).await.unwrap().unwrap());
            });
            let b2 = bench!(1_000, |_i| {
                let posts = Post::query().order_by(Post::id).limit(100).get().await.unwrap();
                assert_eq!(posts.len(), 100);
                std::hint::black_box(posts);
            });
            let b3 = bench!(5_000, |i| {
                std::hint::black_box(
                    create!(Post { user_id: sink.id, title: format!("new {i}"), body: None }).await.unwrap(),
                );
            });
            let mut post = Post::find(1).await.unwrap().unwrap();
            let mut n = 0u64;
            let b4 = bench!(5_000, |_i| {
                n += 1;
                update!(post { title: format!("t{n}") }).await.unwrap();
            });
            let b5 = bench!(200, |_i| {
                let users = User::query().with(User::posts).order_by(User::id).limit(100).get().await.unwrap();
                assert_eq!(users.len(), 100);
                assert_eq!(users.iter().map(|u| u.posts.len()).sum::<usize>(), 1000);
                std::hint::black_box(users);
            });
            json!({
                "backend": std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into()),
                "unit": "microseconds per op, median of 5 runs",
                "b1_find_by_pk": b1.0, "b2_list_100": b2.0, "b3_insert": b3.0,
                "b4_update_one_column": b4.0, "b5_eager_100_users_posts": b5.0,
                "samples": { "b1": b1.1, "b2": b2.1, "b3": b3.1, "b4": b4.1, "b5": b5.1 },
            })
        })
        .await
    });
    let text = serde_json::to_string_pretty(&out).unwrap();
    println!("{text}");
    ExitCode::SUCCESS
}

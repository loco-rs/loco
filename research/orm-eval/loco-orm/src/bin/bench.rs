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

use loco_orm_eval_bench::{Comment, HookedPost, Image, Tag, TxPost, Post, User, EXTRA_DROP, EXTRA_POSTGRES_DDL, EXTRA_SEED, EXTRA_SQLITE_DDL, POSTGRES_DDL, POSTGRES_INDEX, SQLITE_DDL, SQLITE_INDEX};
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use serde_json::{json, Value};

const RUNS: usize = 5;
const POOL: u32 = 32;

/// Profiling aid: BENCH_OPS_ONLY=<op> runs just that op, BENCH_OPS_RUNS times (default RUNS); other ops run 0 times.
fn runs_for(name: &str) -> usize {
    match std::env::var("BENCH_OPS_ONLY") {
        Err(_) => RUNS,
        Ok(only) if only == name => std::env::var("BENCH_OPS_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(RUNS),
        Ok(_) => 0,
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

async fn setup(backend: &str) -> Db {
    setup_with(backend, false).await
}

async fn setup_with(backend: &str, extra: bool) -> Db {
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
    let mut options = ConnectOptions::new(url).max_connections(std::env::var("BENCH_POOL_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(POOL));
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
    if extra {
        let raw = db.raw_connection();
        for stmt in EXTRA_DROP {
            raw.execute(stmt).await.expect("ddl");
        }
        let extra_ddl: &[&str] = if backend == "postgres" { &EXTRA_POSTGRES_DDL } else { &EXTRA_SQLITE_DDL };
        for stmt in extra_ddl {
            raw.execute(stmt).await.expect("ddl");
        }
    }
    // 100 users x 10 posts, through the ORM (not timed).
    for u in 0..100 {
        let user = User::new()
            .set(User::email, format!("u{u}@x.test"))
            .set(User::name, format!("User {u}"))
            .create().on(&db)
            .await
            .expect("seed user");
        for p in 0..10 {
            Post::new()
                .set(Post::user_id, user.id)
                .set(Post::title, format!("P{u}-{p}"))
                .set(Post::body, "body".to_owned())
                .set(Post::votes, p)
                .create().on(&db)
                .await
                .expect("seed post");
        }
    }
    if extra {
        let raw = db.raw_connection();
        for stmt in EXTRA_SEED {
            raw.execute(stmt).await.expect("extra seed");
        }
    }
    db
}

/// Median of RUNS runs of `n` iterations of `$body`, in us/op.
macro_rules! med {
    ($name:expr, $n:expr, $i:ident, $body:expr) => {{
        let mut samples = Vec::new();
        for _ in 0..runs_for($name) {
            let start = Instant::now();
            for $i in 0..$n {
                let _ = $i;
                $body;
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / ($n as f64));
        }
        eprintln!("  {} samples {samples:.1?}", $name);
        median(samples)
    }};
}

/// c1-c12: the broader ops (nested includes, has_many through, polymorphic, scope+join, insert_all,
/// update_all, delete_all, count, exists, pluck, find_by on an indexed non-pk column).
async fn extra(backend: &str) -> Value {
    let db = setup_with(backend, true).await;
    let db = &db;
    let sink = User::new().set(User::email, "sink@x.test".to_owned()).set(User::name, "Sink".to_owned()).create().on(db).await.unwrap();
    let c1 = med!("c1", 200, i, {
        let users = User::query().includes(User::posts.includes(Post::comments)).order(User::id).limit(20).all().on(db).await.unwrap();
        assert_eq!(users.len(), 20);
        assert_eq!(users.iter().flat_map(|u| u.posts().iter()).map(|p| p.comments().len()).sum::<usize>(), 600);
        std::hint::black_box(users);
    });
    let c2 = med!("c2", 200, i, {
        let posts = Post::query().includes(Post::tags).order(Post::id).limit(100).all().on(db).await.unwrap();
        assert_eq!(posts.len(), 100);
        assert_eq!(posts.iter().map(|p| p.tags().len()).sum::<usize>(), 200);
        std::hint::black_box(posts);
    });
    let c3 = med!("c3", 200, i, {
        let images = Image::query().includes(Image::imageable).order(Image::id).limit(100).all().on(db).await.unwrap();
        assert_eq!(images.len(), 100);
        std::hint::black_box(images);
    });
    let c4 = med!("c4", 500, i, {
        let users = User::query().joins(User::posts).filter(Post::votes.ge(5)).distinct().order(User::id).limit(50).all().on(db).await.unwrap();
        assert_eq!(users.len(), 50);
        std::hint::black_box(users);
    });
    // c5: insert_all of 1000 rows (the rows are removed again, untimed, between iterations).
    let c5 = {
        let mut samples = Vec::new();
        for _ in 0..runs_for("c5") {
            let mut total = Duration::ZERO;
            for _ in 0..10 {
                let rows: Vec<_> = (0..1000).map(|i| Post::new().set(Post::user_id, sink.id).set(Post::title, format!("bulk{i}")).set(Post::votes, 0)).collect();
                let start = Instant::now();
                let n = Post::insert_all(rows).run().on(db).await.unwrap();
                total += start.elapsed();
                assert_eq!(n, 1000);
                Post::filter(Post::user_id.eq(sink.id)).delete_all().on(db).await.unwrap();
            }
            samples.push(total.as_secs_f64() * 1e6 / 10.0);
        }
        eprintln!("  c5 samples {samples:.1?}");
        median(samples)
    };
    let c6 = med!("c6", 2_000, i, {
        let n = Post::filter(Post::user_id.eq(Id::<User>::new(5))).change().set(Post::votes, 7).update_all().on(db).await.unwrap();
        assert_eq!(n, 10);
    });
    // c7: delete_all of 100 rows (the 100 rows are inserted untimed before each delete).
    let c7 = {
        let mut samples = Vec::new();
        for _ in 0..runs_for("c7") {
            let mut total = Duration::ZERO;
            for _ in 0..100 {
                let rows: Vec<_> = (0..100).map(|i| Post::new().set(Post::user_id, sink.id).set(Post::title, format!("del{i}")).set(Post::votes, 0)).collect();
                Post::insert_all(rows).run().on(db).await.unwrap();
                let start = Instant::now();
                let n = Post::filter(Post::user_id.eq(sink.id)).delete_all().on(db).await.unwrap();
                total += start.elapsed();
                assert_eq!(n, 100);
            }
            samples.push(total.as_secs_f64() * 1e6 / 100.0);
        }
        eprintln!("  c7 samples {samples:.1?}");
        median(samples)
    };
    let c8 = med!("c8", 2_000, i, {
        let n = Post::filter(Post::votes.ge(5)).count().on(db).await.unwrap();
        std::hint::black_box(n);
    });
    let c9 = med!("c9", 5_000, i, {
        let e = Post::filter(Post::user_id.eq(Id::<User>::new(5))).exists().on(db).await.unwrap();
        assert!(e);
    });
    let c10 = med!("c10", 1_000, i, {
        let titles = Post::query().order(Post::id).limit(100).select(Post::title).all().on(db).await.unwrap();
        assert_eq!(titles.len(), 100);
        std::hint::black_box(titles);
    });
    let c11 = med!("c11", 5_000, i, {
        let email = format!("u{}@x.test", i % 100);
        let u = User::find_by(User::email.eq(email)).on(db).await.unwrap();
        assert!(u.is_some());
    });
    // c12: eager_load (one joined statement) of a has_many under a limit: 20 posts with their comments.
    let c12 = med!("c12", 500, i, {
        let posts = Post::query().eager_load(Post::comments).order(Post::id).limit(20).all().on(db).await.unwrap();
        assert_eq!(posts.len(), 20);
        assert_eq!(posts.iter().map(|p| p.comments().len()).sum::<usize>(), 60);
        std::hint::black_box(posts);
    });
    let _ = (Tag::query(), Comment::query());
    json!({
        "orm": "loco-orm (typed API)",
        "backend": backend,
        "unit": "us/op (median of 5 runs); c5 and c7 are per batch (1000 rows / 100 rows)",
        "c1_nested_includes_3level": c1,
        "c2_has_many_through_includes": c2,
        "c3_polymorphic_includes": c3,
        "c4_scope_join": c4,
        "c5_insert_all_1k": c5,
        "c6_update_all": c6,
        "c7_delete_all_100": c7,
        "c8_count": c8,
        "c9_exists": c9,
        "c10_pluck_100": c10,
        "c11_find_by_indexed": c11,
        "c12_eager_load_has_many_limit": c12,
    })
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
                std::hint::black_box(Post::query().order(Post::id).limit(100).all().on(db).await.unwrap());
            } else {
                std::hint::black_box(User::query().includes(User::posts).order(User::id).limit(100).all().on(db).await.unwrap());
            }
        }
        return json!({"only": only, "iters": n});
    }
    let sink = User::new().set(User::email, "sink@x.test".to_owned()).set(User::name, "Sink".to_owned()).create().on(db).await.unwrap();

    let b1 = {
        let mut samples = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for i in 0..10_000 {
                let id = (i % 1000) as i64 + 1;
                let p = Post::find(Id::<Post>::new(id)).on(db).await.unwrap();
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
                let posts = Post::query().order(Post::id).limit(100).all().on(db).await.unwrap();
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
                    .set(Post::user_id, sink.id)
                    .set(Post::title, format!("new{i}"))
                    .create().on(db)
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
    let mut post = Post::find(Id::<Post>::new(1)).on(db).await.unwrap();
    let b4 = {
        let mut samples = Vec::new();
        let mut votes = 0i64;
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..5_000 {
                votes += 1;
                post = post.clone().change().set(Post::votes, votes).update().on(db).await.unwrap();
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
                let users = User::query().includes(User::posts).order(User::id).limit(100).all().on(db).await.unwrap();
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
                    let p = $ty::new().set($ty::user_id, sink.id).set($ty::title, format!("new{i}")).create().on(db).await.unwrap();
                    std::hint::black_box(p);
                }
                b3s.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
            }
            {
                let raw = db.raw_connection();
                raw.execute(&format!("DELETE FROM posts WHERE user_id = {}", sink.id.get())).await.unwrap();
            }
            let mut hp = $ty::find(Id::<$ty>::new(1)).on(db).await.unwrap();
            let mut b4s = Vec::new();
            let mut votes = 1_000_000i64;
            for _ in 0..RUNS {
                let start = Instant::now();
                for _ in 0..5_000 {
                    votes += 1;
                    hp = hp.clone().change().set($ty::votes, votes).update().on(db).await.unwrap();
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
        "orm": "loco-orm (this repo, typed API: find / query().order().limit().all() / new().create() / change().update() / with(User::posts))",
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

/// BENCH_MODE=conc_find_by: c11 (`find_by` on an indexed column) from BENCH_THREADS (default 4) runtime workers, each task looping.
async fn conc_find_by(backend: &str) -> Value {
    let db = setup(backend).await;
    let threads: usize = std::env::var("BENCH_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let secs: u64 = std::env::var("BENCH_CONC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let mut ops_s = 0.0;
    for round in 0..2 {
        let stop = Arc::new(AtomicBool::new(false));
        let total = Arc::new(AtomicU64::new(0));
        let start = Instant::now();
        let mut set = tokio::task::JoinSet::new();
        for t in 0..threads {
            let (db, stop, total) = (db.clone(), stop.clone(), total.clone());
            set.spawn(async move {
                let (mut k, mut n) = (t * 37, 0u64);
                while !stop.load(Ordering::Relaxed) {
                    let u = User::find_by(User::email.eq(format!("u{}@x.test", k % 100))).on(&db).await.unwrap();
                    assert!(u.is_some());
                    k += 1;
                    n += 1;
                }
                total.fetch_add(n, Ordering::Relaxed);
            });
        }
        // The loops never yield while the direct read path is synchronous, so a runtime timer could starve:
        // stop them from an OS thread.
        let flag = stop.clone();
        let wait = Duration::from_secs(if round == 0 { 1 } else { secs });
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            flag.store(true, Ordering::Relaxed);
        });
        while set.join_next().await.is_some() {}
        if round == 1 {
            ops_s = total.load(Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64();
        }
    }
    json!({"orm": "loco-orm", "threads": threads, "c11_find_by_ops_per_s": ops_s})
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
                let p = Post::find(Id::<Post>::new(id)).on(&db).await.unwrap();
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
        "conc_find_by" => conc_find_by(&backend).await,
        "extra" => extra(&backend).await,
        _ => serial(&backend).await,
    };
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

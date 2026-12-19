//! Overhead of implicit database resolution (D3822): explicit `&db` against `Current::get()`.
//!
//!   BENCH_BACKEND sqlite|postgres   BENCH_PG_URL  BENCH_SQLITE   BENCH_PART micro|e2e|conc|glue|all
//!   BENCH_CONC (default 1,64,1024,10000)  BENCH_CONC_SECS (default 4)  BENCH_RUNS (default 5)
//! Settings are bench.rs's (same pool, WAL + synchronous NORMAL for SQLite). JSON on stdout.
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use loco_orm_eval_bench::{Post, User, POSTGRES_DDL, POSTGRES_INDEX, SQLITE_DDL, SQLITE_INDEX};
use serde_json::{json, Value};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static A: Counting = Counting;

static SINKS: AtomicU64 = AtomicU64::new(0);

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.into())
}

async fn setup(backend: &str) -> Db {
    let (url, ddl, index): (String, &[&str], &str) = if backend == "postgres" {
        (std::env::var("BENCH_PG_URL").expect("BENCH_PG_URL"), &POSTGRES_DDL, POSTGRES_INDEX)
    } else {
        let path = env("BENCH_SQLITE", "data/scope.sqlite");
        if let Some(dir) = std::path::Path::new(&path).parent() {
            std::fs::create_dir_all(dir).ok();
        }
        for s in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{s}"));
        }
        (format!("sqlite://{path}?mode=rwc"), &SQLITE_DDL, SQLITE_INDEX)
    };
    let mut o = ConnectOptions::new(url).max_connections(32);
    if backend != "postgres" {
        o = o.journal_mode(JournalMode::Wal).synchronous(Synchronous::Normal);
    }
    let db = Db::connect_with(o).await.expect("connect");
    {
        let raw = db.raw_connection();
        for s in ddl {
            raw.execute(s).await.expect("ddl");
        }
        raw.execute(index).await.expect("index");
    }
    for u in 0..100 {
        let user = User::new().set(User::email, format!("u{u}@x.test")).set(User::name, format!("User {u}")).create(&db).await.unwrap();
        for p in 0..10 {
            Post::new().set(Post::user_id, user.id).set(Post::title, format!("P{u}-{p}")).set(Post::body, Some("body".to_owned())).set(Post::votes, p).create(&db).await.unwrap();
        }
    }
    db
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

/// `batches` batches of `per` calls of `f`: median and p99 of ns/op per batch, allocations per op.
macro_rules! micro {
    ($per:expr, $batches:expr, $body:expr) => {{
        let (per, batches) = ($per, $batches);
        let mut s = Vec::with_capacity(batches);
        for _ in 0..per { $body; }
        let a0 = ALLOCS.load(Ordering::Relaxed);
        for _ in 0..batches {
            let t = Instant::now();
            for _ in 0..per { $body; }
            s.push(t.elapsed().as_nanos() as f64 / per as f64);
        }
        let allocs = (ALLOCS.load(Ordering::Relaxed) - a0) as f64 / (per * batches) as f64;
        json!({"median_ns": pct(&mut s, 0.5), "p99_ns": pct(&mut s, 0.99), "allocs_per_op": allocs})
    }};
}

async fn part_micro(db: &Db) -> Value {
    let (per, batches) = (1000usize, 2000usize);
    let explicit = micro!(per, batches, { black_box(black_box(db)); });
    let scoped = db.scope(async { micro!(per, batches, { black_box(Current::get().unwrap()); }) }).await;
    let tx = db
        .scope(async {
            loco_orm::transaction(async |_cur: &Current| -> Result<Value> {
                Ok(micro!(per, batches, { black_box(Current::get().unwrap()); }))
            })
            .await
            .unwrap()
        })
        .await;
    let default = micro!(per, batches, { black_box(Current::get().unwrap()); });
    let nested = db
        .scope(db.scope(db.scope(async { micro!(per, batches, { black_box(Current::get().unwrap()); }) })))
        .await;
    json!({"explicit &db": explicit, "db.scope lookup": scoped, "inside transaction (Tx slot)": tx, "process default": default, "nested scope x3": nested})
}

macro_rules! ops {
    ($db:expr, $ex:expr, $runs:expr) => {{
        let db = $db;
        let sink = User::new().set(User::email, format!("sink{}@x.test", SINKS.fetch_add(1, Ordering::Relaxed))).set(User::name, "Sink".to_owned()).create(db).await.unwrap();
        let mut b = [vec![], vec![], vec![], vec![], vec![]];
        let n = [10_000usize, 1_000, 5_000, 5_000, 200];
        let mut post = Post::find(Id::<Post>::new(1), db).await.unwrap();
        let mut votes = 0i64;
        for _ in 0..$runs {
            let t = Instant::now();
            for i in 0..n[0] {
                black_box(Post::find(Id::<Post>::new((i % 1000) as i64 + 1), $ex).await.unwrap());
            }
            b[0].push(t.elapsed().as_nanos() as f64 / n[0] as f64);
            let t = Instant::now();
            for _ in 0..n[1] {
                black_box(Post::query().order(Post::id).limit(100).all($ex).await.unwrap());
            }
            b[1].push(t.elapsed().as_nanos() as f64 / n[1] as f64);
            let t = Instant::now();
            for i in 0..n[2] {
                black_box(Post::new().set(Post::user_id, sink.id).set(Post::title, format!("new{i}")).create($ex).await.unwrap());
            }
            b[2].push(t.elapsed().as_nanos() as f64 / n[2] as f64);
            db.raw_connection().execute(&format!("DELETE FROM posts WHERE user_id = {}", sink.id.get())).await.unwrap();
            let t = Instant::now();
            for _ in 0..n[3] {
                votes += 1;
                post = post.clone().change().set(Post::votes, votes).update($ex).await.unwrap();
            }
            b[3].push(t.elapsed().as_nanos() as f64 / n[3] as f64);
            let t = Instant::now();
            for _ in 0..n[4] {
                black_box(User::query().includes(User::posts).order(User::id).limit(100).all($ex).await.unwrap());
            }
            b[4].push(t.elapsed().as_nanos() as f64 / n[4] as f64);
        }
        b
    }};
}

async fn part_e2e(db: &Db) -> Value {
    let runs: usize = env("BENCH_RUNS", "5").parse().unwrap();
    // interleave modes run by run so machine noise is shared
    let mut ex: [Vec<Vec<f64>>; 5] = Default::default();
    let mut sc: [Vec<Vec<f64>>; 5] = Default::default();
    for _ in 0..runs {
        let a = ops!(db, db, 1);
        let b = db.scope(async { ops!(db, &Current::get().unwrap(), 1) }).await;
        for i in 0..5 {
            ex[i].push(a[i].clone());
            sc[i].push(b[i].clone());
        }
    }
    let med = |v: &Vec<Vec<f64>>| {
        let mut f: Vec<f64> = v.iter().flatten().copied().collect();
        pct(&mut f, 0.5)
    };
    let mut out = serde_json::Map::new();
    for i in 0..5 {
        let (e, s) = (med(&ex[i]), med(&sc[i]));
        out.insert(format!("b{}", i + 1), json!({"explicit_ns": e, "scoped_ns": s, "delta_ns": s - e, "delta_pct": (s - e) / e * 100.0}));
    }
    Value::Object(out)
}

async fn conc_cell(db: &Db, tasks: usize, scoped: bool, secs: u64) -> Value {
    let stop = Instant::now() + Duration::from_secs(secs);
    let mut hs = Vec::with_capacity(tasks);
    for k in 0..tasks {
        let db = db.clone();
        hs.push(tokio::spawn(async move {
            let mut lat: Vec<u32> = Vec::new();
            let mut errs = 0u64;
            let id = Id::<Post>::new((k % 1000) as i64 + 1);
            let mut n = 0i64;
            let body = async {
                while Instant::now() < stop {
                    n += 1;
                    let t = Instant::now();
                    let r: Result<()> = if scoped {
                        loco_orm::transaction(async |cur: &Current| -> Result<()> {
                            let p = Post::find(id, cur).await?;
                            p.change().set(Post::votes, n).update(cur).await?;
                            Ok(())
                        })
                        .await
                    } else {
                        db.transaction(async |tx| -> Result<()> {
                            let p = Post::find(id, tx).await?;
                            p.change().set(Post::votes, n).update(tx).await?;
                            Ok(())
                        })
                        .await
                    };
                    match r {
                        Ok(()) => lat.push(t.elapsed().as_micros() as u32),
                        Err(_) => errs += 1,
                    }
                }
            };
            if scoped { db.scope(body).await } else { body.await }
            (lat, errs)
        }));
    }
    let mut all: Vec<f64> = Vec::new();
    let mut errs = 0;
    for h in hs {
        let (l, e) = h.await.unwrap();
        all.extend(l.iter().map(|x| *x as f64));
        errs += e;
    }
    let ops = all.len();
    json!({"tasks": tasks, "mode": if scoped {"scoped"} else {"explicit"}, "ops_per_s": ops as f64 / secs as f64,
           "p50_us": if ops > 0 { pct(&mut all, 0.5) } else { 0.0 }, "p99_us": if ops > 0 { pct(&mut all, 0.99) } else { 0.0 }, "errors": errs})
}

async fn part_conc(db: &Db) -> Value {
    let secs: u64 = env("BENCH_CONC_SECS", "4").parse().unwrap();
    let counts: Vec<usize> = env("BENCH_CONC", "1,64,1024,10000").split(',').map(|s| s.parse().unwrap()).collect();
    let mut out = vec![];
    for n in counts {
        for scoped in [false, true, false, true] {
            let r = conc_cell(db, n, scoped, secs).await;
            eprintln!("  conc {r}");
            out.push(r);
        }
    }
    Value::Array(out)
}

async fn handler_trivial(x: u64) -> u64 {
    black_box(x) + 1
}
async fn handler_find(i: usize) -> Post {
    Post::find(Id::<Post>::new((i % 1000) as i64 + 1), &Current::get().unwrap()).await.unwrap()
}
async fn handler_find_explicit(db: &Db, i: usize) -> Post {
    Post::find(Id::<Post>::new((i % 1000) as i64 + 1), db).await.unwrap()
}

async fn part_glue(db: &Db) -> Value {
    let n = 1_000_000usize;
    let t = Instant::now();
    for i in 0..n {
        black_box(handler_trivial(i as u64).await);
    }
    let bare = t.elapsed().as_nanos() as f64 / n as f64;
    let t = Instant::now();
    for i in 0..n {
        black_box(db.scope(handler_trivial(i as u64)).await);
    }
    let wrapped = t.elapsed().as_nanos() as f64 / n as f64;
    let t = Instant::now();
    for i in 0..n {
        black_box(db.scope_with(|| handler_trivial(i as u64)).await);
    }
    let wrapped_with = t.elapsed().as_nanos() as f64 / n as f64;
    // a handler that does one find: bare = explicit &db, wrapped = db.scope + Current::get()
    let (m, runs) = (20_000usize, 5);
    let (mut be, mut we, mut ww) = (vec![], vec![], vec![]);
    for _ in 0..runs {
        let t = Instant::now();
        for i in 0..m {
            black_box(handler_find_explicit(db, i).await);
        }
        be.push(t.elapsed().as_nanos() as f64 / m as f64);
        let t = Instant::now();
        for i in 0..m {
            black_box(db.scope(handler_find(i)).await);
        }
        we.push(t.elapsed().as_nanos() as f64 / m as f64);
        let t = Instant::now();
        for i in 0..m {
            black_box(db.scope_with(|| handler_find(i)).await);
        }
        ww.push(t.elapsed().as_nanos() as f64 / m as f64);
    }
    let (be, we, ww) = (pct(&mut be, 0.5), pct(&mut we, 0.5), pct(&mut ww, 0.5));
    json!({
        "trivial handler": {"bare_ns": bare, "scope_wrapped_ns": wrapped, "delta_ns": wrapped - bare, "scope_with_delta_ns": wrapped_with - bare},
        "handler with one find": {"explicit_ns": be, "scoped_ns": we, "delta_ns": we - be, "delta_pct": (we - be) / be * 100.0, "scope_with_ns": ww, "scope_with_delta_ns": ww - be},
    })
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    let backend = env("BENCH_BACKEND", "sqlite");
    let part = env("BENCH_PART", "all");
    let db = setup(&backend).await;
    let mut out = serde_json::Map::new();
    out.insert("backend".into(), json!(backend));
    let want = |p: &str| part == "all" || part == p;
    if want("micro") {
        let db = db.clone();
        out.insert("micro".into(), tokio::spawn(async move { part_micro(&db).await }).await.unwrap());
    }
    if want("e2e") {
        out.insert("e2e".into(), part_e2e(&db).await);
    }
    if want("glue") {
        out.insert("glue".into(), part_glue(&db).await);
    }
    if want("conc") {
        out.insert("conc".into(), part_conc(&db).await);
    }
    println!("{}", serde_json::to_string_pretty(&Value::Object(out)).unwrap());
}

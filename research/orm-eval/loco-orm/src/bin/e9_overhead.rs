//! e9 overhead harness (BENCH, scratch). One binary, three ways of naming the database.
//!   E9_BACKEND=sqlite|postgres  E9_CELL=find|list|insert  E9_MODE=explicit|scoped|default
//!   E9_ITERS=n  E9_ROUNDS=r (wall/alloc report: prints "allocs/op bytes/op us/op(median of rounds)")
//!   E9_URL / E9_SQLITE  = database location (fresh, empty)
//! The three `api::*` modules are the ONLY place that names the e9 syntax: when the SHA lands, edit the
//! four `// E9:` lines (and nothing else).
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use loco_orm_eval_bench::{Post, User, POSTGRES_DDL, POSTGRES_INDEX, SQLITE_DDL, SQLITE_INDEX};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { ALLOCS.fetch_add(1, Relaxed); BYTES.fetch_add(l.size() as u64, Relaxed); System.alloc(l) }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { System.dealloc(p, l) }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { ALLOCS.fetch_add(1, Relaxed); BYTES.fetch_add(n as u64, Relaxed); System.realloc(p, l, n) }
}
#[global_allocator]
static A: Counting = Counting;

// ---- the only e9-sensitive code -------------------------------------------------------------
async fn find_explicit(db: &Db, id: i64) -> Post { Post::find(Id::<Post>::new(id)).on(db).await.unwrap() } // E9
async fn list_explicit(db: &Db) -> Vec<Post> { Post::query().order(Post::id).limit(100).all().on(db).await.unwrap() } // E9
async fn insert_explicit(db: &Db, uid: Id<User>, i: usize) -> Post { Post::new().set(Post::user_id, uid).set(Post::title, format!("T{i}")).set(Post::body, Some("b".to_owned())).set(Post::votes, 1).create().on(db).await.unwrap() } // E9: .on(db)
// no-db-argument forms: resolved from the enclosing scope, else the process default
async fn find_ambient(id: i64) -> Post { Post::find(Id::<Post>::new(id)).await.unwrap() } // E9
async fn list_ambient() -> Vec<Post> { Post::query().order(Post::id).limit(100).all().await.unwrap() } // E9
async fn insert_ambient(uid: Id<User>, i: usize) -> Post { Post::new().set(Post::user_id, uid).set(Post::title, format!("T{i}")).set(Post::body, Some("b".to_owned())).set(Post::votes, 1).create().await.unwrap() } // E9
// ---------------------------------------------------------------------------------------------

async fn op(db: &Db, cell: &str, mode: &str, uid: Id<User>, i: usize) {
    let id = (i % 100) as i64 + 1;
    match (cell, mode) {
        ("find", "explicit") => { black_box(find_explicit(db, id).await); }
        ("find", "default") => { black_box(find_ambient(id).await); }
        ("find", "scoped") => { black_box(db.scope(find_ambient(id)).await); }
        ("list", "explicit") => { black_box(list_explicit(db).await); }
        ("list", "default") => { black_box(list_ambient().await); }
        ("list", "scoped") => { black_box(db.scope(list_ambient()).await); }
        ("insert", "explicit") => { black_box(insert_explicit(db, uid, i).await); }
        ("insert", "default") => { black_box(insert_ambient(uid, i).await); }
        ("insert", "scoped") => { black_box(db.scope(insert_ambient(uid, i)).await); }
        _ => panic!("cell/mode"),
    }
}

fn env(k: &str, d: &str) -> String { std::env::var(k).unwrap_or_else(|_| d.into()) }

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let backend = env("E9_BACKEND", "sqlite");
    let (url, ddl, index): (String, &[&str], &str) = if backend == "postgres" {
        (std::env::var("E9_URL").expect("E9_URL"), &POSTGRES_DDL, POSTGRES_INDEX)
    } else {
        let path = env("E9_SQLITE", "/tmp/e9.sqlite");
        for s in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{path}{s}")); }
        (format!("sqlite://{path}?mode=rwc"), &SQLITE_DDL, SQLITE_INDEX)
    };
    let mut o = ConnectOptions::new(url).max_connections(8);
    if backend != "postgres" { o = o.journal_mode(JournalMode::Wal).synchronous(Synchronous::Normal); }
    let db = Db::connect_with(o).await.expect("connect"); // first pool opened = process default
    {
        let raw = db.raw_connection();
        for s in ddl { raw.execute(s).await.unwrap(); }
        raw.execute(index).await.unwrap();
    }
    let user = User::new().set(User::email, "a@x.test".to_owned()).set(User::name, "A".to_owned()).create().on(&db).await.unwrap();
    for p in 0..100 { Post::new().set(Post::user_id, user.id).set(Post::title, format!("P{p}")).set(Post::body, Some("b".to_owned())).set(Post::votes, p).create().on(&db).await.unwrap(); }
    let cell = env("E9_CELL", "find");
    let iters: usize = env("E9_ITERS", "100").parse().unwrap();
    let rounds: usize = env("E9_ROUNDS", "0").parse().unwrap();
    let modes: Vec<String> = env("E9_MODE", "explicit").split(',').map(str::to_owned).collect();
    for m in &modes { for i in 0..20 { op(&db, &cell, m, user.id, i).await; } } // warm
    if rounds == 0 {
        for i in 0..iters { op(&db, &cell, &modes[0], user.id, i + 1000).await; }
        return;
    }
    // report: modes interleaved per round; per mode median wall, allocs/op, bytes/op of the last round
    let mut wall: Vec<Vec<f64>> = vec![vec![]; modes.len()];
    let mut al = vec![(0u64, 0u64); modes.len()];
    for r in 0..rounds {
        for (k, m) in modes.iter().enumerate() {
            let (a0, b0) = (ALLOCS.load(Relaxed), BYTES.load(Relaxed));
            let t = std::time::Instant::now();
            for i in 0..iters { op(&db, &cell, m, user.id, r * iters + i + 100_000).await; }
            wall[k].push(t.elapsed().as_secs_f64() * 1e6 / iters as f64);
            al[k] = ((ALLOCS.load(Relaxed) - a0) / iters as u64, (BYTES.load(Relaxed) - b0) / iters as u64);
        }
    }
    for (k, m) in modes.iter().enumerate() {
        wall[k].sort_by(f64::total_cmp);
        println!("{backend} {cell} {m}: allocs/op {} bytes/op {} us/op {:.2}", al[k].0, al[k].1, wall[k][wall[k].len() / 2]);
    }
}

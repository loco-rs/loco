//! callgrind driver: BENCH_CG=explicit|scoped|scoped_with  BENCH_ITERS=n  (sqlite, current-thread runtime)
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use loco_orm_eval_bench::{Post, User, SQLITE_DDL, SQLITE_INDEX};
use std::hint::black_box;

async fn handler_find(i: usize) -> Post {
    Post::find(Id::<Post>::new((i % 10) as i64 + 1), &Current::get().unwrap()).await.unwrap()
}
async fn handler_find_explicit(db: &Db, i: usize) -> Post {
    Post::find(Id::<Post>::new((i % 10) as i64 + 1), db).await.unwrap()
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let path = std::env::var("BENCH_SQLITE").unwrap_or("/tmp/scope_cg.sqlite".into());
    for s in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{s}"));
    }
    let o = ConnectOptions::new(format!("sqlite://{path}?mode=rwc")).max_connections(32).journal_mode(JournalMode::Wal).synchronous(Synchronous::Normal);
    let db = Db::connect_with(o).await.unwrap();
    {
        let raw = db.raw_connection();
        for s in SQLITE_DDL.iter() {
            raw.execute(s).await.unwrap();
        }
        raw.execute(SQLITE_INDEX).await.unwrap();
    }
    let user = User::new().set(User::email, "a@x.test".to_owned()).set(User::name, "A".to_owned()).create(&db).await.unwrap();
    for p in 0..10 {
        Post::new().set(Post::user_id, user.id).set(Post::title, format!("P{p}")).set(Post::body, Some("b".to_owned())).set(Post::votes, p).create(&db).await.unwrap();
    }
    let n: usize = std::env::var("BENCH_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mode = std::env::var("BENCH_CG").unwrap_or("explicit".into());
    // warm
    for i in 0..3 { black_box(handler_find_explicit(&db, i).await); black_box(db.scope(handler_find(i)).await); black_box(db.scope_with(|| handler_find(i)).await); }
    if mode == "scoped_with" {
        for i in 0..n { black_box(db.scope_with(|| handler_find(i)).await); }
    } else if mode == "scoped" {
        for i in 0..n { black_box(db.scope(handler_find(i)).await); }
    } else {
        for i in 0..n { black_box(handler_find_explicit(&db, i).await); }
    }
}

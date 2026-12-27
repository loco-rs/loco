//! callgrind driver: BENCH_CG=explicit|scoped|scoped_with  BENCH_ITERS=n  (sqlite, current-thread runtime)
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use loco_orm_eval_bench::{Post, User, POSTGRES_DDL, POSTGRES_INDEX, SQLITE_DDL, SQLITE_INDEX};
use std::hint::black_box;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let path = std::env::var("BENCH_SQLITE").unwrap_or("/tmp/ext_cg.sqlite".into());
    for s in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{s}"));
    }
    let pg = std::env::var("BENCH_PG_URL").ok();
    let o = match &pg {
        Some(url) => ConnectOptions::new(url.clone()).max_connections(4),
        None => ConnectOptions::new(format!("sqlite://{path}?mode=rwc")).max_connections(4).journal_mode(JournalMode::Wal).synchronous(Synchronous::Normal),
    };
    let db = Db::connect_with(o).await.unwrap();
    {
        let raw = db.raw_connection();
        let (ddl, index): (&[&str], &str) = if pg.is_some() { (&POSTGRES_DDL, POSTGRES_INDEX) } else { (&SQLITE_DDL, SQLITE_INDEX) };
        for s in ddl {
            raw.execute(s).await.unwrap();
        }
        raw.execute(index).await.unwrap();
    }
    let user = User::new().set(User::email, "a@x.test".to_owned()).set(User::name, "A".to_owned()).create().on(&db).await.unwrap();
    let mk = |p: i64| Post::new().set(Post::user_id, user.id).set(Post::title, format!("P{p}")).set(Post::body, Some("b".to_owned())).set(Post::votes, p);
    let mut post = mk(0).create().on(&db).await.unwrap();
    let n: i64 = std::env::var("BENCH_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mode = std::env::var("BENCH_CG").unwrap_or("find".into());
    for i in 0..3 { black_box(Post::find(post.id).on(&db).await.unwrap()); black_box(mk(i).create().on(&db).await.unwrap()); post = post.clone().change().set(Post::votes, i).update().on(&db).await.unwrap(); }
    match mode.as_str() {
        "find" => for _ in 0..n { black_box(Post::find(post.id).on(&db).await.unwrap()); },
        "create" => for i in 0..n { black_box(mk(i).create().on(&db).await.unwrap()); },
        _ => for i in 0..n { post = post.clone().change().set(Post::votes, i + 10).update().on(&db).await.unwrap(); },
    }
}

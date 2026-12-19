//! callgrind driver: BENCH_CG=find|create|update|all|where|tx  BENCH_ITERS=n  BENCH_BACKEND=sqlite|postgres
//! (current-thread runtime; Ir/op = (Ir(n2)-Ir(n1))/(n2-n1))
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, JournalMode, Synchronous};
use loco_orm_eval_bench::{Post, User, POSTGRES_DDL, POSTGRES_INDEX, SQLITE_DDL, SQLITE_INDEX};
use std::hint::black_box;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let backend = std::env::var("BENCH_BACKEND").unwrap_or("sqlite".into());
    let (o, ddl, index): (ConnectOptions, &[&str], &str) = if backend == "postgres" {
        (ConnectOptions::new(std::env::var("BENCH_PG_URL").unwrap()).max_connections(4), &POSTGRES_DDL, POSTGRES_INDEX)
    } else {
        let path = std::env::var("BENCH_SQLITE").unwrap_or("/tmp/cg_ops.sqlite".into());
        for s in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{s}"));
        }
        (ConnectOptions::new(format!("sqlite://{path}?mode=rwc")).max_connections(4).journal_mode(JournalMode::Wal).synchronous(Synchronous::Normal), &SQLITE_DDL, SQLITE_INDEX)
    };
    let db = Db::connect_with(o).await.unwrap();
    {
        let raw = db.raw_connection();
        for s in ddl {
            raw.execute(s).await.unwrap();
        }
        raw.execute(index).await.unwrap();
    }
    let user = User::new().set(User::email, "a@x.test".to_owned()).set(User::name, "A".to_owned()).create().on(&db).await.unwrap();
    for p in 0..100 {
        Post::new().set(Post::user_id, user.id).set(Post::title, format!("P{p}")).set(Post::body, Some("b".to_owned())).set(Post::votes, p % 10).create().on(&db).await.unwrap();
    }
    let n: usize = std::env::var("BENCH_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mode = std::env::var("BENCH_CG").unwrap_or("find".into());
    let uid = user.id;
    let db = &db;
    let mut post = Post::find(Id::<Post>::new(1)).on(db).await.unwrap();
    // warm every path once so lazy init is outside the differential
    black_box(Post::find(Id::<Post>::new(2)).on(db).await.unwrap());
    for i in 0..n {
        match mode.as_str() {
            "find" => { black_box(Post::find(Id::<Post>::new((i % 100) as i64 + 1)).on(db).await.unwrap()); }
            "create" => { black_box(Post::new().set(Post::user_id, uid).set(Post::title, format!("new{i}")).create().on(db).await.unwrap()); }
            "update" => { post = post.clone().change().set(Post::votes, i as i64 + 1).update().on(db).await.unwrap(); }
            "all" => { black_box(Post::query().order(Post::id).limit(20).all().on(db).await.unwrap()); }
            "where" => { black_box(Post::filter(Post::votes.ge(8)).order(Post::id).limit(10).all().on(db).await.unwrap()); }
            "tx" => {
                let r: Result<()> = db.transaction(async |tx| -> Result<()> {
                    let p = Post::find(Id::<Post>::new((i % 100) as i64 + 1)).on(tx).await?;
                    p.change().set(Post::votes, i as i64).update().on(tx).await?;
                    Ok(())
                }).await;
                r.unwrap();
            }
            _ => panic!("unknown BENCH_CG"),
        }
    }
}

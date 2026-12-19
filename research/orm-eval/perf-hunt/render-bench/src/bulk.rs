//! `insert_many` of 1000 posts into SQLite, `BULK_BATCHES` times (callgrind: `BULK_BATCHES=0` is the setup).
use loco_orm::prelude::*;
use loco_orm_eval_bench::{Post, User, SQLITE_DDL};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let batches: usize = std::env::var("BULK_BATCHES").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    let db = Db::connect("sqlite::memory:").await.expect("connect");
    {
        let raw = db.raw_connection();
        for stmt in SQLITE_DDL {
            raw.execute(stmt).await.expect("ddl");
        }
    }
    let user = User::new().email("a@b.c").name("a").insert(&db).await.expect("user");
    for batch in 0..batches {
        let rows = (0..1000).map(|row| {
            Post::new().user_id(Id::<User>::new(user as i64)).title(format!("bulk {batch}-{row}"))
        });
        let n = Post::insert_many(rows).run(&db).await.expect("insert_many");
        assert_eq!(n, 1000);
    }
}

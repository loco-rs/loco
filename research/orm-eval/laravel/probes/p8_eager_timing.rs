//! Diagnostic for b5: time one eager load and each statement's elapsed on data/bench.sqlite.
use laravel::db;
use laravel_bench::configure_quiet;
use laravel_bench::models::{Post, User};
use std::time::Instant;

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/bench.sqlite");
    let app = configure_quiet(path, "&journal_mode=wal&synchronous=normal").create();
    app.scope(async || {
        db::listen(|q| eprintln!("{:?}\t{}", q.elapsed, q.sql));
        println!("posts={}", Post::query().count().await.unwrap());
        for _ in 0..3 {
            let t = Instant::now();
            let users = User::query().with(User::posts).order_by(User::id).limit(100).get().await.unwrap();
            let n: usize = users.iter().map(|u| u.posts.len()).sum();
            println!("eager: {} users {} posts in {:?}", users.len(), n, t.elapsed());
            let t = Instant::now();
            let posts = Post::query().order_by(Post::id).get().await.unwrap();
            println!("plain: {} posts in {:?}", posts.len(), t.elapsed());
        }
    })
    .await;
}

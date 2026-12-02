use laravel_bench::models::{Post, User};
#[allow(unused_imports)]
use laravel::model::{create, update};

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let app = laravel_bench::configure(path, "").create();
    app.scope(async || {
        let _ = User::find(1).await;
        // p1: votes (i64) against a string
        let r = Post::query().filter(Post::votes.gt("10")).get().await;
        println!("{:?}", r.map(|v| v.len()));
    })
    .await;
}

use laravel_bench::models::{Post, User};
#[allow(unused_imports)]
use laravel::model::{create, update};

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let app = laravel_bench::configure(path, "").create();
    app.scope(async || {
        let _ = User::find(1).await;
        // p2: a column posts does not have
        let r = Post::query().filter(Post::subject.eq("x")).get().await;
        println!("{:?}", r.map(|v| v.len()));
    })
    .await;
}

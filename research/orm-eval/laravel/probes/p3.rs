use laravel_bench::models::{Post, User};
#[allow(unused_imports)]
use laravel::model::{create, update};

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let app = laravel_bench::configure(path, "").create();
    app.scope(async || {
        let _ = User::find(1).await;
        // p3: a users column in a posts query, without a join
        let r = Post::query().filter(User::email.eq("alice@x.test")).get().await;
        println!("{:?}", r.map(|v| v.len()));
    })
    .await;
}

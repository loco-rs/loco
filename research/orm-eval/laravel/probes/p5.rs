use laravel_bench::models::{Post, User};
#[allow(unused_imports)]
use laravel::model::{create, update};

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let app = laravel_bench::configure(path, "").create();
    app.scope(async || {
        let _ = User::find(1).await;
        // p5: read the relation without `.with(Post::user)`
        let post = Post::find(1).await.unwrap().unwrap();
        println!("loaded? {}", post.user.is_loaded());
        println!("{}", post.user.email);
    })
    .await;
}

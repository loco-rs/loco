use laravel_bench::models::{Post, User};
#[allow(unused_imports)]
use laravel::model::{create, update};

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let app = laravel_bench::configure(path, "").create();
    app.scope(async || {
        let _ = User::find(1).await;
        // p4: create a post without the required title
        let r = create!(Post { user_id: 1, body: None }).await;
        println!("{:?}", r.map(|p| p.id));
    })
    .await;
}

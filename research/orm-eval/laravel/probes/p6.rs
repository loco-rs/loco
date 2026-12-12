use laravel_bench::models::{Post, User};
#[allow(unused_imports)]
use laravel::model::{create, update};

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let app = laravel_bench::configure(path, "").create();
    app.scope(async || {
        let _ = User::find(1).await;
        // p6: NULL into the non-null title, on create and on update
        let r = create!(Post { user_id: 1, title: None }).await;
        println!("{:?}", r.map(|p| p.id));
        let mut post = Post::find(1).await.unwrap().unwrap();
        let r = update!(post { title: None }).await;
        println!("{r:?}");
    })
    .await;
}

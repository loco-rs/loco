include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::create(NewPost {}).on(db).await;
}

fn main() {}

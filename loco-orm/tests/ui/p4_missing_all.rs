include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::create(NewPost {}, db).await;
}

fn main() {}

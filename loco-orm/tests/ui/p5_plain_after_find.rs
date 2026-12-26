include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let post = Post::find(1).on(db).await.unwrap();
    let _ = post.user();
}

fn main() {}
// probe-expects: E0599

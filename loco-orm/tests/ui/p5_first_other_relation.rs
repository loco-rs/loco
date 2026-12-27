include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    if let Some(post) = Post::query().includes(Post::comments).first().on(db).await.unwrap() {
        let _ = post.user();
    }
}

fn main() {}

include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let posts = Post::query().includes(Post::user).all(db).await.unwrap();
    for post in &posts {
        let _ = post.comments();
    }
}

fn main() {}

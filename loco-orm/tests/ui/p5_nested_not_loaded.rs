include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let posts = Post::query().includes(Post::comments.includes(Comment::author)).all().on(db).await.unwrap();
    for post in &posts {
        for comment in post.comments() {
            let _ = comment.post();
        }
    }
}

fn main() {}

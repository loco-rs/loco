include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.change().title(Post::body).update(db).await;
}

fn main() {}

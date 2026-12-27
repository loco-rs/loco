include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.change().set(Post::body, User::name).update().on(db).await;
}

fn main() {}

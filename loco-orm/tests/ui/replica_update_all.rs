include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::filter(Post::votes.gt(1)).change().set(Post::votes, 0).update_all(&db.replica()).await;
}

fn main() {}

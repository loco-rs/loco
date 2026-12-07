include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: &Post) {
    let _ = post.assoc(Post::user).clear(&db.replica()).await;
}

fn main() {}

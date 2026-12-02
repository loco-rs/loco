include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.change().body(User::name).update(db).await;
}

fn main() {}

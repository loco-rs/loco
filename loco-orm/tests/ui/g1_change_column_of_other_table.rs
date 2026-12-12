include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.change().title(User::name).update(db).await;
}

fn main() {}

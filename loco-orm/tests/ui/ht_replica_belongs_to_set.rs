include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: &Post, user: &User) {
    let _ = post.assoc(Post::user).set(user, &db.replica()).await;
}

fn main() {}

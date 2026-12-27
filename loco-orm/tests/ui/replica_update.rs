include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.change().set(Post::title, "x").update().on(&db.replica()).await;
}

fn main() {}

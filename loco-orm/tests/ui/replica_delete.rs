include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.delete().on(&db.replica()).await;
}

fn main() {}

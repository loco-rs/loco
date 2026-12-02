include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::query().delete_all(&db.replica()).await;
}

fn main() {}

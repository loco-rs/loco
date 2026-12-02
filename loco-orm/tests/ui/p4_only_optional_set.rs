include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::new().body("b").votes(1).create(db).await;
}

fn main() {}

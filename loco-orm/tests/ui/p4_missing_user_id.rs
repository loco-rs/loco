include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::new().title("t").create(db).await;
}

fn main() {}

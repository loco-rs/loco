include!("support/models.rs");

// D71.5: a row lock needs the primary; `Replica` cannot take one.
#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::query().for_update().first(&db.replica()).await;
}

fn main() {}

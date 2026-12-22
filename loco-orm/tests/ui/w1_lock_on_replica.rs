include!("support/models.rs");

// A row lock needs the primary; `Replica` cannot take one.
#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::query().lock().first().on(&db.replica()).await;
}

fn main() {}

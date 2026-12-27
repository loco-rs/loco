include!("support/models.rs");

// `db.begin()` used without `.await`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let tx = db.begin();
    let _ = Post::find(1).on(&tx).await;
}

fn main() {}

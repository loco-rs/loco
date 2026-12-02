include!("support/models.rs");

// D71.5: a locked query has no `count`: a count cannot lock rows.
#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::query().for_update().count(db).await;
}

fn main() {}

include!("support/models.rs");

// `Post` has no `#[soft_delete]` field: it has no `restore`.
#[allow(dead_code)]
async fn case(db: &Db, post: Post) {
    let _ = post.restore(db).await;
}

fn main() {}
// probe-expects: E0599

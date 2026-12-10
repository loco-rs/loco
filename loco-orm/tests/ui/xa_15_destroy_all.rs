include!("support/models.rs");

// Rails `Post.destroy_all`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::destroy_all(db).await;
}

fn main() {}

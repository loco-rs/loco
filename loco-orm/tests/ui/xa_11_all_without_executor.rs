include!("support/models.rs");

// Rails `Post.all`: a read needs an executor.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::all().await;
}

fn main() {}

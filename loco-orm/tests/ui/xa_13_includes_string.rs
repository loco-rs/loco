include!("support/models.rs");

// Rails `includes("comments")`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::query().includes("comments");
}

fn main() {}

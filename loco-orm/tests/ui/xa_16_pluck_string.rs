include!("support/models.rs");

// Rails `pluck("title")`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::query().pluck("title");
}

fn main() {}

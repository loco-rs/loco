include!("support/models.rs");

// Rails `joins("users")`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::query().join("users");
}

fn main() {}

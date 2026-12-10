include!("support/models.rs");

// Rails `order("title")`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::query().order_by("title");
}

fn main() {}

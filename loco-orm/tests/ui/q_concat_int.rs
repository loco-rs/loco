include!("support/models.rs");
use loco_orm::sql::concat;

#[allow(dead_code)]
fn case() {
    let _ = concat((Post::title, Post::votes));
}

fn main() {}

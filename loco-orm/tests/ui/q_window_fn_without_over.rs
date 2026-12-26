include!("support/models.rs");
use loco_orm::sql::row_number;

#[allow(dead_code)]
fn case() {
    let _ = Post::query().select(row_number());
}

fn main() {}

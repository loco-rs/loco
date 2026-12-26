include!("support/models.rs");
use loco_orm::sql::case_of;

#[allow(dead_code)]
fn branches() {
    let _ = case_of(Post::votes).when(1, "one").otherwise(0);
}

fn main() {}

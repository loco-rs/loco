include!("support/models.rs");
use loco_orm::sql::case;

#[allow(dead_code)]
fn branches() {
    let _ = case().when(Post::votes.gt(1), "many").otherwise(1);
}

fn main() {}

include!("support/models.rs");

// Rails `where("title = ?", decimal)`: a string column is not compared with a decimal.
#[allow(dead_code)]
fn case() {
    let _ = Post::title.eq(loco_orm::types::Decimal::ZERO);
}

fn main() {}

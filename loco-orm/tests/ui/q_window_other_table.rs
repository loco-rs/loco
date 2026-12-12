include!("support/models.rs");
use loco_orm::sql::{Window, count};

#[allow(dead_code)]
fn case() {
    let _ = Post::query().select(count().over(Window::new().partition_by(User::id)));
}

fn main() {}

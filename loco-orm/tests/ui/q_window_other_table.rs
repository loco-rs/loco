include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().select(count().over(Window::new().partition_by(User::id)));
}

fn main() {}

include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().order_by(User::email);
}

fn main() {}

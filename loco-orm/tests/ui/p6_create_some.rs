include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().set(Post::title, Some("x"));
}

fn main() {}

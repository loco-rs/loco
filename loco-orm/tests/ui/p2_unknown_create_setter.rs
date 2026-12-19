include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().set(Post::titel, "x");
}

fn main() {}
// probe-expects: E0599

include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().titel("x");
}

fn main() {}
// probe-expects: E0599

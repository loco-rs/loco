include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().title("a").title("b");
}

fn main() {}
// probe-expects: E0599

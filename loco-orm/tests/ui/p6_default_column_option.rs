include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().votes(Some(1));
}

fn main() {}

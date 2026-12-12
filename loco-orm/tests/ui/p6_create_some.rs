include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().title(Some("x"));
}

fn main() {}

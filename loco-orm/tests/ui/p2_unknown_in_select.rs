include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().select(Post::voets);
}

fn main() {}

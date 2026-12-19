include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().set(Post::votes, Some(1));
}

fn main() {}

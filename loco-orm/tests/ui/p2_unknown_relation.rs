include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().includes(Post::commentz);
}

fn main() {}

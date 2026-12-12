include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().with(Post::commentz);
}

fn main() {}

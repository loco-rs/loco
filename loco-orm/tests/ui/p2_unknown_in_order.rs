include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().order(Post::publishd_at);
}

fn main() {}

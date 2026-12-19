include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::published_at.lt(0);
}

fn main() {}

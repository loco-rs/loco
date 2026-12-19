include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().set(Post::created_at, 5);
}

fn main() {}

include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::created_at.gt(5);
}

fn main() {}

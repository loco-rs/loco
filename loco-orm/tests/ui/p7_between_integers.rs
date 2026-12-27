include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::created_at.between(1, 2);
}

fn main() {}

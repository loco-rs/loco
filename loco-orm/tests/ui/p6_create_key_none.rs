include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::new().set(Post::user_id, None);
}

fn main() {}

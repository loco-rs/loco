include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.between(Some(1), Some(2));
}

fn main() {}

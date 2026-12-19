include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.between(1, "x");
}

fn main() {}

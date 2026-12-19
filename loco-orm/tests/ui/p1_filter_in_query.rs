include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::filter(Post::votes.ge("3")).limit(1);
}

fn main() {}

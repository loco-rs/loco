include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.eq(Post::title);
}

fn main() {}

include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::comments.filter(Post::votes.gt(1));
}

fn main() {}

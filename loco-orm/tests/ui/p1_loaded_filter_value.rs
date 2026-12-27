include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::comments.filter(Comment::body.eq(1));
}

fn main() {}

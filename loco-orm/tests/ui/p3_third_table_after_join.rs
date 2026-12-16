include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().joins(Post::user).filter(Comment::body.eq("x"));
}

fn main() {}

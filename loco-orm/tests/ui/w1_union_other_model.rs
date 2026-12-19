include!("support/models.rs");

// D71.6: a set operation combines queries over the same model.
#[allow(dead_code)]
fn case() {
    let _ = Post::query().union(Comment::query());
}

fn main() {}

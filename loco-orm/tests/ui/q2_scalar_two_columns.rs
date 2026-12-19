include!("support/models.rs");

#[allow(dead_code)]
fn two_values() {
    // A scalar subquery is one value: a select of two expressions is not one.
    let pair = Post::query().select((Post::id, Post::title));
    let _ = Post::query().filter(Post::title.eq(pair.scalar()));
}

fn main() {}

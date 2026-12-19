include!("support/models.rs");

// D71.6: selects combine only when their rows have the same type.
#[allow(dead_code)]
fn case() {
    let titles = Post::query().select(Post::title);
    let ids = Post::query().select(Post::id);
    let _ = titles.union(ids);
}

fn main() {}

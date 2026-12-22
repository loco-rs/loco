include!("support/models.rs");

// Selects combine only when their rows have the same type.
#[allow(dead_code)]
fn case() {
    let titles = Post::query().select(Post::title);
    let ids = Post::query().select(Post::id);
    let _ = titles.union(ids);
}

fn main() {}

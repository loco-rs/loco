include!("support/models.rs");

// D71.3: `in_query` takes a one-column select of the column's type.
#[allow(dead_code)]
fn case() {
    let titles = Post::query().select(Post::title);
    let _ = Post::filter(Post::user_id.in_query(titles));
}

fn main() {}

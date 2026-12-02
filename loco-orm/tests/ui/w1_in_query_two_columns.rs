include!("support/models.rs");

// D71.3: `in_query` takes exactly one column.
#[allow(dead_code)]
fn case() {
    let pairs = Post::query().select((Post::user_id, Post::title));
    let _ = User::filter(User::id.in_query(pairs));
}

fn main() {}

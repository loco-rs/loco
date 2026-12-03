include!("support/models.rs");

#[allow(dead_code)]
fn no_table() {
    // `select(..)` has no FROM: a column of a table cannot be one of its values.
    let _ = select(Post::title);
}

fn main() {}

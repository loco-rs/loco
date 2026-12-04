include!("support/models.rs");

#[allow(dead_code)]
fn select_does_not_fit_the_columns() {
    // The target column is a `String`; the select returns an `Id<Comment>`.
    let _ = Post::insert_select(Post::title, Comment::query().select(Comment::id));
}

fn main() {}

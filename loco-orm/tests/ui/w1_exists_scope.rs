include!("support/models.rs");

// D71.4: a correlated `exists` is a condition over the table it names.
#[allow(dead_code)]
fn case() {
    let has_comments = exists(
        Comment::query()
            .correlate::<Post>()
            .filter(Comment::post_id.eq(Post::id)),
    );
    let _ = User::filter(has_comments);
}

fn main() {}

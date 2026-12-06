include!("support/models.rs");
use loco_orm::sql::exists;

// D71.4: a correlated subquery reads its own tables and the one it names, no other.
#[allow(dead_code)]
fn case() {
    let _ = exists(
        Comment::query()
            .correlate::<Post>()
            .filter(Comment::author_id.eq(User::id)),
    );
}

fn main() {}

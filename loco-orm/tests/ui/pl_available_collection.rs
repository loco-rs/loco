// A pool of target rows (`available`) is for a relation that reaches one row: a `has_many`
// is always read.
use loco_orm::prelude::*;

#[model(table_name = "pl_authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "pl_posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

fn main() {
    let pool: Vec<Post> = Vec::new();
    let _ = Author::posts.available(pool);
}

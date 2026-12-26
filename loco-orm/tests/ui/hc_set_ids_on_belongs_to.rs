use loco_orm::prelude::*;
use loco_orm::Graph;

#[model(table_name = "posts")]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}

#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
}

// A `belongs_to` is not a collection: it has no `post_ids=`.
#[allow(dead_code)]
fn case(post: &Post) {
    let _ = Graph::of(post).set_ids(Post::author, [Id::<Author>::new(1)]);
}

fn main() {}

// `Graph::through` attaches a `has_many … through`; a plain `has_many` is `Graph::has_many`.
use loco_orm::prelude::*;
use loco_orm::Graph;

#[model(table_name = "au_posts")]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "au_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
}

fn main() {
    let _ = Graph::create(Post::new()).through(Post::comments, Comment::new());
}

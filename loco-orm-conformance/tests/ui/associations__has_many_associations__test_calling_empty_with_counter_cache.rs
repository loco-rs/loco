// has_many_associations_test.rb:1475 `assert_no_queries { assert_not_empty post.comments }`. A collection read through the sync accessor needs the load first; a plain row has no `comments()`, so `is_empty` cannot query.

use loco_orm::prelude::*;

#[model(table = "posts")]
#[has_many(comments: Comment)]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
}

#[model(table = "authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
}

async fn probe(db: &Db) -> Result<()> {
    let post = Post::query().first(db).await?.unwrap();
    let _ = post.comments().is_empty();
    Ok(())
}

fn main() {}

// probe-expects: E0599 (an accessor exists only on a row read with its relation: the guarantee is the missing method)
